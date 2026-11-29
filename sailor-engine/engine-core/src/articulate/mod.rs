//! Phase 4 — universal articulation and coupled skinning. A forged character's body plan is
//! compiled into a kinematic skeleton (trees, hinges, sliders, splines, twist helpers, jaw and
//! eyes, optional loop closures), the production mesh is bound with diffused geodesic-style
//! weights (rigid for hard surface), faces get separate eyeballs, teeth and tongue plus 52 ARKit
//! shape targets, and every joint is swept to its limits with DQS, measured and repaired with
//! pose-space correctives. Results are written into the canonical graph, bundle and rig.
#![allow(dead_code)]
pub mod skeleton;
pub mod weights;
pub mod deform;
pub mod face;
pub mod sweep;
pub mod sg003;
pub mod dynamics_bridge;
pub mod f3;
pub mod intelligence;
pub mod continuum;
pub mod constraints;
pub mod model_adapters;
pub mod mesh_inference;
pub mod physics;
pub mod volume;

#[cfg(test)]
mod tests;

use crate::canon::geometry_bundle::Articulation;
use crate::canon::graph::*;
use crate::canon::coords::Transform;
use crate::forge::assemble::Forged;
use crate::forge::spec::Surface;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ArticulationQuality { pub diffusion_iters: usize, pub corrective_threshold: f32 }
impl Default for ArticulationQuality { fn default() -> Self { Self { diffusion_iters: 6, corrective_threshold: 0.97 } } }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArticulationOutcome {
    pub skeleton: skeleton::SkeletonReport,
    pub weights: weights::WeightReport,
    pub face: Option<face::FaceReport>,
    pub sweep: sweep::SweepReport,
    pub universal_validation: crate::canon::articulation::ArticulationValidationReport,
}

pub fn articulate(f: &mut Forged, q: ArticulationQuality) -> Result<ArticulationOutcome, String> {
    let mut sk = skeleton::compile(f)?;
    let skr = skeleton::report(&sk, f);
    let rigid = f.spec.surface == Surface::HardSurface;
    let face_parts = if f.plan.head.is_some() && !rigid { Some(face::add_oral_and_eyes(f, &sk)?) } else { None };
    let (mut binding, wr) = weights::bind(f, &sk, rigid, q.diffusion_iters, face_parts.as_ref())?;
    let face_r = match &face_parts { Some(fp) => Some(face::shapes(f, &sk, &mut binding, fp)?), None => None };
    let swr = sweep::run(f, &mut sk, &mut binding, q.corrective_threshold);
    write_canonical(f, &sk, binding, face_parts.as_ref());
    let ir = intelligence::ArticulationProductionOrchestrator::build(f, &sk, &wr, &swr)?;
    let universal_validation = ir.validation.clone();
    f.bundle.articulation_ir = Some(ir);
    Ok(ArticulationOutcome { skeleton: skr, weights: wr, face: face_r, sweep: swr, universal_validation })
}

/// Re-points the universal articulation IR at the current graph and geometry revisions. Any stage
/// that rewrites the graph or bundle after `articulate()` (control-rig install, retopology bake…)
/// must call this, otherwise `canon::cross_validate` rightly reports a stale IR.
pub fn rebind_articulation_ir(f: &mut Forged) {
    let Some(mut ir) = f.bundle.articulation_ir.take() else { return };
    let graph_hash = f.graph.content_hash();
    let geometry_hash = f.bundle.content_hash(); // the IR is detached, matching cross_validate
    ir.graph_hash = Some(graph_hash.clone());
    ir.geometry_hash = Some(geometry_hash.clone());
    ir.inference.input_graph_hash = Some(graph_hash);
    ir.inference.input_geometry_hash = Some(geometry_hash.clone());
    ir.mesh_inference.source_geometry_hash = Some(geometry_hash.clone());
    for c in ir.continuum_systems.iter_mut() {
        if let Some(v) = c.volume_mesh.as_mut() { v.source_geometry_hash = Some(geometry_hash.clone()); }
    }
    f.bundle.articulation_ir = Some(ir);
}

