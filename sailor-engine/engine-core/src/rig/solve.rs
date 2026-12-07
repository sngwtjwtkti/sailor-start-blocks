//! Deterministic, allocation-light kinematic solvers shared by the control rig: analytic two-bone
//! IK with a pole, FABRIK, arc-length cubic spline sampling, swing/twist split, look-at aim and a
//! semi-implicit damped spring. Every solver is pure: same inputs, bit-identical outputs.
use glam::{Quat, Vec3};

/// Analytic two-bone IK. Returns the new mid and end positions. The target is clamped into the
/// reachable annulus, the bend plane is the one containing the pole, and lengths are exact.
pub fn two_bone(a: Vec3, b: Vec3, c: Vec3, target: Vec3, pole: Vec3) -> (Vec3, Vec3, bool) {
    let (l1, l2) = ((b - a).length(), (c - b).length());
    let to = target - a; let d_raw = to.length();
    let dir = if d_raw > 1e-9 { to / d_raw } else { (c - a).normalize_or_zero() };
    let lo = (l1 - l2).abs() + 1e-6; let hi = (l1 + l2) * 0.99999;
    let d = d_raw.clamp(lo, hi); let reached = d_raw >= lo && d_raw <= hi;
    let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();
    let mut perp = (pole - a) - dir * (pole - a).dot(dir);
    if perp.length_squared() < 1e-12 { perp = (b - a) - dir * (b - a).dot(dir); }
    if perp.length_squared() < 1e-12 { perp = dir.any_orthonormal_vector(); }
    let perp = perp.normalize();
    let mid = a + dir * (cos_a * l1) + perp * (sin_a * l1);
    (mid, a + dir * d, reached)
}

/// Bend (flexion) angle at the mid joint: 0 when the limb is straight, pi when folded flat.
pub fn bend_angle(a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let (u, w) = ((a - b).normalize_or_zero(), (c - b).normalize_or_zero());
    std::f32::consts::PI - u.dot(w).clamp(-1.0, 1.0).acos()
}

