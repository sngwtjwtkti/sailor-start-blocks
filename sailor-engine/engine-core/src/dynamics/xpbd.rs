//! Sprint 006 Stage 2 — deterministic XPBD core for cloth, strands and flexible chains.
//! Distance constraints with compliance (stretch, shear, bend-by-skip), sphere/capsule/plane
//! colliders with friction, kinematic anchors, substepping. No threads, no randomness, fixed
//! iteration order: same inputs give bit-identical results on every machine.
use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct Dist { pub a: usize, pub b: usize, pub rest: f32, pub compliance: f32, pub soft: bool }

#[derive(Debug, Clone, Copy)]
pub enum Collider { Sphere { c: Vec3, r: f32 }, Capsule { a: Vec3, b: Vec3, r: f32 }, Plane { y: f32 } }

#[derive(Debug, Clone, Copy)]
pub struct Params { pub gravity: Vec3, pub damping: f32, pub friction: f32, pub thickness: f32, pub substeps: u32, pub iterations: u32 }

impl Default for Params {
    fn default() -> Self { Self { gravity: Vec3::new(0.0, -9.81, 0.0), damping: 0.4, friction: 0.3, thickness: 0.004, substeps: 6, iterations: 4 } }
}

#[derive(Debug, Clone)]
pub struct Sim {
    pub x: Vec<Vec3>,
    pub v: Vec<Vec3>,
    pub inv_m: Vec<f32>,
    pub dist: Vec<Dist>,
    pub colliders: Vec<Collider>,
    pub params: Params,
    anchors: Vec<Option<Vec3>>,
    anchor_from: Vec<Vec3>,
}

impl Sim {
    pub fn new(x: Vec<Vec3>, mass: Vec<f32>, params: Params) -> Self {
        let n = x.len();
        Self { v: vec![Vec3::ZERO; n], inv_m: mass.iter().map(|m| if *m > 0.0 { 1.0 / m } else { 0.0 }).collect(), x, dist: vec![], colliders: vec![], params, anchors: vec![None; n], anchor_from: vec![Vec3::ZERO; n] }
    }
    pub fn link(&mut self, a: usize, b: usize, compliance: f32) { let rest = (self.x[a] - self.x[b]).length(); self.dist.push(Dist { a, b, rest, compliance, soft: false }) }
    /// Shear/bend links resist deformation but legitimately change length, so diagnostics skip them.
    pub fn link_soft(&mut self, a: usize, b: usize, compliance: f32) { self.link(a, b, compliance); self.dist.last_mut().unwrap().soft = true }
    /// Makes a particle kinematic: it stops simulating and follows whatever `set_anchor` provides.
    pub fn pin(&mut self, i: usize) { self.inv_m[i] = 0.0; self.anchors[i] = Some(self.x[i]); self.anchor_from[i] = self.x[i] }
    /// Kinematic targets are reached by linear motion across the substeps of the next `step`, never by teleporting.
    pub fn set_anchor(&mut self, i: usize, p: Vec3) { if self.inv_m[i] == 0.0 { self.anchor_from[i] = self.x[i]; self.anchors[i] = Some(p) } }

    pub fn step(&mut self, dt: f32) {
        let sub = self.params.substeps.max(1);
        let h = dt / sub as f32;
        let damp = (-self.params.damping * h).exp();
        let n = self.x.len();
        for sidx in 0..sub {
            let tl = (sidx + 1) as f32 / sub as f32;
            let prev = self.x.clone();
            for i in 0..n {
                if self.inv_m[i] > 0.0 { self.v[i] = (self.v[i] + self.params.gravity * h) * damp; self.x[i] += self.v[i] * h }
                else if let Some(a) = self.anchors[i] { self.x[i] = self.anchor_from[i].lerp(a, tl) }
            }
            let mut lambda = vec![0.0f32; self.dist.len()];
            for _ in 0..self.params.iterations.max(1) {
                for (k, c) in self.dist.iter().enumerate() {
                    let (wa, wb) = (self.inv_m[c.a], self.inv_m[c.b]);
                    let w = wa + wb; if w == 0.0 { continue }
                    let d = self.x[c.a] - self.x[c.b];
                    let len = d.length(); if len < 1e-9 { continue }
                    let alpha = c.compliance / (h * h);
                    let dl = (-(len - c.rest) - alpha * lambda[k]) / (w + alpha);
                    lambda[k] += dl;
                    let g = d / len;
                    self.x[c.a] += g * (wa * dl); self.x[c.b] -= g * (wb * dl);
                }
                self.collide(&prev);
            }
            for i in 0..n { self.v[i] = if self.inv_m[i] > 0.0 { (self.x[i] - prev[i]) / h } else { Vec3::ZERO } }
        }
    }

