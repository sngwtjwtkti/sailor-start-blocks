//! SG-002 benchmark: the six SG-001 pilots through Phase 3 retopology, scored by objective
//! topology gates and an ablation against the same remesher with the semantic guides switched off.
//! Gates measure topology, not art: passing means the cage is clean, closed, quad-only, follows
//! the joints and face, and keeps the dense detail in its maps.
use super::edge_flow::LoopKind;
use super::metrics::mean_edge_near;
use super::{cage_mesh, retopologize, RetopoOutcome, RetopoQuality};
use crate::canon::cross_validate;
use crate::forge::assemble::forge;
use crate::forge::routes::Quality;
use crate::forge::sg001::{Gate, PILOTS};
use crate::forge::spec::Archetype;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PilotTopology { pub archetype: Archetype, pub prompt: String, pub outcome: RetopoOutcome, pub unguided_joint_alignment: f32, pub unguided_band_pole_ratio: f32,
    pub face_edge_m: Option<f32>, pub body_edge_m: f32, pub gates: Vec<Gate>, pub bundle_hash: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sg002Report { pub benchmark: String, pub cells: u32, pub quality: RetopoQuality, pub pilots: Vec<PilotTopology>, pub gates_passed: usize, pub gates_total: usize, pub all_passed: bool, pub limits: Vec<String> }

fn gate(v: &mut Vec<Gate>, name: &str, passed: bool, detail: String) { v.push(Gate { name: name.into(), passed, detail }); }

pub fn pilot(arch: Archetype, prompt: &str, cq: Quality, rq: RetopoQuality) -> Result<PilotTopology, String> {
    let mut f = forge(prompt, cq)?; let mut ablate = f.clone();
    let o = retopologize(&mut f, rq, true)?;
    let u = retopologize(&mut ablate, RetopoQuality { bake: false, ..rq }, false)?;
    let s = &o.stats; let mut g = vec![];
    gate(&mut g, "closed_manifold", o.manifold.closed && o.manifold.euler == o.source_euler, format!("closed {}, euler {} vs source {}", o.manifold.closed, o.manifold.euler, o.source_euler));
    gate(&mut g, "outward", o.manifold.outward, format!("{:.4} m3", o.manifold.signed_volume));
    gate(&mut g, "all_quads", s.quads == s.faces, format!("{}/{} quads", s.quads, s.faces));
    gate(&mut g, "pairing_rate", o.pairing_rate >= 0.85, format!("{:.1}% of triangles paired before subdivision", o.pairing_rate * 100.0));
    gate(&mut g, "irregular_vertices", s.irregular_ratio <= 0.12, format!("{:.1}% poles, max valence {}", s.irregular_ratio * 100.0, s.max_valence));
    gate(&mut g, "surface_fidelity", s.mean_deviation <= s.mean_edge * 0.1 && s.max_deviation <= s.mean_edge, format!("mean {:.5} m, max {:.5} m, edge {:.4} m", s.mean_deviation, s.max_deviation, s.mean_edge));
    gate(&mut g, "joint_alignment", s.joints == 0 || s.joint_alignment >= 0.6, format!("{:.1}% of joint-band edges on the joint axes (unguided {:.1}%)", s.joint_alignment * 100.0, u.stats.joint_alignment * 100.0));
    gate(&mut g, "guides_beat_unguided", s.joints == 0 || s.joint_alignment >= u.stats.joint_alignment, format!("{:.3} vs {:.3}", s.joint_alignment, u.stats.joint_alignment));
    gate(&mut g, "joint_loops_closed", s.joints == 0 || s.joints_with_closed_loop * 2 >= s.joints, format!("{}/{} joints have a closed encircling loop", s.joints_with_closed_loop, s.joints));
    gate(&mut g, "poles_avoid_bands", s.band_pole_ratio <= s.irregular_ratio * 1.25 + 0.01, format!("{:.1}% in deformation bands vs {:.1}% overall", s.band_pole_ratio * 100.0, s.irregular_ratio * 100.0));
    let face = o.flow.density.iter().find(|z| z.label == "face"); let face_edge = face.and_then(|z| mean_edge_near(&cage_mesh(&f).unwrap(), Vec3::from(z.center), z.radius * 0.5));
    if face.is_some() {
        gate(&mut g, "face_rings_closed", s.face_rings_closed * 3 >= s.face_rings * 2, format!("{}/{} eye/mouth guides have a closed ring", s.face_rings_closed, s.face_rings));
        gate(&mut g, "adaptive_face_density", face_edge.map_or(false, |e| e < s.mean_edge * 0.85), format!("face edge {:.4} m vs mean {:.4} m", face_edge.unwrap_or(0.0), s.mean_edge));
    }
    if let Some(b) = &o.bake { gate(&mut g, "detail_retention", b.detail_retention >= 0.5 && b.displacement_error_after < b.displacement_error_before, format!("normal error {:.2}° → {:.2}°, displacement {:.5} → {:.5} m", b.normal_error_low_deg, b.normal_error_baked_deg, b.displacement_error_before, b.displacement_error_after)); }
    let bv = f.bundle.validate(); let cv = cross_validate(&f.graph, &f.bundle, &f.rig);
    gate(&mut g, "canonical_valid", bv.is_empty() && cv.is_empty(), bv.iter().chain(cv.iter()).take(3).map(|i| i.to_string()).collect::<Vec<_>>().join("; "));
    let nparts = f.plan.segments.len(); let covered = (0..nparts as u32).filter(|p| f.bundle.cage.as_ref().unwrap().face_parts.contains(p)).count();
    gate(&mut g, "part_labels", covered == nparts, format!("{covered}/{nparts} body parts labelled on the cage"));
    let _ = LoopKind::Joint;
    Ok(PilotTopology { archetype: arch, prompt: prompt.into(), unguided_joint_alignment: u.stats.joint_alignment, unguided_band_pole_ratio: u.stats.band_pole_ratio,
        face_edge_m: face_edge, body_edge_m: s.mean_edge, gates: g, bundle_hash: f.bundle.content_hash().0, outcome: o })
}

pub fn run(cq: Quality, rq: RetopoQuality) -> Result<Sg002Report, String> {
    let mut pilots = vec![]; for (a, p) in PILOTS { pilots.push(pilot(a, p, cq, rq)?); }
    let total = pilots.iter().map(|p| p.gates.len()).sum(); let passed = pilots.iter().map(|p| p.gates.iter().filter(|g| g.passed).count()).sum();
    Ok(Sg002Report { benchmark: "SG-002".into(), cells: cq.cells, quality: rq, pilots, gates_passed: passed, gates_total: total, all_passed: passed == total, limits: run_limits() })
}

pub fn run_limits() -> Vec<String> { vec![
        "Gates measure topology (closure, quads, poles, loop flow, density, bake error), not artistic quality.".into(),
        "The source shapes are still the Phase 2 mannequin forms; better topology does not add anatomy.".into(),
        "Detail maps come from a cage-less closest-point bake on a per-quad tile atlas (seams at every quad), not a packed artist UV unwrap.".into(),
        "Hard-surface corners are rounded by the remesh and marked as creases afterwards; exact feature-line preservation is not implemented.".into(),
    ] }
