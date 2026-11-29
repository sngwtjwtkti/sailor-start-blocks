//! Render budgeting: frustum culling, LOD with hysteresis, shadow cascade splits, and a frame-time quality governor.
use glam::{Mat4, Vec3, Vec4};

#[derive(Clone, Copy, Debug)]
pub struct Frustum { planes: [Vec4; 6] }
impl Frustum {
    /// From a view-projection matrix with 0..1 depth (wgpu).
    pub fn from_view_proj(m: Mat4) -> Self {
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let mut planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
        for p in &mut planes { *p /= p.truncate().length(); }
        Self { planes }
    }
    pub fn sphere_visible(&self, c: Vec3, r: f32) -> bool { self.planes.iter().all(|p| p.truncate().dot(c) + p.w >= -r) }
    pub fn aabb_visible(&self, c: Vec3, h: Vec3) -> bool {
        self.planes.iter().all(|p| { let n = p.truncate(); n.dot(c) + n.abs().dot(h) + p.w >= 0.0 })
    }
}

/// Visible object ids, nearest first (ties by id) so draw order is deterministic.
pub fn cull(objs: &[(u32, Vec3, f32)], f: &Frustum, cam: Vec3) -> Vec<u32> {
    let mut v: Vec<(f32, u32)> = objs.iter().filter(|o| f.sphere_visible(o.1, o.2)).map(|o| (o.1.distance(cam), o.0)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))); v.into_iter().map(|x| x.1).collect()
}

/// LOD index for a distance. `thresholds[i]` is where level i switches to i+1; `hyst` is the fraction of slack that stops flicker.
pub fn lod_level(dist: f32, thresholds: &[f32], current: usize, hyst: f32) -> usize {
    let mut l = current.min(thresholds.len());
    while l < thresholds.len() && dist > thresholds[l] * (1.0 + hyst) { l += 1; }
    while l > 0 && dist < thresholds[l - 1] * (1.0 - hyst) { l -= 1; }
    l
}

/// Practical split scheme: blend of logarithmic and uniform splits. Returns far plane of each cascade.
pub fn cascade_splits(near: f32, far: f32, n: usize, lambda: f32) -> Vec<f32> {
    (1..=n).map(|i| { let f = i as f32 / n as f32; lambda * near * (far / near).powf(f) + (1.0 - lambda) * (near + (far - near) * f) }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality { pub res_scale: f32, pub shadow_res: u32, pub particle_cap: usize, pub shadows: bool }
pub const TIERS: [Quality; 4] = [
    Quality { res_scale: 1.0, shadow_res: 2048, particle_cap: 2000, shadows: true },
    Quality { res_scale: 0.85, shadow_res: 1024, particle_cap: 1000, shadows: true },
    Quality { res_scale: 0.7, shadow_res: 512, particle_cap: 400, shadows: true },
    Quality { res_scale: 0.6, shadow_res: 0, particle_cap: 150, shadows: false },
];

/// Drops quality quickly when frames are slow, raises it slowly when there is headroom, never oscillates.
#[derive(Clone, Debug)]
pub struct Governor { pub tier: usize, pub target_ms: f32, slow: u32, fast: u32 }
impl Governor {
    pub fn new(target_ms: f32) -> Self { Self { tier: 0, target_ms, slow: 0, fast: 0 } }
    pub fn update(&mut self, frame_ms: f32) -> Quality {
        if frame_ms > self.target_ms * 1.1 { self.slow += 1; self.fast = 0; }
        else if frame_ms < self.target_ms * 0.7 { self.fast += 1; self.slow = 0; }
        else { self.slow = 0; self.fast = 0; }
        if self.slow >= 30 && self.tier < TIERS.len() - 1 { self.tier += 1; self.slow = 0; }
        if self.fast >= 240 && self.tier > 0 { self.tier -= 1; self.fast = 0; }
        TIERS[self.tier]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cam() -> Frustum {
        let v = Mat4::look_at_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y); let p = Mat4::perspective_rh(60f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        Frustum::from_view_proj(p * v)
    }
    #[test]
    fn frustum_keeps_front_and_drops_behind_sides_and_far() {
        let f = cam();
        assert!(f.sphere_visible(Vec3::new(0.0, 0.0, -10.0), 1.0));
        assert!(!f.sphere_visible(Vec3::new(0.0, 0.0, 10.0), 1.0), "behind"); assert!(!f.sphere_visible(Vec3::new(100.0, 0.0, -10.0), 1.0), "side");
        assert!(!f.sphere_visible(Vec3::new(0.0, 0.0, -500.0), 1.0), "beyond far"); assert!(f.sphere_visible(Vec3::new(12.0, 0.0, -10.0), 5.0), "big sphere straddling the edge");
        assert!(f.aabb_visible(Vec3::new(0.0, 0.0, -20.0), Vec3::ONE) && !f.aabb_visible(Vec3::new(0.0, 0.0, 20.0), Vec3::ONE));
    }
    #[test]
    fn cull_is_sorted_nearest_first_and_stable() {
        let objs = [(3, Vec3::new(0.0, 0.0, -30.0), 1.0), (1, Vec3::new(0.0, 0.0, -10.0), 1.0), (2, Vec3::new(0.0, 0.0, 10.0), 1.0), (4, Vec3::new(0.0, 0.0, -10.0), 1.0)];
        assert_eq!(cull(&objs, &cam(), Vec3::ZERO), [1, 4, 3]);
    }
    #[test]
    fn lod_does_not_flicker_at_the_boundary() {
        let t = [10.0, 30.0]; let mut l = 0;
        let mut changes = 0; for i in 0..200 { let d = 10.0 + 0.4 * ((i as f32) * 0.5).sin(); let n = lod_level(d, &t, l, 0.1); if n != l { changes += 1; } l = n; }
        assert_eq!(changes, 0, "jitter inside the hysteresis band must not switch");
        assert_eq!(lod_level(12.0, &t, 0, 0.1), 1); assert_eq!(lod_level(100.0, &t, 0, 0.1), 2); assert_eq!(lod_level(5.0, &t, 2, 0.1), 0);
    }
    #[test]
    fn cascade_splits_increase_and_end_at_far() {
        let s = cascade_splits(0.1, 200.0, 4, 0.7); assert!(s.windows(2).all(|w| w[1] > w[0]) && (s[3] - 200.0).abs() < 1e-3 && s[0] < 20.0, "{s:?}");
    }
    #[test]
    fn governor_degrades_fast_recovers_slow_and_does_not_oscillate() {
        let mut g = Governor::new(16.6);
        for _ in 0..29 { g.update(25.0); } assert_eq!(g.tier, 0); g.update(25.0); assert_eq!(g.tier, 1);
        for _ in 0..500 { g.update(25.0); } assert_eq!(g.tier, 3, "bottoms out");
        for _ in 0..239 { g.update(8.0); } assert_eq!(g.tier, 3); g.update(8.0); assert_eq!(g.tier, 2);
        let mut g = Governor::new(16.6); let mut flips = 0; let mut last = 0;
        for i in 0..2000 { g.update(if i % 2 == 0 { 20.0 } else { 9.0 }); if g.tier != last { flips += 1; last = g.tier; } } assert_eq!(flips, 0, "alternating frames never trip either counter");
    }
}
