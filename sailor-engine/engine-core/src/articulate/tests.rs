use super::deform::{dqs, lbs, pose, rest_pose, Xf};
use super::sg003::{pilot, score};
use super::{articulate, skeleton, ArticulationQuality};
use crate::forge::assemble::forge;
use crate::forge::routes::Quality;
use crate::forge::sg001::PILOTS;
use glam::{Quat, Vec3};

fn cq() -> Quality { Quality { cells: 64, cage_cells: 16 } }

#[test]
fn dqs_matches_rigid_transform_and_keeps_distance_under_twist() {
    let a = Xf { r: Quat::IDENTITY, t: Vec3::ZERO }; let b = Xf { r: Quat::from_rotation_y(3.0), t: Vec3::ZERO };
    let p = Vec3::new(1.0, 0.5, 0.0);
    assert!((dqs(p, &[1, 0, 0, 0], &[1.0, 0.0, 0.0, 0.0], &[a, b]) - b.apply(p)).length() < 1e-4);
    let (l, d) = (lbs(p, &[0, 1, 0, 0], &[0.5, 0.5, 0.0, 0.0], &[a, b]), dqs(p, &[0, 1, 0, 0], &[0.5, 0.5, 0.0, 0.0], &[a, b]));
    let rad = |v: Vec3| Vec3::new(v.x, 0.0, v.z).length();
    assert!(rad(l) < 0.2, "LBS candy-wraps a near-180° twist");
    assert!((rad(d) - 1.0).abs() < 1e-3, "DQS keeps the radius");
}

#[test]
fn rest_pose_is_identity_and_weights_partition_unity() {
    let mut f = forge(PILOTS[0].1, cq()).unwrap();
    let o = articulate(&mut f, ArticulationQuality::default()).unwrap();
    let sk = skeleton::compile(&f).unwrap(); let x = pose(&sk, &rest_pose(&sk));
    assert!(x.iter().all(|t| t.t.length() < 1e-5));
    assert!(o.weights.max_sum_error < 1e-4 && o.weights.max_influences <= 4);
    assert!(f.bundle.validate().is_empty(), "{:?}", f.bundle.validate());
    assert_eq!(f.bundle.articulation.as_ref().unwrap().shapes.len(), 52);
}

#[test]
fn loop_closures_reject_same_chain() {
    let f = forge(PILOTS[4].1, cq()).unwrap(); let mut sk = skeleton::compile(&f).unwrap();
    let leaf = sk.joints.iter().position(|j| j.parent.is_some()).unwrap();
    assert!(sk.close_loop(0, leaf).is_err());
    let hands: Vec<usize> = sk.joints.iter().enumerate().filter(|(_, j)| j.name.contains("arm")).map(|(i, _)| i).collect();
    let (a, b) = (hands.iter().find(|&&i| sk.joints[i].name.contains(".l")).copied(), hands.iter().find(|&&i| sk.joints[i].name.contains(".r")).copied());
    if let (Some(a), Some(b)) = (a, b) { assert!(sk.close_loop(a, b).is_ok()); assert_eq!(sk.loops.len(), 1); }
}

#[test]
fn hard_surface_binds_rigidly_and_organic_gets_face() {
    let mech = pilot(PILOTS[4].0, PILOTS[4].1, cq(), ArticulationQuality::default()).unwrap();
    assert!(mech.outcome.weights.rigid && mech.outcome.face.is_none());
    let human = pilot(PILOTS[1].0, PILOTS[1].1, cq(), ArticulationQuality::default()).unwrap();
    assert!(human.outcome.face.is_some() && human.outcome.skeleton.twist >= 4);
    let _ = score;
}


#[test]
fn universal_ir_covers_structure_continuum_and_geometry_bindings() {
    let mut f = forge(PILOTS[3].1, cq()).unwrap();
    let outcome = articulate(&mut f, ArticulationQuality::default()).unwrap();
    let ir = f.bundle.articulation_ir.as_ref().expect("F3 must write the universal articulation IR");
    assert!(ir.validate().is_empty(), "{:?}", ir.validate());
    assert!(!ir.bodies.is_empty());
    assert!(!ir.joints.is_empty());
    assert!(!ir.kinematic_forests.is_empty());
    assert!(!ir.geometry_bindings.is_empty());
    assert!(!ir.skinning_bindings.is_empty());
    let canonical_weighted_vertices: std::collections::BTreeSet<u32> = ir.skinning_bindings.iter()
        .flat_map(|binding| binding.vertex_weights.iter().map(|vertex| vertex.vertex_index)).collect();
    assert_eq!(canonical_weighted_vertices.len(), f.bundle.mesh.as_ref().unwrap().positions.len());
    assert!(ir.skinning_bindings.iter().all(|binding| binding.max_normalization_error <= 1e-4));
    assert!(outcome.weights.rigid || outcome.weights.biharmonic_iterations > 0);
    assert!(outcome.weights.rigid || outcome.weights.biharmonic_energy_after <= outcome.weights.biharmonic_energy_before + 1e-5);
    assert!(ir.mesh_inference.regions.iter().all(|region|
        region.joint_hypotheses.iter().all(|hypothesis| hypothesis.confidence <= 0.68)));
    assert!(!ir.mesh_inference.regions.is_empty(), "raw mesh structure observations were not produced");
    assert!(ir.mesh_inference.source_geometry_hash.is_some());
    assert!(ir.continuum_systems.iter().any(|c| c.kind == crate::canon::articulation::ContinuumKind::Ribbon));
    assert!(ir.hypotheses.iter().any(|h| h.state == crate::canon::articulation::HypothesisState::Alternative));
    assert!(ir.validation.passed, "{:?}", ir.validation.errors);
    assert_eq!(outcome.universal_validation, ir.validation);
    assert_eq!(ir.validation.pose_results.len(), ir.validation.tested_pose_count);
    assert_eq!(ir.validation.constraint_results.len(), ir.validation.tested_constraint_count);
    assert!(ir.validation.constraint_results.iter().all(|c| c.solver_evaluated && c.residual.map_or(false, |value| value <= 1e-4)));
    assert!(ir.validation.metrics.iter().find(|m| m.name == "constraint_solver_coverage").unwrap().passed);
    assert!(crate::canon::cross_validate(&f.graph, &f.bundle, &f.rig).is_empty());
}

