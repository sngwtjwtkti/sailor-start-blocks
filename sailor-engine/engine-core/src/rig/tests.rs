use super::solve::{fabrik, two_bone, Spline};
use super::sg004::pilot;
use crate::articulate::ArticulationQuality;
use crate::forge::routes::Quality;
use crate::forge::sg001::PILOTS;
use glam::Vec3;

fn cq() -> Quality { Quality { cells: 64, cage_cells: 16 } }

#[test]
fn two_bone_reaches_and_keeps_lengths() {
    let (a, b, c) = (Vec3::ZERO, Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, -2.0, 0.0));
    let t = Vec3::new(0.3, -1.5, 0.2);
    let (m, e, ok) = two_bone(a, b, c, t, Vec3::new(0.0, -1.0, -1.0));
    assert!(ok && (e - t).length() < 1e-5);
    assert!(((m - a).length() - 1.0).abs() < 1e-5 && ((e - m).length() - 1.0).abs() < 1e-5);
    assert!(m.z < 0.0, "knee bends toward the pole");
}

#[test]
fn fabrik_and_spline_are_consistent() {
    let pts = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0, Vec3::X * 3.0];
    let (p, e) = fabrik(&pts, Vec3::new(1.5, 1.5, 0.0), 64, 1e-6);
    assert!(e < 1e-4); for w in p.windows(2) { assert!(((w[1] - w[0]).length() - 1.0).abs() < 1e-4); }
    let s = Spline::new(Vec3::ZERO, Vec3::X, Vec3::X * 3.0, Vec3::X, 3.0);
    assert!((s.at(0.5) - Vec3::X * 1.5).length() < 1e-3 && (s.length - 3.0).abs() < 1e-3);
}

#[test]
fn declared_joint_dof_limits_clamp_hinge_rotation() {
    use super::solve::clamp_rotation_to_dofs;
    use crate::canon::graph::Dof;
    use glam::{Quat, Vec3};
    let dofs = [Dof { axis: Vec3::X.into(), min: -0.4, max: 0.2, rest: 0.0 }];
    let clamped = clamp_rotation_to_dofs(Quat::from_rotation_x(1.0), &dofs);
    let angle = 2.0 * clamped.x.atan2(clamped.w);
    assert!((angle - 0.2).abs() < 1e-4, "expected 0.2 rad, got {angle}");
}

#[test]
fn valid_joint_rotation_is_preserved_and_multi_axis_limits_hold() {
    use super::solve::clamp_rotation_to_dofs;
    use crate::canon::graph::Dof;
    use glam::{Quat, Vec3};
    let one = [Dof { axis: Vec3::X.into(), min: -0.4, max: 0.2, rest: 0.0 }];
    let valid = Quat::from_rotation_x(0.1);
    let preserved = clamp_rotation_to_dofs(valid, &one);
    assert!(preserved.dot(valid).abs() > 0.99999);

    let two = [
        Dof { axis: Vec3::X.into(), min: -0.2, max: 0.2, rest: 0.0 },
        Dof { axis: Vec3::Y.into(), min: -0.3, max: 0.3, rest: 0.0 },
    ];
    let clamped = clamp_rotation_to_dofs(Quat::from_rotation_x(0.8) * Quat::from_rotation_y(-0.7), &two);
    let x = 2.0 * clamped.x.atan2(clamped.w);
    let y = 2.0 * clamped.y.atan2(clamped.w);
    assert!(x.abs() <= 0.205, "x DOF out of bounds: {x}");
    assert!(y.abs() <= 0.305, "y DOF out of bounds: {y}");
}

#[test]
fn every_pilot_passes_sg004() {
    for (a, p) in PILOTS {
        let (r, ex) = pilot(a, p, cq(), ArticulationQuality::default()).unwrap();
        let failed: Vec<_> = r.gates.iter().filter(|g| !g.passed).map(|g| format!("{} — {}", g.name, g.detail)).collect();
        assert!(failed.is_empty(), "{a:?}: {failed:#?}");
        assert!(ex.gltf.len() > 0 && ex.usda.len() > 0 && ex.blender.len() > 0);
    }
}
