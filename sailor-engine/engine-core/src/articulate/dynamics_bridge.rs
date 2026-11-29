//! F3 → Sprint 006 bridge. The articulation IR already says which parts are flexible (tail and spine
//! splines, wing ribbons, soft tentacles). This turns those into dynamics wishes (strand / cloth
//! membrane / feather), lets the dynamics autopilot infer materials, solvers and colliders, tunes each
//! body until its stability probe passes, and records the result. No questions are asked; every
//! inference is deterministic and listed in `assumptions`.
use crate::canon::articulation::{ContinuumKind, SailorArticulationIR};
use crate::dynamics::autopilot::{autotune, setup, Wish};
use crate::dynamics::ir::BodyKind;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BridgeBody { pub continuum_id: String, pub body: String, pub kind: String, pub attach: String, pub attempts: u32, pub passed: bool }

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DynamicsBridgeReport {
    pub flexible_systems: usize,
    pub bodies: Vec<BridgeBody>,
    pub unmapped_system_ids: Vec<String>,
    pub colliders: usize,
    pub assumptions: Vec<String>,
}

impl DynamicsBridgeReport {
    pub fn all_passed(&self) -> bool { !self.bodies.is_empty() && self.bodies.iter().all(|b| b.passed) && self.unmapped_system_ids.is_empty() }
}

fn curve_length(points: &[[f32; 3]]) -> f32 { points.windows(2).map(|w| (Vec3::from(w[1]) - Vec3::from(w[0])).length()).sum() }

pub fn bridge(ir: &SailorArticulationIR, prompt: &str, seed: u64) -> DynamicsBridgeReport {
    let feathered = ["feather", "bird", "eagle", "owl", "hawk", "phoenix", "angel"].iter().any(|w| prompt.to_lowercase().contains(w));
    let joints: Vec<String> = ir.joints.iter().map(|j| j.id.trim_start_matches("joint/").to_string()).collect();
    let mut wishes: Vec<Wish> = Vec::new();
    let mut owners: Vec<String> = Vec::new();
    let mut report = DynamicsBridgeReport::default();
    for system in &ir.continuum_systems {
        report.flexible_systems += 1;
        let positions: Vec<[f32; 3]> = system.control_points.iter().map(|p| p.position).collect();
        let length = curve_length(&positions).max(0.02);
        let attach = system.structure_ids.first().cloned().unwrap_or_default();
        let attach = if joints.contains(&attach) { attach } else if let Some(j) = joints.first() { j.clone() } else { report.unmapped_system_ids.push(system.id.clone()); continue };
        match system.kind {
            ContinuumKind::Spline | ContinuumKind::Curve | ContinuumKind::SoftBody | ContinuumKind::Volume | ContinuumKind::Cage => {
                // Tails, spines and tentacles swing like a strand: mass per metre from the material table.
                let word = if system.id.contains("tentacle") || system.simulation_profile.contains("tentacle") { "tentacle hair" } else { "tail" };
                wishes.push(Wish { name: format!("{word} {}", system.id), kind: BodyKind::Strand, attach, size: [length.min(3.0), 0.0] });
            }
            ContinuumKind::Ribbon => {
                // A wing is a membrane (cloth) hung from the wing root, with feathers when the creature is a bird.
                let span = length.min(3.0);
                let (name, kind, size) = if feathered { (format!("feather {}", system.id), BodyKind::Feather, [span, 0.0]) }
                    else { (format!("silk membrane {}", system.id), BodyKind::Cloth, [span * 0.6, span * 0.5]) };
                wishes.push(Wish { name, kind, attach, size });
            }
        }
        owners.push(system.id.clone());
    }
    if wishes.is_empty() { return report; }
    let mut sim = setup("f3_articulation_dynamics", &joints, &wishes, seed);
    report.colliders = sim.colliders.len();
    let outcomes = autotune(&mut sim, 8);
    for ((wish, owner), outcome) in wishes.iter().zip(&owners).zip(&outcomes) {
        report.bodies.push(BridgeBody {
            continuum_id: owner.clone(), body: wish.name.clone(), kind: format!("{:?}", wish.kind),
            attach: wish.attach.clone(), attempts: outcome.attempts, passed: outcome.passed,
        });
    }
    report.assumptions = vec![
        "Strand/cloth/feather materials come from the autopilot's name-keyed preset table, not measured tissue data.".into(),
        "Collider proxies are the autopilot's joint-name capsule/sphere heuristics, not the articulated bodies' exact shapes.".into(),
        "Membrane size is inferred from the wing control curve length (60% x 50% of span); it is a stability probe, not a design of the wing skin.".into(),
    ];
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::articulate::{articulate, ArticulationQuality};
    use crate::forge::assemble::forge;
    use crate::forge::routes::Quality;

    #[test]
    fn winged_creature_wings_and_tail_become_stable_dynamic_bodies() {
        let mut f = forge("A winged dragon with a long tail", Quality { cells: 32, cage_cells: 8 }).unwrap();
        articulate(&mut f, ArticulationQuality::default()).unwrap();
        let ir = f.bundle.articulation_ir.as_ref().unwrap();
        let report = bridge(ir, &f.spec.prompt, 7);
        assert!(report.flexible_systems >= 2, "{report:?}");
        assert!(report.bodies.iter().any(|b| b.kind == "Cloth"), "{report:?}");
        assert!(report.bodies.iter().any(|b| b.kind == "Strand"), "{report:?}");
        assert!(report.all_passed(), "{report:?}");
    }
}
