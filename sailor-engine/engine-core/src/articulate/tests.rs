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

