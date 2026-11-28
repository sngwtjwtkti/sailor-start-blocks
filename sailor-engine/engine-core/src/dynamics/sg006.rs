//! SG-006 — dynamics gates. Fixed thresholds; a gate is never loosened to pass.
use super::{autopilot, ir::{BodyKind, SimulationIR}, muscle::Muscle, strands, xpbd::*};
use crate::forge::sg001::Gate;
use glam::Vec3;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Sg006Report { pub passed: bool, pub gates: Vec<Gate>, pub cache_key: String }

fn gate(name: &str, passed: bool, detail: String) -> Gate { Gate { name: name.into(), passed, detail } }

pub fn run() -> Sg006Report {
    let mut gates = Vec::new();
    let joints: Vec<String> = ["head", "spine_02", "upperarm_L", "thigh_R"].iter().map(|s| s.to_string()).collect();
    let wishes = vec![
        autopilot::Wish { name: "silk cape".into(), kind: BodyKind::Cloth, attach: "spine_02".into(), size: [0.5, 0.8] },
        autopilot::Wish { name: "denim jacket".into(), kind: BodyKind::Cloth, attach: "spine_02".into(), size: [0.6, 0.5] },
        autopilot::Wish { name: "ponytail hair".into(), kind: BodyKind::Strand, attach: "head".into(), size: [0.3, 0.0] },
        autopilot::Wish { name: "tail feather".into(), kind: BodyKind::Feather, attach: "spine_02".into(), size: [0.25, 0.0] },
    ];
    let mut ir = autopilot::setup("sg006-hero", &joints, &wishes, 6);

    let errs = ir.validate();
    gates.push(gate("ir_valid", errs.is_empty(), format!("{} problems", errs.len())));
    let rt = SimulationIR::from_json(&ir.to_json()).map(|b| b == ir).unwrap_or(false);
    gates.push(gate("ir_roundtrip", rt, "json round-trip is lossless".into()));

    let outcomes = autopilot::autotune(&mut ir, 6);
    let all = outcomes.iter().all(|o| o.passed);
    gates.push(gate("autopilot_stable", all, outcomes.iter().map(|o| format!("{}:{}({})", o.body, if o.passed { "ok" } else { "FAIL" }, o.attempts)).collect::<Vec<_>>().join(" ")));

    // determinism: the tuned IR simulates bit-identically twice
    let run_hash = |ir: &SimulationIR| { let mut s = autopilot::probe_sim(ir, 0); for _ in 0..90 { s.step(1.0 / 60.0) } s.hash() };
    gates.push(gate("deterministic", run_hash(&ir) == run_hash(&ir), "identical position hash across runs".into()));

    // cache key: changes iff the tuned description changes
    let k1 = ir.cache_key(); let mut ir2 = ir.clone(); ir2.materials[0].bend *= 1.01;
    gates.push(gate("cache_key", k1 == ir.clone().cache_key() && k1 != ir2.cache_key(), "stable for equal IR, differs on change".into()));

    // collision: cloth over a sphere
    let mut s = cloth_grid(20, 20, 0.04, Vec3::ZERO, 0.2, 1e-7, 1e-6, 5e-4, Params { substeps: 8, iterations: 6, friction: 0.5, ..Default::default() });
    s.dist.clear();
    for j in 0..20 { for i in 0..20 { s.x[j * 20 + i] = Vec3::new(-0.38 + i as f32 * 0.04, 0.9, -0.38 + j as f32 * 0.04) } }
    let id = |i: usize, j: usize| j * 20 + i;
    for j in 0..20 { for i in 0..20 {
        if i + 1 < 20 { s.link(id(i, j), id(i + 1, j), 1e-7) } if j + 1 < 20 { s.link(id(i, j), id(i, j + 1), 1e-7) }
        if i + 1 < 20 && j + 1 < 20 { s.link(id(i, j), id(i + 1, j + 1), 1e-6); s.link(id(i + 1, j), id(i, j + 1), 1e-6) }
    } }
    s.colliders.push(Collider::Sphere { c: Vec3::new(0.0, 0.3, 0.0), r: 0.25 }); s.colliders.push(Collider::Plane { y: 0.0 });
    for _ in 0..300 { s.step(1.0 / 60.0) }
    gates.push(gate("cloth_collision", s.finite() && s.penetration() < 1e-3, format!("penetration {:.5} m (max 0.001)", s.penetration())));
    gates.push(gate("cloth_stretch", s.mean_stretch() < 0.03, format!("mean stretch {:.4} (max 0.03)", s.mean_stretch())));

    // groom: children inside guide hull, no explosion
    let roots: Vec<Vec3> = (0..6).map(|i| Vec3::new(i as f32 * 0.05, 1.5, 0.0)).collect();
    let kids: Vec<Vec3> = (0..40).map(|i| Vec3::new(0.0125 + i as f32 * 0.006, 1.5, 0.01)).collect();
    let mut g = strands::Groom::build(&roots, &kids, -Vec3::Y, 0.4, 14, Params::default());
    for _ in 0..120 { g.step(1.0 / 60.0) }
    gates.push(gate("groom_stable", g.finite() && g.worst_stretch() < 0.03, format!("worst guide stretch {:.4} (max 0.03)", g.worst_stretch())));

    // muscle: volume conserved
    let m = Muscle::fusiform(0.3, 0.04, 16, 0.25); let v0 = m.rest_volume();
    let mut drift = 0.0f32;
    for st in [0.7, 1.0, 1.3] { for a in [0.0, 1.0] { drift = drift.max(((m.volume(Vec3::ZERO, Vec3::new(0.0, 0.3 * st, 0.0), a) - v0) / v0).abs()) } }
    gates.push(gate("muscle_volume", drift < 1e-3, format!("volume drift {drift:.6} (max 0.001)")));

    Sg006Report { passed: gates.iter().all(|g| g.passed), gates, cache_key: k1 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sg006_passes_end_to_end() {
        let r = super::run();
        for g in &r.gates { assert!(g.passed, "{}: {}", g.name, g.detail) }
        assert!(r.passed && r.gates.len() >= 9);
    }
}