    fn collide(&mut self, prev: &[Vec3]) {
        let (th, mu) = (self.params.thickness, self.params.friction.clamp(0.0, 1.0));
        for i in 0..self.x.len() {
            if self.inv_m[i] == 0.0 { continue }
            for c in &self.colliders {
                let (n, depth) = match *c {
                    Collider::Sphere { c, r } => { let d = self.x[i] - c; let l = d.length(); if l < r + th { (if l > 1e-9 { d / l } else { Vec3::Y }, r + th - l) } else { continue } }
                    Collider::Capsule { a, b, r } => {
                        let ab = b - a; let t = ((self.x[i] - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
                        let d = self.x[i] - (a + ab * t); let l = d.length();
                        if l < r + th { (if l > 1e-9 { d / l } else { Vec3::Y }, r + th - l) } else { continue }
                    }
                    Collider::Plane { y } => { if self.x[i].y < y + th { (Vec3::Y, y + th - self.x[i].y) } else { continue } }
                };
                self.x[i] += n * depth;
                let delta = self.x[i] - prev[i];
                let tangential = delta - n * delta.dot(n);
                self.x[i] -= tangential * mu;
            }
        }
    }

    // ---- diagnostics (what autopilot and SG-006 read) ----
    pub fn finite(&self) -> bool { self.x.iter().all(|p| p.is_finite()) && self.v.iter().all(|p| p.is_finite()) }
    pub fn max_stretch(&self) -> f32 { self.dist.iter().filter(|c| !c.soft).map(|c| ((self.x[c.a] - self.x[c.b]).length() - c.rest).abs() / c.rest.max(1e-9)).fold(0.0, f32::max) }
    pub fn mean_stretch(&self) -> f32 { let h: Vec<&Dist> = self.dist.iter().filter(|c| !c.soft).collect(); if h.is_empty() { 0.0 } else { h.iter().map(|c| ((self.x[c.a] - self.x[c.b]).length() - c.rest).abs() / c.rest.max(1e-9)).sum::<f32>() / h.len() as f32 } }
    pub fn max_speed(&self) -> f32 { self.v.iter().map(|v| v.length()).fold(0.0, f32::max) }
    /// Deepest penetration into any collider beyond the collision thickness (metres, ≥ 0).
    pub fn penetration(&self) -> f32 {
        let mut worst = 0.0f32;
        for (i, p) in self.x.iter().enumerate() {
            if self.inv_m[i] == 0.0 { continue }
            for c in &self.colliders {
                let d = match *c {
                    Collider::Sphere { c, r } => r - (*p - c).length(),
                    Collider::Capsule { a, b, r } => { let ab = b - a; let t = ((*p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0); r - (*p - (a + ab * t)).length() }
                    Collider::Plane { y } => y - p.y,
                };
                worst = worst.max(d);
            }
        }
        worst
    }
    /// FNV-1a over the exact position bits: equal hashes mean bit-identical simulations.
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for p in &self.x { for c in [p.x, p.y, p.z] { h ^= c.to_bits() as u64; h = h.wrapping_mul(0x100000001b3) } }
        h
    }
}

/// Rectangular cloth with structural, shear and skip-one bend links. Top row (j = 0) is not pinned
/// here; callers pin what their garment attaches to.
pub fn cloth_grid(w: usize, h: usize, spacing: f32, origin: Vec3, density: f32, stretch: f32, shear: f32, bend: f32, params: Params) -> Sim {
    let mut x = Vec::with_capacity(w * h);
    for j in 0..h { for i in 0..w { x.push(origin + Vec3::new(i as f32 * spacing, -(j as f32) * spacing, 0.0)) } }
    let mass = vec![density * spacing * spacing; w * h];
    let mut s = Sim::new(x, mass, params);
    let id = |i: usize, j: usize| j * w + i;
    for j in 0..h { for i in 0..w {
        if i + 1 < w { s.link(id(i, j), id(i + 1, j), stretch) }
        if j + 1 < h { s.link(id(i, j), id(i, j + 1), stretch) }
        if i + 1 < w && j + 1 < h { s.link_soft(id(i, j), id(i + 1, j + 1), shear); s.link_soft(id(i + 1, j), id(i, j + 1), shear) }
        if i + 2 < w { s.link_soft(id(i, j), id(i + 2, j), bend) }
        if j + 2 < h { s.link_soft(id(i, j), id(i, j + 2), bend) }
    } }
    s
}

/// A strand (hair, fur guide, feather rachis, tail): root pinned, stretch links plus skip-one bend.
pub fn strand(n: usize, length: f32, root: Vec3, dir: Vec3, linear_density: f32, stretch: f32, bend: f32, params: Params) -> Sim {
    let seg = length / (n - 1) as f32; let d = dir.normalize();
    let x: Vec<Vec3> = (0..n).map(|i| root + d * (seg * i as f32)).collect();
    let mut s = Sim::new(x, vec![linear_density * seg; n], params);
    for i in 0..n - 1 { s.link(i, i + 1, stretch) }
    for i in 0..n.saturating_sub(2) { s.link_soft(i, i + 2, bend) }
    s.pin(0);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hanging_cloth() -> Sim {
        let mut s = cloth_grid(16, 16, 0.05, Vec3::new(0.0, 1.0, 0.0), 0.2, 1e-7, 1e-6, 1e-3, Params { substeps: 8, iterations: 4, ..Default::default() });
        for i in 0..16 { s.pin(i) }
        s
    }

    #[test]
    fn hanging_cloth_settles_without_stretching() {
        let mut s = hanging_cloth();
        for _ in 0..240 { s.step(1.0 / 60.0) }
        assert!(s.finite());
        assert!(s.max_stretch() < 0.05, "max stretch {}", s.max_stretch());
        assert!(s.mean_stretch() < 0.015, "mean stretch {}", s.mean_stretch());
        assert!(s.max_speed() < 0.2, "settled: {}", s.max_speed());
        for i in 0..16 { assert_eq!(s.x[i].y, 1.0, "pinned particles never move") }
        assert!(s.x[15 * 16].y < 0.4, "cloth actually hangs");
    }

    #[test]
    fn cloth_drapes_over_a_sphere_without_penetration() {
        let mut s = cloth_grid(20, 20, 0.04, Vec3::new(-0.38, 0.9, -0.38), 0.2, 1e-7, 1e-6, 5e-4, Params { substeps: 8, iterations: 6, friction: 0.5, ..Default::default() });
        // lay the sheet flat (rotate the grid into the XZ plane)
        for j in 0..20 { for i in 0..20 { s.x[j * 20 + i] = Vec3::new(-0.38 + i as f32 * 0.04, 0.9, -0.38 + j as f32 * 0.04) } }
        for c in s.dist.iter_mut() { c.rest = c.rest.max(0.0) }
        s.dist.clear();
        let id = |i: usize, j: usize| j * 20 + i;
        for j in 0..20 { for i in 0..20 {
            if i + 1 < 20 { s.link(id(i, j), id(i + 1, j), 1e-7) } if j + 1 < 20 { s.link(id(i, j), id(i, j + 1), 1e-7) }
            if i + 1 < 20 && j + 1 < 20 { s.link(id(i, j), id(i + 1, j + 1), 1e-6); s.link(id(i + 1, j), id(i, j + 1), 1e-6) }
            if i + 2 < 20 { s.link(id(i, j), id(i + 2, j), 5e-4) } if j + 2 < 20 { s.link(id(i, j), id(i, j + 2), 5e-4) }
        } }
        s.colliders.push(Collider::Sphere { c: Vec3::new(0.0, 0.3, 0.0), r: 0.25 });
        s.colliders.push(Collider::Plane { y: 0.0 });
        for _ in 0..300 { s.step(1.0 / 60.0) }
        assert!(s.finite());
        assert!(s.penetration() < 1e-3, "penetration {}", s.penetration());
        assert!(s.mean_stretch() < 0.03, "mean stretch {}", s.mean_stretch());
        assert!(s.x[id(10, 10)].y > 0.52, "centre rests on top of the sphere: {}", s.x[id(10, 10)].y);
        assert!(s.max_speed() < 0.5, "settled: {}", s.max_speed());
    }

    #[test]
    fn simulation_is_bit_deterministic() {
        let run = || { let mut s = hanging_cloth(); s.colliders.push(Collider::Sphere { c: Vec3::new(0.3, 0.5, 0.1), r: 0.2 }); for _ in 0..90 { s.step(1.0 / 60.0) } s.hash() };
        assert_eq!(run(), run());
    }

    #[test]
    fn strand_lags_its_root_and_keeps_its_length() {
        let mut s = strand(12, 0.3, Vec3::new(0.0, 1.0, 0.0), -Vec3::Y, 0.02, 1e-7, 1e-2, Params { substeps: 8, iterations: 4, damping: 0.3, ..Default::default() });
        let mut max_lag = 0.0f32;
        for f in 0..180 {
            let rx = (f as f32 / 60.0 * std::f32::consts::TAU * 0.8).sin() * 0.15;
            s.set_anchor(0, Vec3::new(rx, 1.0, 0.0));
            s.step(1.0 / 60.0);
            max_lag = max_lag.max((s.x[11].x - rx).abs());
        }
        assert!(s.finite() && s.max_stretch() < 0.03, "stretch {}", s.max_stretch());
        assert!(max_lag > 0.02, "tip trails the root (secondary motion): {max_lag}");
    }

    #[test]
    fn capsule_and_plane_colliders_hold() {
        let mut s = Sim::new(vec![Vec3::new(0.0, 0.6, 0.0)], vec![0.01], Params::default());
        s.colliders.push(Collider::Capsule { a: Vec3::new(-0.5, 0.3, 0.0), b: Vec3::new(0.5, 0.3, 0.0), r: 0.1 });
        s.colliders.push(Collider::Plane { y: 0.0 });
        for _ in 0..120 { s.step(1.0 / 60.0) }
        assert!(s.x[0].y >= 0.4 - 1e-3 && s.penetration() < 1e-3, "rests on the capsule: {}", s.x[0].y);
    }
}
