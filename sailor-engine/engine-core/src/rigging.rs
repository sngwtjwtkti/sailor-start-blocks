//! Production rig building blocks: dual-quaternion skinning, pole-target two-bone IK,
//! damped secondary springs and keyframe clips with cross-fades. All deterministic, no allocation in hot paths.
use glam::{Mat4, Quat, Vec3, Vec4};

/// Unit dual quaternion (real = rotation, dual = 0.5 · translation ⊗ rotation) for rigid joint transforms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DualQuat { pub real: Quat, pub dual: Quat }

// CPU reference of the WGSL `skin()` DQS path (used by tests and tools).
#[allow(dead_code)]
impl DualQuat {
    pub fn from_rt(r: Quat, t: Vec3) -> Self {
        let r = r.normalize();
        let d = Quat::from_xyzw(t.x, t.y, t.z, 0.0) * r;
        Self { real: r, dual: Quat::from_xyzw(d.x * 0.5, d.y * 0.5, d.z * 0.5, d.w * 0.5) }
    }
    /// Rigid part of a joint matrix (scale is discarded, as DQS assumes rigid bones).
    pub fn from_mat4(m: Mat4) -> Self { let (_, r, t) = m.to_scale_rotation_translation(); Self::from_rt(r, t) }
    pub fn translation(&self) -> Vec3 { let t = self.dual * self.real.conjugate(); Vec3::new(t.x, t.y, t.z) * 2.0 }
    pub fn to_mat4(&self) -> Mat4 { Mat4::from_rotation_translation(self.real, self.translation()) }
    pub fn transform_point(&self, p: Vec3) -> Vec3 { self.real * p + self.translation() }
    /// Weighted blend with hemisphere alignment to the first influence, then normalized:
    /// keeps volume on twisting joints instead of the linear-blend "candy wrapper".
    pub fn blend(dqs: &[(DualQuat, f32)]) -> Self {
        let Some(&(pivot, _)) = dqs.first() else { return Self::from_rt(Quat::IDENTITY, Vec3::ZERO) };
        let (mut r, mut d) = (Vec4::ZERO, Vec4::ZERO);
        for &(q, w) in dqs {
            let s = if Vec4::from(q.real).dot(Vec4::from(pivot.real)) < 0.0 { -w } else { w };
            r += Vec4::from(q.real) * s; d += Vec4::from(q.dual) * s;
        }
        let len = r.length();
        if !(len > 1e-8) { return Self::from_rt(Quat::IDENTITY, Vec3::ZERO); }
        let (r, d) = (r / len, d / len);
        // Remove the component of the dual part that is not orthogonal to the real part (keeps it unit).
        let d = d - r * r.dot(d);
        Self { real: Quat::from_vec4(r), dual: Quat::from_vec4(d) }
    }
    /// GPU palette encoding: column 0 real, column 1 dual, rest identity padding.
    pub fn encode(&self) -> [[f32; 4]; 4] { [self.real.into(), self.dual.into(), [0.0; 4], [0.0, 0.0, 0.0, 1.0]] }
}

/// Two-bone IK with pole target. Returns the solved mid (knee/elbow) and end positions.
/// The chain keeps its segment lengths; unreachable targets are clamped to full reach along the root→target line.
pub fn two_bone_ik(root: Vec3, mid: Vec3, end: Vec3, target: Vec3, pole: Vec3) -> (Vec3, Vec3) {
    let (a, b) = ((mid - root).length(), (end - mid).length());
    let to = target - root; let dist = to.length();
    if !(dist > 1e-6) || !to.is_finite() || a < 1e-6 || b < 1e-6 { return (mid, end); }
    let dir = to / dist;
    let reach = dist.clamp((a - b).abs() + 1e-4, a + b - 1e-4);
    // Law of cosines for the angle at the root.
    let cos_root = ((a * a + reach * reach - b * b) / (2.0 * a * reach)).clamp(-1.0, 1.0);
    let mut bend = (pole - root) - dir * (pole - root).dot(dir);
    if bend.length_squared() < 1e-10 { bend = (mid - root) - dir * (mid - root).dot(dir); }
    if bend.length_squared() < 1e-10 { bend = dir.any_orthonormal_vector(); }
    let bend = bend.normalize();
    let new_mid = root + dir * (a * cos_root) + bend * (a * (1.0 - cos_root * cos_root).max(0.0).sqrt());
    (new_mid, root + dir * reach)
}

