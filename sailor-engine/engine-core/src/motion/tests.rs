use super::action::{compile, PhaseKind};
use super::layers::{EditCurve, Key, Tangent};
use super::physics::{hermite, lower_envelope, support_distance};
use super::sg005::pilot;
use crate::articulate::ArticulationQuality;
use crate::forge::routes::Quality;
use crate::forge::sg001::PILOTS;
use glam::Vec2;

#[test]
fn action_text_compiles_to_phases() {
    let s = compile("anticipation → takeoff → flight cycle → landing impact, happy");
    let k: Vec<_> = s.phases.iter().map(|p| p.kind.clone()).collect();
    assert!(s.unknown.is_empty(), "{:?}", s.unknown);
    assert_eq!(k[1..5], [PhaseKind::Anticipate, PhaseKind::Takeoff, PhaseKind::Fly, PhaseKind::FlyLand]);
    assert!(s.style.mood > 0.0);
    assert!(!compile("do a backflip-ish wobble").unknown.is_empty(), "unknown intent is reported");
}

#[test]
fn physics_helpers() {
    let (v, s) = hermite(0.0, 2.0, 1.0, 0.0, 1.0, 0.0); assert!(v.abs() < 1e-6 && (s - 2.0).abs() < 1e-5);
    let x = [0.0, -1.0, 0.0, 0.0, -0.5, 0.0]; let e = lower_envelope(&x, 1); for i in 0..x.len() { assert!(e[i] <= x[i] + 1e-6); }
    let sq = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    assert!(support_distance(&sq, 0.0, Vec2::splat(0.5)) < 0.0 && support_distance(&sq, 0.0, Vec2::splat(2.0)) > 0.0);
}

#[test]
fn curve_auto_tangents_do_not_overshoot() {
    let c = EditCurve { channel: "c".into(), keys: vec![Key { frame: 0.0, value: 0.0, tangent: Tangent::Auto }, Key { frame: 10.0, value: 1.0, tangent: Tangent::Auto }, Key { frame: 20.0, value: 1.0, tangent: Tangent::Auto }] };
    for f in 0..=20 { let v = c.at(f as f32); assert!((-1e-5..=1.0 + 1e-5).contains(&v), "{f}: {v}"); }
}

#[test]
fn every_pilot_passes_sg005() {
    for (a, p) in PILOTS {
        let r = pilot(a, p, Quality { cells: 64, cage_cells: 16 }, ArticulationQuality::default()).unwrap();
        let failed: Vec<_> = r.gates.iter().filter(|g| !g.passed).map(|g| format!("{} — {}", g.name, g.detail)).collect();
        assert!(failed.is_empty(), "{a:?}: {failed:#?}");
    }
}
