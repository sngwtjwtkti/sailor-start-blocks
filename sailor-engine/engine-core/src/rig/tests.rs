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
fn every_pilot_passes_sg004() {
    for (a, p) in PILOTS {
        let (r, ex) = pilot(a, p, cq(), ArticulationQuality::default()).unwrap();
        let failed: Vec<_> = r.gates.iter().filter(|g| !g.passed).map(|g| format!("{} — {}", g.name, g.detail)).collect();
        assert!(failed.is_empty(), "{a:?}: {failed:#?}");
        assert!(ex.gltf.len() > 0 && ex.usda.len() > 0 && ex.blender.len() > 0);
    }
}
