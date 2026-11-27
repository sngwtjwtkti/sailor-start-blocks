//! SG-003 benchmark: the six SG-001 pilots through Phase 4 articulation, scored by objective
//! rigging gates. Gates measure deformation mechanics (structure, weights, volume under extreme
//! poses, facial channel coverage), not animation artistry.
use super::deform::{pose, rest_pose, skin};
use super::{articulate, ArticulationOutcome, ArticulationQuality};
use crate::canon::cross_validate;
use crate::forge::assemble::{forge, Forged};
use crate::forge::routes::Quality;
use crate::forge::sg001::{Gate, PILOTS};
use crate::forge::spec::{Archetype, Surface};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PilotRig { pub archetype: Archetype, pub prompt: String, pub outcome: ArticulationOutcome, pub gates: Vec<Gate>, pub graph_hash: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sg003Report { pub benchmark: String, pub cells: u32, pub pilots: Vec<PilotRig>, pub gates_passed: usize, pub gates_total: usize, pub all_passed: bool, pub limits: Vec<String> }

fn gate(v: &mut Vec<Gate>, name: &str, passed: bool, detail: String) { v.push(Gate { name: name.into(), passed, detail }); }

pub fn score(f: &Forged, o: &ArticulationOutcome) -> Vec<Gate> {
    let mut g = vec![]; let s = &o.skeleton; let w = &o.weights; let sw = &o.sweep;
    gate(&mut g, "skeleton_tree", s.topological && s.roots == 1, format!("{} joints, {} root(s), parents precede children {}", s.joints, s.roots, s.topological));
    gate(&mut g, "bone_containment", s.containment >= 0.9 && s.worst_containment >= 0.5, format!("{:.1}% of bone samples inside; worst {} {:.0}%", s.containment * 100.0, s.worst_bone, s.worst_containment * 100.0));
    gate(&mut g, "partition_of_unity", w.max_sum_error < 1e-4 && w.negative == 0, format!("max |Σw−1| {:.2e}, {} negative", w.max_sum_error, w.negative));
    gate(&mut g, "sparse_influences", w.max_influences <= 4 && w.unbound == 0, format!("max {} influences, {} unbound of {}", w.max_influences, w.unbound, w.vertices));
    if w.rigid { gate(&mut g, "rigid_plates", w.single_influence_ratio >= 0.999, format!("{:.2}% single-joint vertices", w.single_influence_ratio * 100.0)); }
    else { gate(&mut g, "smooth_weights", w.roughness <= 0.12, format!("mean edge weight change {:.3}", w.roughness)); }
    gate(&mut g, "mirror_symmetry", w.symmetry >= 0.85, format!("worst mirrored weight ratio {:.3}", w.symmetry));
    gate(&mut g, "rom_swept", sw.joints_swept >= 1 && sw.poses >= 2 && sw.finite, format!("{} joints, {} limit poses, finite {}", sw.joints_swept, sw.poses, sw.finite));
    gate(&mut g, "rom_distance_retention", sw.dqs_retention >= 0.97, format!("skin keeps {:.3} of its distance to the pivot/axis at the limits (LBS {:.3})", sw.dqs_retention, sw.lbs_retention));
    let inv_rate = sw.inversions_after as f32 / sw.band_triangle_poses.max(1) as f32;
    gate(&mut g, "rom_folds_after_repair", inv_rate <= 0.02, format!("{:.2}% of joint-band triangles fold at the limits after repair ({} → {} folds, {} correctives)", inv_rate * 100.0, sw.inversions_before, sw.inversions_after, sw.correctives));
    gate(&mut g, "repair_not_worse", sw.worst_p5_after >= sw.worst_p5_before - 1e-4 && sw.inversions_after <= sw.inversions_before, format!("worst pinch {:.3} → {:.3}", sw.worst_p5_before, sw.worst_p5_after));
    gate(&mut g, "action_pose_volume", (0.9..=1.1).contains(&sw.action_volume_ratio), format!("body volume ratio {:.3}", sw.action_volume_ratio));
    if !w.rigid { gate(&mut g, "dqs_not_worse_than_lbs", sw.dqs_retention >= sw.lbs_retention - 1e-3 && sw.twist_dqs >= sw.twist_lbs - 1e-3, format!("bend {:.3} vs {:.3}; twist {:.3} vs {:.3}", sw.dqs_retention, sw.lbs_retention, sw.twist_dqs, sw.twist_lbs)); }
    if f.spec.surface == Surface::Organic && matches!(f.spec.archetype, Archetype::StylizedHumanoid | Archetype::RealisticHuman) {
        gate(&mut g, "twist_helpers", s.twist >= 4, format!("{} twist joints", s.twist));
    }
    if let Some(fr) = &o.face {
        gate(&mut g, "arkit_52", fr.channels == 52 && fr.empty_channels.is_empty(), format!("{} channels, empty: {:?}", fr.channels, fr.empty_channels));
        gate(&mut g, "localized_shapes", fr.max_spread <= 0.5, format!("widest surface channel {} moves {:.0}% of {} face vertices", fr.worst_spread_channel, fr.max_spread * 100.0, fr.face_vertices));
        gate(&mut g, "shape_symmetry", fr.pair_symmetry >= 0.6, format!("worst left/right magnitude ratio {:.3}", fr.pair_symmetry));
        gate(&mut g, "jaw_opens", fr.jaw_open_chin_drop >= 0.05, format!("chin drops {:.3} head radii on jawOpen", fr.jaw_open_chin_drop));
        gate(&mut g, "oral_cavity_and_eyes", fr.oral_parts.len() == 9 && s.has_jaw && s.eyes == 2, format!("parts {:?}", fr.oral_parts));
        gate(&mut g, "eyes_rotate_in_place", eye_check(f), "eyeball centroid stays within 2% of its radius while the eye turns".into());
    }
    let bv = f.bundle.validate(); let cv = cross_validate(&f.graph, &f.bundle, &f.rig);
    gate(&mut g, "canonical_valid", bv.is_empty() && cv.is_empty() && f.graph.validate().is_empty() && f.rig.validate().is_empty(), format!("{} bundle, {} cross issues: {:?}", bv.len(), cv.len(), bv.iter().chain(cv.iter()).take(3).map(|i| i.to_string()).collect::<Vec<_>>()));
    g
}

fn eye_check(f: &Forged) -> bool {
    let (Some(a), Some(m)) = (&f.bundle.articulation, &f.bundle.mesh) else { return false };
    let Some(sk) = super::skeleton::compile(f).ok() else { return false };
    let Some(e) = sk.index("eye.l") else { return false };
    let Some(part) = f.bundle.part_index("eyeball.l") else { return false };
    let mut vs: Vec<u32> = m.indices.chunks(3).enumerate().filter(|(t, _)| m.triangle_parts[*t] == part).flat_map(|(_, t)| t.to_vec()).collect(); vs.sort(); vs.dedup();
    let mut local = rest_pose(&sk); local[e] = Quat::from_rotation_y(0.6) * Quat::from_rotation_x(0.3);
    let x = pose(&sk, &local); let p = skin(&m.positions, a, &x, true, &vs);
    let c0 = vs.iter().map(|&v| Vec3::from(m.positions[v as usize])).sum::<Vec3>() / vs.len() as f32; let c1 = p.iter().sum::<Vec3>() / p.len() as f32;
    (c1 - c0).length() <= sk.joints[e].radius * 0.02
}

pub fn pilot(arch: Archetype, prompt: &str, cq: Quality, aq: ArticulationQuality) -> Result<PilotRig, String> {
    let mut f = forge(prompt, cq)?; let o = articulate(&mut f, aq)?; let gates = score(&f, &o);
    Ok(PilotRig { archetype: arch, prompt: prompt.into(), outcome: o, gates, graph_hash: f.graph.content_hash().0 })
}

pub fn run(cq: Quality, aq: ArticulationQuality) -> Result<Sg003Report, String> {
    let pilots = PILOTS.iter().map(|(a, p)| pilot(*a, p, cq, aq)).collect::<Result<Vec<_>, _>>()?;
    Ok(report(cq.cells, pilots))
}

pub fn report(cells: u32, pilots: Vec<PilotRig>) -> Sg003Report {
    let total = pilots.iter().map(|p| p.gates.len()).sum(); let passed = pilots.iter().map(|p| p.gates.iter().filter(|g| g.passed).count()).sum();
    Sg003Report { benchmark: "SG-003".into(), cells, pilots, gates_passed: passed, gates_total: total, all_passed: passed == total, limits: limits() }
}

pub fn limits() -> Vec<String> { vec![
    "Weights come from distance falloff plus graph diffusion, not a volumetric heat or bounded-biharmonic solve; no learned predictor (TokenRig/Puppeteer) is connected.".into(),
    "FACS shapes are procedural landmark-anchored falloffs, not sculpted targets; they show the channel plumbing and motion direction, not performance quality.".into(),
    "Eyes, teeth, gums and tongue are low-poly placeholders inside a closed head surface; the mouth has no opening in the skin yet.".into(),
    "Correctives relax compressed, folding skin at each limit pose; they do not model muscle bulge, skin sliding or self-collision. DQS keeps pivot distance by construction, so fold and pinch counts are the meaningful deformation measures.".into(),
    "Loop closures are supported in the compiler but no pilot plan declares one.".into(),
    "Gates check mechanics only; no render-based or animator review was done.".into(),
] }