#[test]
fn movement_intent_is_supported_or_explicitly_blocked() {
    let mut f = forge("A winged dragon that can fly, fold its wings, and walk", cq()).unwrap();
    articulate(&mut f, ArticulationQuality::default()).unwrap();
    let ir = f.bundle.articulation_ir.as_ref().unwrap();
    assert!(ir.motion_capabilities.iter().any(|c| c.action == "aerial_locomotion" && c.state == crate::canon::articulation::CapabilityState::Supported));
    assert!(ir.motion_capabilities.iter().any(|c| c.action == "wing_folding" && c.state == crate::canon::articulation::CapabilityState::Supported));
    assert!(ir.motion_capabilities.iter().any(|c| c.action == "terrestrial_locomotion" && c.state == crate::canon::articulation::CapabilityState::Supported));
}

#[test]
fn flexible_tentacles_use_soft_continuum_articulation() {
    let mut f = forge("A soft-bodied character with two long flexible tentacles", cq()).unwrap();
    articulate(&mut f, ArticulationQuality::default()).unwrap();
    let ir = f.bundle.articulation_ir.as_ref().unwrap();
    assert!(ir.validate().is_empty(), "{:?}", ir.validate());
    assert!(ir.bodies.iter().any(|body| body.physical_class == crate::canon::articulation::BodyClass::Soft));
    assert!(ir.continuum_systems.iter().any(|system| system.simulation_profile == "tentacle_xpbd_chain"));
    assert!(ir.deformation_systems.iter().any(|system| system.method == crate::canon::articulation::DeformationMethod::XpbdSoftBody));
    assert!(ir.motion_capabilities.iter().any(|capability|
        capability.action == "tentacular_locomotion"
            && capability.state == crate::canon::articulation::CapabilityState::Supported));
}

#[test]
fn independent_articulation_roots_compile_to_separate_kinematic_forests() {
    let f = forge(PILOTS[4].1, cq()).unwrap();
    let mut sk = skeleton::compile(&f).unwrap();
    let mut second_root = sk.joints.iter().find(|joint| joint.parent.is_none()).unwrap().clone();
    second_root.name = "independent_mechanical_root".into();
    second_root.parent = None;
    second_root.segment = None;
    second_root.role = skeleton::Role::Body;
    second_root.head += Vec3::new(5.0, 0.0, 0.0);
    second_root.tail += Vec3::new(5.0, 0.0, 0.0);
    sk.joints.push(second_root);
    let (_, joints, forests) = super::intelligence::KinematicGraphCompiler::compile(&f, &sk);
    assert_eq!(forests.len(), 2);
    assert!(forests.iter().all(|forest| forest.root_body_ids.len() == 1));
    let forest_joint_count: usize = forests.iter().map(|forest| forest.joint_ids.len()).sum();
    assert_eq!(forest_joint_count, joints.len());
}

#[test]
fn sg003_f3_gates_run_across_all_six_required_pilot_archetypes() {
    let report = super::sg003::run(cq(), ArticulationQuality::default()).unwrap();
    assert_eq!(report.pilots.len(), PILOTS.len());
    let required = [
        "universal_articulation_ir",
        "morphology_and_geometry_coverage",
        "canonical_skinning_complete",
        "biharmonic_skinning_refinement",
        "explicit_movement_capabilities",
        "continuum_deformation_samples",
        "mechanical_constraints_separate_from_kinematics",
        "uncertainty_and_alternatives_preserved",
        "learned_model_rights_gate",
        "f3_validation_report",
        "canonical_valid",
    ];
    let mut failures = Vec::new();
    for pilot in &report.pilots {
        for name in required {
            match pilot.gates.iter().find(|gate| gate.name == name) {
                Some(gate) if gate.passed => {}
                Some(gate) => failures.push(format!("{:?} / {name}: {}", pilot.archetype, gate.detail)),
                None => failures.push(format!("{:?} / {name}: missing gate", pilot.archetype)),
            }
        }
    }
    assert!(failures.is_empty(), "F3 failed the six-archetype pilot matrix:\n{}", failures.join("\n"));
}
