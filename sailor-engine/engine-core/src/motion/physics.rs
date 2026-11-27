//! Physical constraint helpers: centre of mass from per-bone masses, support polygons,
//! smoothing that never violates a one-sided bound, and C1 Hermite pieces for momentum-true
//! vertical profiles (ballistic flight is integrated exactly, never keyframed).
use crate::rig::eval::Pose;
use crate::rig::metarig::ControlRig;
use glam::{Vec2, Vec3};

pub const G: f32 = 9.81;

/// Mass-weighted centre of the body (bone midpoints weighted by r²·length).
pub fn com(rig: &ControlRig, mass: &[f32], p: &Pose) -> Vec3 {
    let w = rig.world(p); let (mut s, mut m) = (Vec3::ZERO, 0.0f32);
    for (i, j) in rig.sk.joints.iter().enumerate() { if mass[i] <= 0.0 { continue; } let c = w[i].apply((j.head + j.tail) * 0.5); s += c * mass[i]; m += mass[i]; }
    if m > 0.0 { s / m } else { Vec3::ZERO }
}

/// Convex hull (counter-clockwise) of planar points.
pub fn hull(mut pts: Vec<Vec2>) -> Vec<Vec2> {
    pts.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap().then(a.y.partial_cmp(&b.y).unwrap())); pts.dedup_by(|a, b| (*a - *b).length() < 1e-6);
    if pts.len() < 3 { return pts; }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut h: Vec<Vec2> = vec![];
    for pass in 0..2 { let start = h.len(); let it: Vec<Vec2> = if pass == 0 { pts.clone() } else { pts.iter().rev().copied().collect() };
        for p in it { while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], p) <= 0.0 { h.pop(); } h.push(p); } h.pop(); }
    h
}

/// Signed distance from `p` to the support region (hull of contacts inflated by `margin`); ≤ 0 inside.
pub fn support_distance(contacts: &[Vec2], margin: f32, p: Vec2) -> f32 {
    let h = hull(contacts.to_vec());
    let seg = |a: Vec2, b: Vec2| { let d = b - a; let t = if d.length_squared() > 0.0 { ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 }; (a + d * t - p).length() };
    match h.len() {
        0 => f32::MAX, 1 => (h[0] - p).length() - margin, 2 => seg(h[0], h[1]) - margin,
        n => {
            let inside = (0..n).all(|i| (h[(i + 1) % n] - h[i]).perp_dot(p - h[i]) >= 0.0);
            let d = (0..n).map(|i| seg(h[i], h[(i + 1) % n])).fold(f32::MAX, f32::min);
            if inside { -d - margin } else { d - margin }
        }
    }
}

/// Moving minimum followed by a moving mean of the same window: the result is smooth and never
/// above the input, so a required crouch is always met.
pub fn lower_envelope(x: &[f32], half: usize) -> Vec<f32> {
    let n = x.len(); if n == 0 { return vec![]; }
    let mn: Vec<f32> = (0..n).map(|i| x[i.saturating_sub(half)..(i + half + 1).min(n)].iter().copied().fold(f32::MAX, f32::min)).collect();
    (0..n).map(|i| { let s = &mn[i.saturating_sub(half)..(i + half + 1).min(n)]; s.iter().sum::<f32>() / s.len() as f32 }).collect()
}

pub fn moving_mean(x: &[f32], half: usize) -> Vec<f32> {
    let n = x.len(); (0..n).map(|i| { let s = &x[i.saturating_sub(half)..(i + half + 1).min(n)]; s.iter().sum::<f32>() / s.len() as f32 }).collect()
}

/// Cubic Hermite from (p0, slope s0) to (p1, slope s1) over duration d; returns value and slope at time t.
pub fn hermite(p0: f32, s0: f32, p1: f32, s1: f32, d: f32, t: f32) -> (f32, f32) {
    if d <= 1e-6 { return (p1, s1); }
    let u = (t / d).clamp(0.0, 1.0); let (m0, m1) = (s0 * d, s1 * d);
    let (u2, u3) = (u * u, u * u * u);
    let v = (2.0 * u3 - 3.0 * u2 + 1.0) * p0 + (u3 - 2.0 * u2 + u) * m0 + (-2.0 * u3 + 3.0 * u2) * p1 + (u3 - u2) * m1;
    let dv = (6.0 * u2 - 6.0 * u) * p0 + (3.0 * u2 - 4.0 * u + 1.0) * m0 + (-6.0 * u2 + 6.0 * u) * p1 + (3.0 * u2 - 2.0 * u) * m1;
    (v, dv / d)
}

pub fn smoothstep(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) }