/// Two-bone IK that respects the mid joint's hinge range `bend = (lo, hi)` in radians of flexion.
/// A target that would hyper-extend or over-fold the joint is pulled along the same direction to
/// the nearest reachable distance, so the limb stays inside its range and lengths stay exact.
/// Returns (mid, end, reached) where `reached` is false if reach or the range clamped the target.
pub fn two_bone_limited(a: Vec3, b: Vec3, c: Vec3, target: Vec3, pole: Vec3, bend: (f32, f32)) -> (Vec3, Vec3, bool) {
    let (l1, l2) = ((b - a).length(), (c - b).length());
    let to = target - a; let d_raw = to.length();
    if l1 < 1e-9 || l2 < 1e-9 || d_raw < 1e-9 { return two_bone(a, b, c, target, pole); }
    let dir = to / d_raw;
    let lo_d = (l1 - l2).abs() + 1e-6; let hi_d = (l1 + l2) * 0.99999;
    let d = d_raw.clamp(lo_d, hi_d);
    let cos_i = ((l1 * l1 + l2 * l2 - d * d) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
    let bend_now = std::f32::consts::PI - cos_i.acos();
    let (lo, hi) = (bend.0.min(bend.1).max(0.0), bend.0.max(bend.1).min(std::f32::consts::PI));
    let bend_c = bend_now.clamp(lo, hi);
    if (bend_c - bend_now).abs() < 1e-7 { return two_bone(a, b, c, target, pole); }
    let d_c = (l1 * l1 + l2 * l2 + 2.0 * l1 * l2 * bend_c.cos()).max(0.0).sqrt().clamp(lo_d, hi_d);
    let (m, e, _) = two_bone(a, b, c, a + dir * d_c, pole);
    (m, e, false)
}

/// FABRIK on a chain of points with fixed root. Returns positions and the final end error.
pub fn fabrik(points: &[Vec3], target: Vec3, iters: usize, tol: f32) -> (Vec<Vec3>, f32) {
    let n = points.len(); let mut p = points.to_vec();
    if n < 2 { return (p, 0.0); }
    let len: Vec<f32> = (0..n - 1).map(|i| (points[i + 1] - points[i]).length()).collect();
    let total: f32 = len.iter().sum(); let root = p[0];
    if (target - root).length() >= total {
        let d = (target - root).normalize_or_zero();
        for i in 1..n { p[i] = p[i - 1] + d * len[i - 1]; }
        return (p.clone(), (p[n - 1] - target).length());
    }
    for _ in 0..iters {
        if (p[n - 1] - target).length() <= tol { break; }
        p[n - 1] = target;
        for i in (0..n - 1).rev() { let d = (p[i] - p[i + 1]).normalize_or_zero(); p[i] = p[i + 1] + d * len[i]; }
        p[0] = root;
        for i in 0..n - 1 { let d = (p[i + 1] - p[i]).normalize_or_zero(); p[i + 1] = p[i] + d * len[i]; }
    }
    let e = (p[n - 1] - target).length(); (p, e)
}

/// Cubic Bezier with an arc-length table, sampled at fractions of its length.
pub struct Spline { pts: [Vec3; 4], table: Vec<(f32, f32)>, pub length: f32 }
impl Spline {
    pub fn new(p0: Vec3, t0: Vec3, p3: Vec3, t1: Vec3, reach: f32) -> Self {
        let pts = [p0, p0 + t0 * reach / 3.0, p3 - t1 * reach / 3.0, p3];
        let n = 256; let mut table = vec![(0.0, 0.0)]; let mut prev = p0; let mut s = 0.0;
        for i in 1..=n { let u = i as f32 / n as f32; let q = Self::eval(&pts, u); s += (q - prev).length(); prev = q; table.push((u, s)); }
        Self { pts, table, length: s }
    }
    fn eval(p: &[Vec3; 4], u: f32) -> Vec3 { let v = 1.0 - u; p[0] * (v * v * v) + p[1] * (3.0 * v * v * u) + p[2] * (3.0 * v * u * u) + p[3] * (u * u * u) }
    /// Point at a fraction `f` of the arc length (0..=1).
    pub fn at(&self, f: f32) -> Vec3 {
        let s = f.clamp(0.0, 1.0) * self.length;
        let k = self.table.partition_point(|e| e.1 < s).clamp(1, self.table.len() - 1);
        let (a, b) = (self.table[k - 1], self.table[k]); let t = if b.1 > a.1 { (s - a.1) / (b.1 - a.1) } else { 0.0 };
        Self::eval(&self.pts, a.0 + (b.0 - a.0) * t)
    }
}

/// Twist component of `q` about unit `axis` (swing-twist decomposition).
pub fn twist(q: Quat, axis: Vec3) -> Quat {
    let v = Vec3::new(q.x, q.y, q.z); let p = axis * v.dot(axis);
    let t = Quat::from_xyzw(p.x, p.y, p.z, q.w); if t.length_squared() < 1e-12 { Quat::IDENTITY } else { t.normalize() }
}

/// Minimal rotation taking direction `from` to `to`.
pub fn arc(from: Vec3, to: Vec3) -> Quat {
    let (a, b) = (from.normalize_or_zero(), to.normalize_or_zero());
    if a == Vec3::ZERO || b == Vec3::ZERO { Quat::IDENTITY } else { Quat::from_rotation_arc(a, b) }
}

/// Critically-dampable spring on a point (semi-implicit Euler, fixed step).
#[derive(Debug, Clone, Copy)]
pub struct Spring { pub pos: Vec3, pub vel: Vec3 }
impl Spring {
    pub fn step(&mut self, goal: Vec3, stiffness: f32, damping: f32, dt: f32) {
        let acc = (goal - self.pos) * stiffness - self.vel * damping;
        self.vel += acc * dt; self.pos += self.vel * dt;
    }
}
