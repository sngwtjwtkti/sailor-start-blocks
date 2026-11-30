//! Animation layering on top of `animctl`: 2D blend trees (directional locomotion), masked override layers and additive layers.
use crate::animctl::{Bone, Pose};
use glam::{Quat, Vec2};

/// Weights for a 2D blend tree via inverse-distance weighting; exact at sample points, always sums to 1.
pub fn blend2d_weights(points: &[Vec2], p: Vec2) -> Vec<f32> {
    if points.is_empty() { return vec![]; }
    if let Some(i) = points.iter().position(|q| q.distance_squared(p) < 1e-8) { let mut w = vec![0.0; points.len()]; w[i] = 1.0; return w; }
    let raw: Vec<f32> = points.iter().map(|q| 1.0 / q.distance_squared(p).powi(2)).collect(); let s: f32 = raw.iter().sum();
    raw.iter().map(|w| w / s).collect()
}
/// Blend any number of poses with weights (normalised; rotations accumulated with hemisphere correction).
pub fn blend_poses(poses: &[&Pose], weights: &[f32]) -> Pose {
    let n = poses[0].len(); let total: f32 = weights.iter().sum::<f32>().max(1e-6);
    (0..n).map(|b| {
        let mut t = glam::Vec3::ZERO; let mut q = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0); let ref_q = poses[0][b].r;
        for (p, w) in poses.iter().zip(weights) { let w = w / total; t += p[b].t * w; let r = if p[b].r.dot(ref_q) < 0.0 { -p[b].r } else { p[b].r }; q = Quat::from_xyzw(q.x + r.x * w, q.y + r.y * w, q.z + r.z * w, q.w + r.w * w); }
        Bone { t, r: q.normalize() }
    }).collect()
}
/// Per-bone mask: 1 for `root` and all of its descendants, 0 elsewhere. `parents[i]` is bone i's parent (None for the root).
pub fn mask_subtree(parents: &[Option<usize>], root: usize) -> Vec<f32> {
    (0..parents.len()).map(|mut i| { loop { if i == root { return 1.0; } match parents[i] { Some(p) => i = p, None => return 0.0 } } }).collect()
}
/// Override layer: lerp base toward layer by weight * mask.
pub fn apply_override(base: &Pose, layer: &Pose, weight: f32, mask: &[f32]) -> Pose {
    base.iter().zip(layer).zip(mask).map(|((b, l), m)| { let w = (weight * m).clamp(0.0, 1.0); Bone { t: b.t.lerp(l.t, w), r: b.r.slerp(l.r, w) } }).collect()
}
/// Additive layer: adds (layer relative to reference) on top of base, scaled by weight * mask.
pub fn apply_additive(base: &Pose, layer: &Pose, reference: &Pose, weight: f32, mask: &[f32]) -> Pose {
    base.iter().enumerate().map(|(i, b)| {
        let w = (weight * mask[i]).clamp(0.0, 1.0); let dr = layer[i].r * reference[i].r.inverse(); let dt = layer[i].t - reference[i].t;
        Bone { t: b.t + dt * w, r: (Quat::IDENTITY.slerp(dr, w) * b.r).normalize() }
    }).collect()
}

#[cfg(test)] mod tests {
    use super::*; use glam::Vec3;
    fn pose(angles: &[f32]) -> Pose { angles.iter().map(|a| Bone { t: Vec3::ZERO, r: Quat::from_rotation_y(*a) }).collect() }
    #[test] fn blend2d_is_exact_at_samples_and_normalised() {
        let pts = [Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0), Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0), Vec2::ZERO];
        assert_eq!(blend2d_weights(&pts, Vec2::new(1.0, 0.0))[3], 1.0);
        let w = blend2d_weights(&pts, Vec2::new(0.5, 0.5)); assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(w[0] > w[1] && w[3] > w[2], "forward-right leans to forward and right clips");
    }
    #[test] fn blend_poses_between_two_clips() {
        let (a, b) = (pose(&[0.0]), pose(&[1.0])); let m = blend_poses(&[&a, &b], &[0.5, 0.5]);
        assert!((m[0].r.angle_between(Quat::from_rotation_y(0.5))).abs() < 1e-4);
    }
    #[test] fn mask_selects_subtree_only() {
        let parents = [None, Some(0), Some(1), Some(0), Some(3)]; let m = mask_subtree(&parents, 1); assert_eq!(m, vec![0.0, 1.0, 1.0, 0.0, 0.0]);
        let base = pose(&[0.0; 5]); let layer = pose(&[1.0; 5]); let out = apply_override(&base, &layer, 1.0, &m);
        assert!(out[0].r.angle_between(Quat::IDENTITY) < 1e-5 && out[3].r.angle_between(Quat::IDENTITY) < 1e-5);
        assert!((out[1].r.angle_between(Quat::IDENTITY) - 1.0).abs() < 1e-4 && (out[2].r.angle_between(Quat::IDENTITY) - 1.0).abs() < 1e-4);
    }
    #[test] fn additive_adds_delta_and_zero_weight_is_identity() {
        let base = pose(&[0.3, 0.3]); let reference = pose(&[0.0, 0.0]); let layer = pose(&[0.5, 0.5]); let mask = [1.0, 0.0];
        let out = apply_additive(&base, &layer, &reference, 1.0, &mask);
        assert!((out[0].r.angle_between(Quat::IDENTITY) - 0.8).abs() < 1e-4 && (out[1].r.angle_between(Quat::IDENTITY) - 0.3).abs() < 1e-4);
        let same = apply_additive(&base, &layer, &reference, 0.0, &[1.0, 1.0]); assert!(same[0].r.angle_between(base[0].r) < 1e-5);
    }
}
