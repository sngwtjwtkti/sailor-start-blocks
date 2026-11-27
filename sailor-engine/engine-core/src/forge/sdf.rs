//! Signed distance of a body plan: round cones (organic) or rounded boxes
//! (hard surface), combined by smooth or hard union. Also reports which
//! segment owns a point, which becomes per-triangle semantic labels.
use super::plan::{BodyPlan, Segment, Shape};
use glam::Vec3;

fn round_cone(p: Vec3, s: &Segment) -> f32 {
    let (a, b) = (Vec3::from(s.a), Vec3::from(s.b));
    let ba = b - a; let l2 = ba.length_squared();
    let t = if l2 < 1e-12 { 0.0 } else { ((p - a).dot(ba) / l2).clamp(0.0, 1.0) };
    (p - (a + ba * t)).length() - (s.r0 + (s.r1 - s.r0) * t)
}

fn rounded_box(p: Vec3, s: &Segment) -> f32 {
    let (a, b) = (Vec3::from(s.a), Vec3::from(s.b));
    let axis = b - a; let len = axis.length();
    let u = if len < 1e-9 { Vec3::Y } else { axis / len };
    let refv = if u.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let v = u.cross(refv).normalize(); let w = u.cross(v);
    let q = p - (a + b) * 0.5;
    let r = (s.r0 + s.r1) * 0.5; let round = r * 0.18;
    let half = Vec3::new(len * 0.5 + r * 0.6, r * 0.95, r * 0.8) - Vec3::splat(round);
    let l = Vec3::new(q.dot(u).abs(), q.dot(v).abs(), q.dot(w).abs()) - half;
    l.max(Vec3::ZERO).length() + l.x.max(l.y.max(l.z)).min(0.0) - round
}

pub fn segment_distance(p: Vec3, s: &Segment) -> f32 {
    match s.shape { Shape::Capsule => round_cone(p, s), Shape::Box => rounded_box(p, s) }
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 { return a.min(b); }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Distance and owning segment.
pub fn eval(plan: &BodyPlan, p: Vec3) -> (f32, usize) {
    let mut d = f32::INFINITY; let mut best = f32::INFINITY; let mut owner = 0;
    for (i, s) in plan.segments.iter().enumerate() {
        let di = segment_distance(p, s);
        if di < best { best = di; owner = i; }
        d = if d.is_infinite() { di } else { smin(d, di, plan.blend) };
    }
    (d, owner)
}

pub fn distance(plan: &BodyPlan, p: Vec3) -> f32 { eval(plan, p).0 }

pub fn bounds(plan: &BodyPlan) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY); let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for s in &plan.segments {
        let r = s.r0.max(s.r1) * 1.3 + plan.blend;
        for p in [Vec3::from(s.a), Vec3::from(s.b)] { lo = lo.min(p - Vec3::splat(r)); hi = hi.max(p + Vec3::splat(r)); }
    }
    (lo, hi)
}
