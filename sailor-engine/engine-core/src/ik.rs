//! Inverse kinematics: FABRIK chains with length preservation, look-at with angular limits, and terrain foot planting (pelvis drop + two-bone legs).
use crate::rigging::{two_bone_ik_limited, KNEE_BEND};
use glam::{Quat, Vec3};

/// FABRIK. `joints` are world positions root→tip; segment lengths are preserved. Returns whether the tip reached the target.
pub fn fabrik(joints: &mut [Vec3], target: Vec3, iterations: usize, tol: f32) -> bool {
    let n = joints.len(); if n < 2 { return true; }
    let len: Vec<f32> = joints.windows(2).map(|w| w[0].distance(w[1])).collect(); let total: f32 = len.iter().sum(); let root = joints[0];
    if root.distance(target) >= total { // out of reach: stretch straight toward the target
        let d = (target - root).normalize_or_zero(); for i in 1..n { joints[i] = joints[i - 1] + d * len[i - 1]; } return false;
    }
    for _ in 0..iterations {
        if joints[n - 1].distance(target) < tol { return true; }
        joints[n - 1] = target; for i in (0..n - 1).rev() { let d = (joints[i] - joints[i + 1]).normalize_or_zero(); joints[i] = joints[i + 1] + d * len[i]; }
        joints[0] = root; for i in 1..n { let d = (joints[i] - joints[i - 1]).normalize_or_zero(); joints[i] = joints[i - 1] + d * len[i - 1]; }
    }
    joints[n - 1].distance(target) < tol * 4.0
}
/// Rotation that turns `forward` toward `target` from `pos`, clamped to `max_angle` radians away from `forward`.
pub fn look_at_limited(pos: Vec3, forward: Vec3, target: Vec3, max_angle: f32) -> Quat {
    let f = forward.normalize(); let want = (target - pos).normalize_or_zero(); if want == Vec3::ZERO { return Quat::IDENTITY; }
    let full = Quat::from_rotation_arc(f, want); let ang = f.angle_between(want);
    if ang <= max_angle { full } else { Quat::IDENTITY.slerp(full, max_angle / ang) }
}
pub struct FootPlant { pub hip: Vec3, pub knee: Vec3, pub foot: Vec3, pub pelvis_drop: f32 }
/// Plants one leg on the ground. `ground(x,z)` is terrain height; `foot_h` is the ankle height above the sole. Returns solved knee/foot and how far the pelvis should drop.
pub fn plant_leg(hip: Vec3, knee: Vec3, foot: Vec3, foot_h: f32, ground: &dyn Fn(f32, f32) -> f32, forward: Vec3) -> FootPlant {
    let target = Vec3::new(foot.x, ground(foot.x, foot.z) + foot_h, foot.z); let reach = hip.distance(knee) + knee.distance(foot);
    let drop = (hip.distance(target) - reach).max(0.0); // how much the leg is overextended; the caller lowers the pelvis by this
    let (k, f) = two_bone_ik_limited(hip, knee, foot, target, hip + forward * 10.0 + knee - hip, KNEE_BEND);
    FootPlant { hip, knee: k, foot: f, pelvis_drop: drop }
}
/// Pelvis offset for two planted legs: lower the pelvis by the larger foot drop so neither leg overextends, never raise it.
pub fn pelvis_offset(left_ground_y: f32, right_ground_y: f32, rest_foot_y: f32) -> f32 { (left_ground_y.min(right_ground_y) - rest_foot_y).min(0.0) }

#[cfg(test)] mod tests {
    use super::*;
    fn arm() -> Vec<Vec3> { (0..5).map(|i| Vec3::new(i as f32, 0.0, 0.0)).collect() }
    #[test] fn fabrik_reaches_a_reachable_target_and_keeps_bone_lengths() {
        let mut j = arm(); let ok = fabrik(&mut j, Vec3::new(2.0, 2.5, 1.0), 32, 0.001);
        assert!(ok && j[4].distance(Vec3::new(2.0, 2.5, 1.0)) < 0.01, "tip {:?}", j[4]); assert_eq!(j[0], Vec3::ZERO);
        for w in j.windows(2) { assert!((w[0].distance(w[1]) - 1.0).abs() < 1e-3, "bone length {}", w[0].distance(w[1])); }
    }
    #[test] fn fabrik_stretches_toward_unreachable_targets() {
        let mut j = arm(); let ok = fabrik(&mut j, Vec3::new(0.0, 10.0, 0.0), 8, 0.001);
        assert!(!ok); assert!((j[4] - Vec3::new(0.0, 4.0, 0.0)).length() < 1e-4);
    }
    #[test] fn look_at_clamps_to_limit() {
        let q = look_at_limited(Vec3::ZERO, Vec3::NEG_Z, Vec3::X * 5.0, 0.5); assert!((q.angle_between(Quat::IDENTITY) - 0.5).abs() < 1e-4);
        let q2 = look_at_limited(Vec3::ZERO, Vec3::NEG_Z, Vec3::new(0.1, 0.0, -5.0), 0.5); let dir = q2 * Vec3::NEG_Z; assert!(dir.angle_between(Vec3::new(0.1, 0.0, -5.0)) < 1e-3);
    }
    #[test] fn foot_lands_on_sloped_ground_with_leg_lengths_intact() {
        let ground = |x: f32, _z: f32| 0.3 * x; // slope
        let (hip, knee, foot) = (Vec3::new(0.5, 1.0, 0.0), Vec3::new(0.5, 0.5, 0.1), Vec3::new(0.5, 0.0, 0.0));
        let p = plant_leg(hip, knee, foot, 0.08, &ground, Vec3::Z);
        assert!((p.foot.y - (0.15 + 0.08)).abs() < 0.01, "foot y {}", p.foot.y);
        assert!((hip.distance(p.knee) - hip.distance(knee)).abs() < 0.01 && (p.knee.distance(p.foot) - knee.distance(foot)).abs() < 0.01);
    }
    #[test] fn pelvis_drops_for_lower_ground_and_never_rises() {
        assert!((pelvis_offset(-0.2, 0.0, 0.0) + 0.2).abs() < 1e-6); assert_eq!(pelvis_offset(0.3, 0.2, 0.0), 0.0);
    }
}
