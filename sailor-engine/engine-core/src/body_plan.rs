//! Body-plan graph for any creature: a tree of tapered segments (spine, limbs, tails, necks, wings, tentacles) that
//! yields one smooth SDF and one joint per segment. Humans, quadrupeds, insects, serpents and seeded unknowns share it.
use glam::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub struct Segment { pub parent: Option<usize>, pub dir: Vec3, pub length: f32, pub r0: f32, pub r1: f32, pub kind: Kind }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Kind { Spine, Neck, Head, Leg, Arm, Tail, Wing, Tentacle }

#[derive(Clone, Debug, PartialEq, Default)]
pub struct BodyPlan { pub root: Vec3, pub segs: Vec<Segment> }

fn smin(a: f32, b: f32, k: f32) -> f32 { let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0); b + (a - b) * h - k * h * (1.0 - h) }

impl BodyPlan {
    pub fn add(&mut self, parent: Option<usize>, dir: Vec3, length: f32, r0: f32, r1: f32, kind: Kind) -> usize {
        self.segs.push(Segment { parent, dir: dir.normalize(), length, r0, r1, kind }); self.segs.len() - 1 }
    pub fn start(&self, i: usize) -> Vec3 { match self.segs[i].parent { Some(p) => self.end(p), None => self.root } }
    pub fn end(&self, i: usize) -> Vec3 { self.start(i) + self.segs[i].dir * self.segs[i].length }
    /// Chain of `n` segments curling by `bend` radians each about `axis`.
    pub fn chain(&mut self, mut parent: Option<usize>, mut dir: Vec3, n: usize, len: f32, r0: f32, r1: f32, bend: f32, axis: Vec3, kind: Kind) -> usize {
        let q = glam::Quat::from_axis_angle(axis.normalize(), bend);
        for k in 0..n { let t0 = k as f32 / n as f32; let t1 = (k + 1) as f32 / n as f32;
            parent = Some(self.add(parent, dir, len / n as f32, r0 + (r1 - r0) * t0, r0 + (r1 - r0) * t1, kind)); dir = q * dir; }
        parent.unwrap()
    }
    pub fn sdf(&self, p: Vec3) -> f32 {
        let mut d = 1.0e3f32;
        for i in 0..self.segs.len() { let (a, b) = (self.start(i), self.end(i)); let s = &self.segs[i];
            let ab = b - a; let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let r = s.r0 + (s.r1 - s.r0) * t; let mut e = (p - (a + ab * t)).length() - r;
            if s.kind == Kind::Wing { let n = ab.cross(Vec3::Y).normalize_or(Vec3::Z); e = e.max((p - a).dot(n).abs() - 0.006); }
            d = smin(d, e, (s.r0.min(s.r1) * 0.6).max(0.004)); }
        d
    }
    /// One joint per segment at its start, parented like the segments.
    pub fn joints(&self) -> Vec<(Option<usize>, Vec3)> { (0..self.segs.len()).map(|i| (self.segs[i].parent, self.start(i))).collect() }
    pub fn feet(&self) -> Vec<Vec3> { (0..self.segs.len()).filter(|i| self.segs[*i].kind == Kind::Leg && !self.segs.iter().any(|s| s.parent == Some(*i))).map(|i| self.end(i)).collect() }