/// Human-like hinge ranges (radians of flexion, 0 = straight) for the real-time characters.
pub const KNEE_BEND: (f32, f32) = (0.0, 2.55);
pub const ELBOW_BEND: (f32, f32) = (0.0, 2.65);

/// Flexion at the mid joint: 0 when straight, pi when folded flat.
pub fn bend_angle(root: Vec3, mid: Vec3, end: Vec3) -> f32 {
    let (u, w) = ((root - mid).normalize_or_zero(), (end - mid).normalize_or_zero());
    std::f32::consts::PI - u.dot(w).clamp(-1.0, 1.0).acos()
}

/// `two_bone_ik` that keeps the mid joint inside `bend = (min, max)` flexion. A target that would
/// hyper-extend or over-fold the joint is moved along the same line to the nearest distance the joint
/// allows, so a knee or elbow never bends the wrong way and segment lengths stay exact.
pub fn two_bone_ik_limited(root: Vec3, mid: Vec3, end: Vec3, target: Vec3, pole: Vec3, bend: (f32, f32)) -> (Vec3, Vec3) {
    let (a, b) = ((mid - root).length(), (end - mid).length());
    let to = target - root; let dist = to.length();
    if !(dist > 1e-6) || !to.is_finite() || a < 1e-6 || b < 1e-6 { return (mid, end); }
    let (lo_d, hi_d) = ((a - b).abs() + 1e-4, a + b - 1e-4);
    let reach = dist.clamp(lo_d, hi_d);
    let cos_i = ((a * a + b * b - reach * reach) / (2.0 * a * b)).clamp(-1.0, 1.0);
    let now = std::f32::consts::PI - cos_i.acos();
    let (lo, hi) = (bend.0.min(bend.1).max(0.0), bend.0.max(bend.1).min(std::f32::consts::PI));
    let want = now.clamp(lo, hi);
    if (want - now).abs() < 1e-7 { return two_bone_ik(root, mid, end, target, pole); }
    let d = (a * a + b * b + 2.0 * a * b * want.cos()).max(0.0).sqrt().clamp(lo_d, hi_d);
    two_bone_ik(root, mid, end, root + (to / dist) * d, pole)
}

/// Critically-tunable damped spring for secondary motion (straps, hair, capes). Semi-implicit Euler, fixed-step safe.
#[derive(Clone, Copy, Debug)]
pub struct Spring { pub pos: Vec3, pub vel: Vec3, pub stiffness: f32, pub damping: f32 }
impl Spring {
    pub fn new(pos: Vec3, stiffness: f32, damping: f32) -> Self { Self { pos, vel: Vec3::ZERO, stiffness, damping } }
    pub fn step(&mut self, target: Vec3, dt: f32) {
        if !(dt > 0.0) || !target.is_finite() { return; }
        let acc = (target - self.pos) * self.stiffness - self.vel * self.damping;
        self.vel += acc * dt; self.pos += self.vel * dt;
        if !self.pos.is_finite() { self.pos = target; self.vel = Vec3::ZERO; }
    }
}

/// Local joint pose: translation offset, rotation, scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointPose { pub t: Vec3, pub r: Quat, pub s: Vec3 }
impl Default for JointPose { fn default() -> Self { Self { t: Vec3::ZERO, r: Quat::IDENTITY, s: Vec3::ONE } } }
impl JointPose {
    pub fn lerp(a: &Self, b: &Self, w: f32) -> Self { Self { t: a.t.lerp(b.t, w), r: a.r.slerp(b.r, w).normalize(), s: a.s.lerp(b.s, w) } }
}
pub type Pose = Vec<JointPose>;