fn write_canonical(f: &mut Forged, sk: &skeleton::Skeleton, a: Articulation, fp: Option<&face::FaceParts>) {
    let g = &mut f.graph;
    let nseg = f.plan.segments.len();
    let head_morph = f.plan.head.map(|h| NodeRef { domain: Domain::Morphology, id: g.id(Domain::Morphology, &f.plan.segments[h].name) });
    for (i, j) in sk.joints.iter().enumerate() {
        if i < nseg { g.kinematic[i].dofs = j.dofs.clone(); g.kinematic[i].kind = j.kind; continue; }
        let p = j.parent.unwrap();
        let local = j.head - sk.joints[p].head;
        let drives = match j.segment { Some(s) => vec![NodeRef { domain: Domain::Morphology, id: g.id(Domain::Morphology, &f.plan.segments[s].name) }], None => head_morph.iter().cloned().collect() };
        g.kinematic.push(Joint { id: g.id(Domain::Kinematic, &j.name), name: j.name.clone(), parent: Some(g.id(Domain::Kinematic, &sk.joints[p].name)), kind: j.kind, rest: Transform::at(local.into()), dofs: j.dofs.clone(), drives });
        f.rig.joints.push(j.name.clone());
    }
    g.loops = sk.loops.iter().map(|l| LoopClosure { id: g.id(Domain::Kinematic, &format!("loop/{}-{}", sk.joints[l.0].name, sk.joints[l.1].name)), a: g.id(Domain::Kinematic, &sk.joints[l.0].name), b: g.id(Domain::Kinematic, &sk.joints[l.1].name), offset: Transform::at((sk.joints[l.1].head - sk.joints[l.0].head).into()) }).collect();
    let kref = |g: &SailorCharacterGraph, n: &str| NodeRef { domain: Domain::Kinematic, id: g.id(Domain::Kinematic, n) };
    // Each skin node lists every joint that actually influences its part.
    let m = f.bundle.mesh.as_ref().unwrap();
    let mut per_part: std::collections::BTreeMap<u32, std::collections::BTreeSet<u16>> = Default::default();
    for (t, tri) in m.indices.chunks(3).enumerate() { let e = per_part.entry(m.triangle_parts[t]).or_default(); for &v in tri { for k in 0..4 { if a.weights[v as usize][k] > 0.0 { e.insert(a.influences[v as usize][k]); } } } }
    g.deformation.retain(|d| !matches!(d.kind, DeformKind::Skin { .. }));
    for (part, js) in &per_part {
        let label = f.bundle.parts[*part as usize].label.clone();
        let inf = js.iter().map(|&j| kref(g, &sk.joints[j as usize].name)).collect();
        g.deformation.push(DeformNode { id: g.id(Domain::Deformation, &format!("skin/{label}")), name: format!("skin.{label}"), kind: DeformKind::Skin { geometry_part: label, influences: inf, dual_quaternion: a.dual_quaternion, max_influences: 4 } });
    }
    if let (Some(h), Some(_)) = (f.plan.head, fp) {
        let part = f.plan.segments[h].name.clone();
        for s in &a.shapes { g.deformation.push(DeformNode { id: g.id(Domain::Deformation, &format!("shape/{}", s.channel)), name: format!("facs.{}", s.channel), kind: DeformKind::Blendshape { geometry_part: part.clone(), channel: s.channel.clone() } }); }
    }
    for c in &a.correctives {
        let channel = format!("{}@{}:{:+.2}", c.joint, c.dof, c.angle);
        let part = sk.joints.iter().find(|j| j.name == c.joint).and_then(|j| j.segment).map(|s| f.plan.segments[s].name.clone()).unwrap_or_else(|| f.plan.segments[0].name.clone());
        g.deformation.push(DeformNode { id: g.id(Domain::Deformation, &format!("corrective/{channel}")), name: format!("corrective.{channel}"), kind: DeformKind::Corrective { geometry_part: part, driver: kref(g, &c.joint), channel } });
    }
    f.bundle.articulation = Some(a);
    let h = g.content_hash();
    f.bundle.graph_hash = Some(h.clone()); f.rig.graph_hash = Some(h);
}