    pub fn legged(legs: usize, height: f32, body_len: f32, seed: u32) -> Self {
        let mut r = Rng(seed.wrapping_mul(2654435761).wrapping_add(1));
        let mut b = BodyPlan { root: Vec3::new(0.0, height, -body_len * 0.5), segs: vec![] };
        let pairs = (legs / 2).max(1); let spine = b.chain(None, Vec3::Z, pairs.max(2), body_len, 0.09 * body_len + 0.02, 0.07 * body_len + 0.02, 0.0, Vec3::X, Kind::Spine);
        for k in 0..pairs { let at = if pairs == 1 { spine } else { k * pairs.max(2) / pairs };
            for s in [-1.0f32, 1.0] { let up = b.add(Some(at), Vec3::new(s * 0.5, -1.0, 0.1 * r.f()), height * 0.55, 0.035, 0.025, Kind::Leg);
                b.add(Some(up), Vec3::new(s * 0.1, -1.0, -0.15), height * 0.55, 0.025, 0.015, Kind::Leg); } }
        let neck = b.chain(Some(spine), Vec3::new(0.0, 0.8, 1.0), 2, 0.2 + 0.2 * r.f(), 0.05, 0.035, -0.3, Vec3::X, Kind::Neck);
        b.add(Some(neck), Vec3::new(0.0, -0.2, 1.0), 0.12, 0.06, 0.04, Kind::Head);
        b.chain(Some(0), Vec3::new(0.0, 0.2, -1.0), 6, 0.3 + 0.4 * r.f(), 0.03, 0.006, 0.18, Vec3::X, Kind::Tail);
        b
    }
    pub fn serpent(len: f32, seed: u32) -> Self { let mut r = Rng(seed | 1); let mut b = BodyPlan { root: Vec3::new(0.0, 0.05, 0.0), segs: vec![] };
        let mut dir = Vec3::Z; let mut last = None; for k in 0..24 { let t = k as f32 / 24.0; dir = (glam::Quat::from_rotation_y((t * 9.0).sin() * 0.35 + 0.05 * r.f()) * dir).normalize();
            last = Some(b.add(last, dir, len / 24.0, 0.05 * (1.0 - 0.8 * t) + 0.008, 0.05 * (1.0 - 0.8 * (t + 1.0 / 24.0)) + 0.008, Kind::Spine)); }
        b.add(last, dir, 0.08, 0.04, 0.03, Kind::Head); b }
    /// A winged creature: legged base plus two membrane wings on the shoulder segment.
    pub fn winged(seed: u32) -> Self { let mut b = Self::legged(4, 0.5, 0.7, seed); let at = 1;
        for s in [-1.0f32, 1.0] { let w = b.chain(Some(at), Vec3::new(s, 0.6, 0.0), 3, 0.8, 0.05, 0.01, s * -0.3, Vec3::Z, Kind::Wing); let _ = w; } b }
    /// Any seeded creature: leg count, proportions and appendages from the seed.
    pub fn from_seed(seed: u32) -> Self { let mut r = Rng(seed ^ 0x9e37_79b9);
        match (r.f() * 4.0) as u32 { 0 => Self::serpent(1.0 + r.f(), seed), 1 => Self::winged(seed),
            _ => { let mut b = Self::legged(2 * (1 + (r.f() * 4.0) as usize), 0.3 + 0.6 * r.f(), 0.5 + 0.8 * r.f(), seed);
                if r.f() > 0.5 { for s in [-1.0f32, 1.0] { b.chain(Some(b.segs.len() / 3), Vec3::new(s, 0.0, 1.0), 5, 0.5, 0.03, 0.008, 0.25, Vec3::Y, Kind::Tentacle); } } b } } }
}
struct Rng(u32);
impl Rng { fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; (self.0 >> 8) as f32 / (1u32 << 24) as f32 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn quadruped_stands_on_four_feet_and_hexapod_on_six() {
        for (n, h) in [(4usize, 0.6f32), (6, 0.3)] { let b = BodyPlan::legged(n, h, 0.8, 3); let f = b.feet();
            assert_eq!(f.len(), n); assert!(f.iter().all(|p| p.y < 0.12 * h + 0.02), "{f:?}"); }
    }
    #[test] fn every_segment_is_solid_and_has_a_parented_joint() {
        for seed in 0..12 { let b = BodyPlan::from_seed(seed); assert!(!b.segs.is_empty());
            for i in 0..b.segs.len() { let m = (b.start(i) + b.end(i)) * 0.5; assert!(b.sdf(m) < 0.0, "seed {seed} seg {i}"); }
            let j = b.joints(); assert_eq!(j.len(), b.segs.len()); assert!(j.iter().enumerate().all(|(i, (p, _))| p.map_or(true, |p| p < i))); }
    }
    #[test] fn wings_are_thin_membranes_and_seeds_differ() {
        let b = BodyPlan::winged(5); let i = b.segs.iter().position(|s| s.kind == Kind::Wing).unwrap();
        let m = (b.start(i) + b.end(i)) * 0.5; let n = b.segs[i].dir.cross(Vec3::Y).normalize();
        assert!(b.sdf(m) < 0.0 && b.sdf(m + n * 0.02) > 0.0);
        assert_ne!(BodyPlan::from_seed(1), BodyPlan::from_seed(2));
    }
}