#[derive(Clone, Debug)]
pub struct Key { pub time: f32, pub pose: JointPose }
#[derive(Clone, Debug)]
pub struct Channel { pub joint: usize, pub keys: Vec<Key> }
#[derive(Clone, Debug)]
pub struct Clip { pub name: &'static str, pub duration: f32, pub looping: bool, pub channels: Vec<Channel> }
impl Clip {
    pub fn sample(&self, time: f32, joints: usize) -> Pose {
        let mut pose = vec![JointPose::default(); joints];
        let t = if self.looping && self.duration > 0.0 { time.rem_euclid(self.duration) } else { time.clamp(0.0, self.duration) };
        for c in &self.channels {
            if c.joint >= joints || c.keys.is_empty() { continue; }
            let i = c.keys.partition_point(|k| k.time <= t);
            pose[c.joint] = if i == 0 { c.keys[0].pose } else if i >= c.keys.len() { c.keys[c.keys.len() - 1].pose } else {
                let (k0, k1) = (&c.keys[i - 1], &c.keys[i]);
                let span = (k1.time - k0.time).max(1e-6);
                JointPose::lerp(&k0.pose, &k1.pose, (t - k0.time) / span)
            };
        }
        pose
    }
    /// Built-in right-arm wave used as the default upper-body overlay demo.
    pub fn wave() -> Self {
        let rot = |z: f32, x: f32| JointPose { r: Quat::from_rotation_z(z) * Quat::from_rotation_x(x), ..Default::default() };
        Self { name: "wave", duration: 1.2, looping: true, channels: vec![
            Channel { joint: 6, keys: vec![Key { time: 0.0, pose: rot(2.4, 0.0) }, Key { time: 1.2, pose: rot(2.4, 0.0) }] },
            Channel { joint: 7, keys: vec![Key { time: 0.0, pose: rot(0.5, 0.0) }, Key { time: 0.6, pose: rot(-0.3, 0.0) }, Key { time: 1.2, pose: rot(0.5, 0.0) }] },
        ] }
    }
}

/// Cross-fading clip player: `play` starts a timed fade from whatever is showing to the new clip (or to none).
#[derive(Clone, Debug, Default)]
pub struct Animator { current: Option<(Clip, f32)>, previous: Option<(Clip, f32)>, fade: f32, fade_time: f32 }
impl Animator {
    pub fn play(&mut self, clip: Option<Clip>, fade_time: f32) {
        self.previous = self.current.take(); self.current = clip.map(|c| (c, 0.0));
        self.fade_time = fade_time.max(0.0); self.fade = 0.0;
    }
    pub fn step(&mut self, dt: f32) {
        if !(dt > 0.0) { return; }
        if let Some((_, t)) = &mut self.current { *t += dt; }
        if let Some((_, t)) = &mut self.previous { *t += dt; }
        self.fade = if self.fade_time <= 0.0 { 1.0 } else { (self.fade + dt / self.fade_time).min(1.0) };
        if self.fade >= 1.0 { self.previous = None; }
    }
    /// Overlay pose and per-joint weight (0 = untouched base layer).
    pub fn evaluate(&self, joints: usize) -> (Pose, Vec<f32>) {
        let mask = |c: &Clip| { let mut m = vec![0.0; joints]; for ch in &c.channels { if ch.joint < joints { m[ch.joint] = 1.0; } } m };
        let none = || (vec![JointPose::default(); joints], vec![0.0; joints]);
        let cur = self.current.as_ref().map(|(c, t)| (c.sample(*t, joints), mask(c))).unwrap_or_else(none);
        let Some((pc, pt)) = &self.previous else { let w = self.fade; return (cur.0, cur.1.iter().map(|m| m * w).collect()) };
        let prev = (pc.sample(*pt, joints), mask(pc));
        let w = self.fade;
        let pose = (0..joints).map(|j| {
            let a = if prev.1[j] > 0.0 { prev.0[j] } else { cur.0[j] };
            let b = if cur.1[j] > 0.0 { cur.0[j] } else { prev.0[j] };
            JointPose::lerp(&a, &b, w)
        }).collect();
        let weights = (0..joints).map(|j| prev.1[j] * (1.0 - w) + cur.1[j] * w).collect();
        (pose, weights)
    }
    pub fn current_name(&self) -> Option<&'static str> { self.current.as_ref().map(|(c, _)| c.name) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dual_quat_round_trips_and_stays_unit() {
        let m = Mat4::from_rotation_translation(Quat::from_rotation_y(1.1) * Quat::from_rotation_x(-0.4), Vec3::new(0.3, -1.2, 2.0));
        let dq = DualQuat::from_mat4(m);
        assert!(dq.to_mat4().abs_diff_eq(m, 1e-5));
        let p = Vec3::new(0.2, 0.5, -0.7);
        assert!((dq.transform_point(p) - m.transform_point3(p)).length() < 1e-5);
        let b = DualQuat::blend(&[(dq, 0.3), (DualQuat::from_rt(Quat::from_rotation_z(2.0), Vec3::X), 0.7)]);
        assert!((b.real.length() - 1.0).abs() < 1e-5 && Vec4::from(b.real).dot(Vec4::from(b.dual)).abs() < 1e-5);
    }
    #[test]
    fn dual_quat_blend_is_sign_invariant_and_identity_for_one_bone() {
        let q = DualQuat::from_rt(Quat::from_rotation_x(0.8), Vec3::new(1.0, 2.0, 3.0));
        let neg = DualQuat { real: -q.real, dual: -q.dual };
        let p = Vec3::new(0.1, 0.4, 0.2);
        let a = DualQuat::blend(&[(q, 0.5), (q, 0.5)]).transform_point(p);
        let b = DualQuat::blend(&[(q, 0.5), (neg, 0.5)]).transform_point(p);
        assert!((a - q.transform_point(p)).length() < 1e-5 && (a - b).length() < 1e-5);
    }
    #[test]
    fn dqs_preserves_volume_where_linear_blend_collapses() {
        // 180° twist between two bones: linear blending collapses the point onto the axis, DQS keeps its radius.
        let (a, b) = (Mat4::IDENTITY, Mat4::from_rotation_y(std::f32::consts::PI * 0.999));
        let p = Vec3::new(0.1, 0.0, 0.0);
        let lbs = (a * 0.5 + b * 0.5).transform_point3(p);
        let dqs = DualQuat::blend(&[(DualQuat::from_mat4(a), 0.5), (DualQuat::from_mat4(b), 0.5)]).transform_point(p);
        assert!(lbs.length() < 0.01, "linear blend pinches");
        assert!((dqs.length() - 0.1).abs() < 1e-4, "dqs keeps radius");
    }
    #[test]
    fn ik_reaches_target_keeps_lengths_and_bends_toward_pole() {
        let (root, mid, end) = (Vec3::ZERO, Vec3::new(0.0, -0.42, 0.0), Vec3::new(0.0, -0.84, 0.0));
        let target = Vec3::new(0.0, -0.6, 0.1);
        let (m, e) = two_bone_ik(root, mid, end, target, Vec3::new(0.0, -0.4, 1.0));
        assert!((e - target).length() < 1e-3);
        assert!(((m - root).length() - 0.42).abs() < 1e-4 && ((e - m).length() - 0.42).abs() < 1e-4);
        assert!(m.z > 0.1, "knee points at the pole");
        let (m2, _) = two_bone_ik(root, mid, end, target, Vec3::new(0.0, -0.4, -1.0));
        assert!(m2.z < 0.0, "flipping the pole flips the bend");
    }
    #[test]
    fn ik_clamps_unreachable_targets() {
        let (m, e) = two_bone_ik(Vec3::ZERO, Vec3::Y * -0.42, Vec3::Y * -0.84, Vec3::new(0.0, -5.0, 0.0), Vec3::Z);
        assert!(((e - Vec3::ZERO).length() - 0.84).abs() < 1e-3 && m.is_finite() && e.is_finite());
        let (m, e) = two_bone_ik(Vec3::ZERO, Vec3::Y * -0.42, Vec3::Y * -0.84, Vec3::splat(f32::NAN), Vec3::Z);
        assert!(m.is_finite() && e.is_finite());
    }
    #[test]
    fn spring_lags_then_settles() {
        let mut s = Spring::new(Vec3::ZERO, 120.0, 14.0);
        s.step(Vec3::X, 1.0 / 60.0);
        assert!(s.pos.x > 0.0 && s.pos.x < 0.5, "lags behind");
        for _ in 0..600 { s.step(Vec3::X, 1.0 / 60.0); }
        assert!((s.pos - Vec3::X).length() < 1e-3);
    }
    #[test]
    fn clips_interpolate_and_cross_fade() {
        let clip = Clip::wave();
        let mid = clip.sample(0.3, 15)[7].r; let (k0, k1) = (Quat::from_rotation_z(0.5), Quat::from_rotation_z(-0.3));
        assert!(mid.angle_between(k0.slerp(k1, 0.5)) < 1e-3);
        assert!(clip.sample(1.5, 15)[7].r.angle_between(clip.sample(0.3, 15)[7].r) < 1e-3, "loops");
        let mut a = Animator::default();
        a.play(Some(clip), 0.25); a.step(0.125);
        let (_, w) = a.evaluate(15);
        assert!((w[6] - 0.5).abs() < 1e-4 && w[0] == 0.0, "half way through the fade");
        for _ in 0..10 { a.step(0.1); }
        assert_eq!(a.evaluate(15).1[6], 1.0);
        a.play(None, 0.2); a.step(0.1);
        assert!((a.evaluate(15).1[6] - 0.5).abs() < 1e-4, "fades back out");
    }

    #[test] fn limited_ik_keeps_knee_and_elbow_inside_their_range_with_exact_lengths() {
        let (r, m, e) = (Vec3::ZERO, Vec3::Y * -0.42, Vec3::Y * -0.84);
        let (mut lo, mut hi, mut unlimited_hi) = (f32::MAX, f32::MIN, f32::MIN);
        for i in 0..600 {
            let u = i as f32 / 599.0; let ang = u * 12.0; let dist = 0.02 + u * 1.6;
            let t = Vec3::new(ang.sin() * 0.7, -ang.cos() * 0.9, ang.sin() * ang.cos() * 0.5).normalize_or_zero() * dist;
            let (nm, ne) = two_bone_ik_limited(r, m, e, t, Vec3::Z, KNEE_BEND);
            assert!(((nm - r).length() - 0.42).abs() < 1e-4 && ((ne - nm).length() - 0.42).abs() < 1e-4, "lengths exact at {i}");
            let b = bend_angle(r, nm, ne); lo = lo.min(b); hi = hi.max(b);
            let (um, ue) = two_bone_ik(r, m, e, t, Vec3::Z); unlimited_hi = unlimited_hi.max(bend_angle(r, um, ue));
        }
        assert!(lo >= KNEE_BEND.0 - 1e-3 && hi <= KNEE_BEND.1 + 1e-3, "bend {lo:.3}..{hi:.3}");
        assert!(unlimited_hi > KNEE_BEND.1 + 0.3, "the old solver does fold past the limit ({unlimited_hi:.2} rad), so this test exercises the clamp");
    }
    #[test] fn limited_ik_equals_unlimited_inside_the_range() {
        let (r, m, e) = (Vec3::ZERO, Vec3::Y * -0.42, Vec3::Y * -0.84); let t = Vec3::new(0.1, -0.6, 0.2);
        let a = two_bone_ik(r, m, e, t, Vec3::Z); let b = two_bone_ik_limited(r, m, e, t, Vec3::Z, ELBOW_BEND);
        assert!((a.0 - b.0).length() < 1e-6 && (a.1 - b.1).length() < 1e-6);
    }
}
