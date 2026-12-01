//! 3D smoke/fire fluid simulation (Stam's stable fluids with buoyancy and vorticity confinement) on a regular grid.
//! Semi-Lagrangian advection with MacCormack correction, Gauss-Seidel pressure projection, free-slip walls.
//! CPU reference solver: use it to drive gameplay-affecting smoke volumes, or to steer particles through `velocity_at`.
use glam::Vec3;

pub struct FluidGrid {
    pub n: usize, pub cell: f32, pub origin: Vec3,
    u: Vec<f32>, v: Vec<f32>, w: Vec<f32>, density: Vec<f32>, temp: Vec<f32>,
    u0: Vec<f32>, v0: Vec<f32>, w0: Vec<f32>, s0: Vec<f32>, s1: Vec<f32>, p: Vec<f32>, div: Vec<f32>,
    pub buoyancy: f32, pub density_weight: f32, pub vorticity: f32, pub dissipation: f32, pub cooling: f32, pub ambient: f32,
}
impl FluidGrid {
    pub fn new(n: usize, cell: f32, origin: Vec3) -> Self {
        let m = (n + 2).pow(3); let z = || vec![0.0f32; m];
        Self { n, cell, origin, u: z(), v: z(), w: z(), density: z(), temp: z(), u0: z(), v0: z(), w0: z(), s0: z(), s1: z(), p: z(), div: z(),
            buoyancy: 2.4, density_weight: 0.35, vorticity: 3.0, dissipation: 0.15, cooling: 0.9, ambient: 0.0 }
    }
    #[inline] fn ix(&self, i: usize, j: usize, k: usize) -> usize { let s = self.n + 2; (k * s + j) * s + i }
    fn cell_of(&self, p: Vec3) -> (f32, f32, f32) { let q = (p - self.origin) / self.cell; (q.x + 0.5, q.y + 0.5, q.z + 0.5) }
    /// Adds smoke density, heat and an impulse inside a sphere (world space).
    pub fn add_source(&mut self, centre: Vec3, radius: f32, density: f32, temp: f32, vel: Vec3) {
        let n = self.n;
        for k in 1..=n { for j in 1..=n { for i in 1..=n {
            let c = self.origin + Vec3::new(i as f32 - 0.5, j as f32 - 0.5, k as f32 - 0.5) * self.cell; let d = c.distance(centre);
            if d < radius { let f = 1.0 - d / radius; let id = self.ix(i, j, k); self.density[id] += density * f; self.temp[id] += temp * f; self.u[id] += vel.x * f; self.v[id] += vel.y * f; self.w[id] += vel.z * f; }
        } } }
    }
    fn sample(&self, f: &[f32], x: f32, y: f32, z: f32) -> f32 {
        let n = self.n as f32; let (x, y, z) = (x.clamp(0.5, n + 0.5), y.clamp(0.5, n + 0.5), z.clamp(0.5, n + 0.5));
        let (i0, j0, k0) = (x.floor() as usize, y.floor() as usize, z.floor() as usize); let (i1, j1, k1) = (i0 + 1, j0 + 1, k0 + 1);
        let (sx, sy, sz) = (x - i0 as f32, y - j0 as f32, z - k0 as f32);
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let g = |i, j, k| f[self.ix(i, j, k)];
        l(l(l(g(i0, j0, k0), g(i1, j0, k0), sx), l(g(i0, j1, k0), g(i1, j1, k0), sx), sy), l(l(g(i0, j0, k1), g(i1, j0, k1), sx), l(g(i0, j1, k1), g(i1, j1, k1), sx), sy), sz)
    }
    fn set_bnd(&self, f: &mut [f32], kind: u8) { // kind 1,2,3 = normal velocity component (zero at walls), 0 = scalar (copy)
        let n = self.n; let s = n + 2; let at = |i: usize, j: usize, k: usize| (k * s + j) * s + i;
        for a in 1..=n { for b in 1..=n {
            f[at(0, a, b)] = if kind == 1 { 0.0 } else { f[at(1, a, b)] }; f[at(n + 1, a, b)] = if kind == 1 { 0.0 } else { f[at(n, a, b)] };
            f[at(a, 0, b)] = if kind == 2 { 0.0 } else { f[at(a, 1, b)] }; f[at(a, n + 1, b)] = if kind == 2 { 0.0 } else { f[at(a, n, b)] };
            f[at(a, b, 0)] = if kind == 3 { 0.0 } else { f[at(a, b, 1)] }; f[at(a, b, n + 1)] = if kind == 3 { 0.0 } else { f[at(a, b, n)] };
        } }
    }
    fn advect_field(&self, out: &mut [f32], src: &[f32], dt: f32, kind: u8) {
        let n = self.n; let s = dt / self.cell;
        let back = |this: &Self, f: &[f32], i: usize, j: usize, k: usize, sign: f32| this.sample(f, i as f32 - sign * s * this.vel_at_cell(i, j, k).0, j as f32 - sign * s * this.vel_at_cell(i, j, k).1, k as f32 - sign * s * this.vel_at_cell(i, j, k).2);
        let mut fwd = vec![0.0f32; src.len()];
        for k in 1..=n { for j in 1..=n { for i in 1..=n { fwd[self.ix(i, j, k)] = back(self, src, i, j, k, 1.0); } } }
        // MacCormack: advect forward again to estimate the error, clamp to the local min/max to stay monotone.
        for k in 1..=n { for j in 1..=n { for i in 1..=n {
            let id = self.ix(i, j, k); let back_est = back(self, &fwd, i, j, k, -1.0); let mut r = fwd[id] + 0.5 * (src[id] - back_est);
            let (x, y, z) = (i as f32 - s * self.vel_at_cell(i, j, k).0, j as f32 - s * self.vel_at_cell(i, j, k).1, k as f32 - s * self.vel_at_cell(i, j, k).2);
            let (x0, y0, z0) = (x.floor().clamp(0.0, n as f32) as usize, y.floor().clamp(0.0, n as f32) as usize, z.floor().clamp(0.0, n as f32) as usize);
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for dk in 0..2 { for dj in 0..2 { for di in 0..2 { let q = src[self.ix((x0 + di).min(n + 1), (y0 + dj).min(n + 1), (z0 + dk).min(n + 1))]; lo = lo.min(q); hi = hi.max(q); } } }
            r = r.clamp(lo, hi); out[id] = r;
        } } }
        self.set_bnd(out, kind);
    }
    #[inline] fn vel_at_cell(&self, i: usize, j: usize, k: usize) -> (f32, f32, f32) { let id = self.ix(i, j, k); (self.u[id], self.v[id], self.w[id]) }
    fn project(&mut self) {
        let n = self.n; let h = self.cell;
        for k in 1..=n { for j in 1..=n { for i in 1..=n {
            let id = self.ix(i, j, k);
            self.div[id] = -0.5 * h * ((self.u[self.ix(i + 1, j, k)] - self.u[self.ix(i - 1, j, k)]) + (self.v[self.ix(i, j + 1, k)] - self.v[self.ix(i, j - 1, k)]) + (self.w[self.ix(i, j, k + 1)] - self.w[self.ix(i, j, k - 1)]));
            self.p[id] = 0.0;
        } } }
        let mut div = std::mem::take(&mut self.div); self.set_bnd(&mut div, 0); self.div = div;
        for _ in 0..40 {
            for k in 1..=n { for j in 1..=n { for i in 1..=n {
                let id = self.ix(i, j, k);
                self.p[id] = (self.div[id] + self.p[self.ix(i - 1, j, k)] + self.p[self.ix(i + 1, j, k)] + self.p[self.ix(i, j - 1, k)] + self.p[self.ix(i, j + 1, k)] + self.p[self.ix(i, j, k - 1)] + self.p[self.ix(i, j, k + 1)]) / 6.0;
            } } }
            let mut p = std::mem::take(&mut self.p); self.set_bnd(&mut p, 0); self.p = p;
        }
        for k in 1..=n { for j in 1..=n { for i in 1..=n {
            let id = self.ix(i, j, k);
            self.u[id] -= 0.5 * (self.p[self.ix(i + 1, j, k)] - self.p[self.ix(i - 1, j, k)]) / h; self.v[id] -= 0.5 * (self.p[self.ix(i, j + 1, k)] - self.p[self.ix(i, j - 1, k)]) / h; self.w[id] -= 0.5 * (self.p[self.ix(i, j, k + 1)] - self.p[self.ix(i, j, k - 1)]) / h;
        } } }
        for (f, kind) in [(0usize, 1u8), (1, 2), (2, 3)] { let mut a = std::mem::take(match f { 0 => &mut self.u, 1 => &mut self.v, _ => &mut self.w }); self.set_bnd(&mut a, kind); *match f { 0 => &mut self.u, 1 => &mut self.v, _ => &mut self.w } = a; }
    }
    /// Max |divergence| of the velocity field (central differences, interior), in 1/s.
    pub fn max_divergence(&self) -> f32 {
        let n = self.n; let h = self.cell; let mut m = 0.0f32;
        for k in 2..n { for j in 2..n { for i in 2..n {
            let d = ((self.u[self.ix(i + 1, j, k)] - self.u[self.ix(i - 1, j, k)]) + (self.v[self.ix(i, j + 1, k)] - self.v[self.ix(i, j - 1, k)]) + (self.w[self.ix(i, j, k + 1)] - self.w[self.ix(i, j, k - 1)])) / (2.0 * h);
            m = m.max(d.abs());
        } } } m
    }
    pub fn step(&mut self, dt: f32) {
        let n = self.n; let h = self.cell;
        // Forces: buoyancy (heat lifts, smoke density sinks) and vorticity confinement to keep swirls alive.
        for k in 1..=n { for j in 1..=n { for i in 1..=n { let id = self.ix(i, j, k); self.v[id] += dt * (self.buoyancy * (self.temp[id] - self.ambient) - self.density_weight * self.density[id]); } } }
        if self.vorticity > 0.0 {
            let mut curl = vec![Vec3::ZERO; self.u.len()]; let mut mag = vec![0.0f32; self.u.len()];
            for k in 1..=n { for j in 1..=n { for i in 1..=n {
                let id = self.ix(i, j, k);
                let c = Vec3::new(self.w[self.ix(i, j + 1, k)] - self.w[self.ix(i, j - 1, k)] - (self.v[self.ix(i, j, k + 1)] - self.v[self.ix(i, j, k - 1)]),
                    self.u[self.ix(i, j, k + 1)] - self.u[self.ix(i, j, k - 1)] - (self.w[self.ix(i + 1, j, k)] - self.w[self.ix(i - 1, j, k)]),
                    self.v[self.ix(i + 1, j, k)] - self.v[self.ix(i - 1, j, k)] - (self.u[self.ix(i, j + 1, k)] - self.u[self.ix(i, j - 1, k)])) / (2.0 * h);
                curl[id] = c; mag[id] = c.length();
            } } }
            for k in 2..n { for j in 2..n { for i in 2..n {
                let id = self.ix(i, j, k);
                let g = Vec3::new(mag[self.ix(i + 1, j, k)] - mag[self.ix(i - 1, j, k)], mag[self.ix(i, j + 1, k)] - mag[self.ix(i, j - 1, k)], mag[self.ix(i, j, k + 1)] - mag[self.ix(i, j, k - 1)]) / (2.0 * h);
                if g.length() > 1e-5 { let f = g.normalize().cross(curl[id]) * self.vorticity * h; self.u[id] += dt * f.x; self.v[id] += dt * f.y; self.w[id] += dt * f.z; }
            } } }
        }
        self.project();
        let (u, v, w) = (self.u.clone(), self.v.clone(), self.w.clone());
        let mut out = vec![0.0f32; u.len()];
        self.advect_field(&mut out, &u, dt, 1); self.u0 = out.clone();
        self.advect_field(&mut out, &v, dt, 2); self.v0 = out.clone();
        self.advect_field(&mut out, &w, dt, 3); self.w0 = out.clone();
        self.u = std::mem::take(&mut self.u0); self.v = std::mem::take(&mut self.v0); self.w = std::mem::take(&mut self.w0);
        self.project();
        let (d, t) = (self.density.clone(), self.temp.clone());
        self.advect_field(&mut out, &d, dt, 0); self.density = out.clone();
        self.advect_field(&mut out, &t, dt, 0); self.temp = out.clone();
        let (dis, cool) = ((1.0 - self.dissipation * dt).max(0.0), (1.0 - self.cooling * dt).max(0.0));
        for x in &mut self.density { *x *= dis; } for x in &mut self.temp { *x *= cool; }
    }
    pub fn velocity_at(&self, p: Vec3) -> Vec3 { let (x, y, z) = self.cell_of(p); Vec3::new(self.sample(&self.u, x, y, z), self.sample(&self.v, x, y, z), self.sample(&self.w, x, y, z)) }
    pub fn density_at(&self, p: Vec3) -> f32 { let (x, y, z) = self.cell_of(p); self.sample(&self.density, x, y, z) }
    pub fn temperature_at(&self, p: Vec3) -> f32 { let (x, y, z) = self.cell_of(p); self.sample(&self.temp, x, y, z) }
    pub fn total_density(&self) -> f32 { let n = self.n; let mut s = 0.0; for k in 1..=n { for j in 1..=n { for i in 1..=n { s += self.density[self.ix(i, j, k)]; } } } s }
    /// Density-weighted centre of mass in world space.
    pub fn centre_of_density(&self) -> Vec3 {
        let n = self.n; let (mut c, mut m) = (Vec3::ZERO, 0.0f32);
        for k in 1..=n { for j in 1..=n { for i in 1..=n { let d = self.density[self.ix(i, j, k)]; if d > 0.0 { c += self.origin + Vec3::new(i as f32 - 0.5, j as f32 - 0.5, k as f32 - 0.5) * self.cell * d; m += d; } } } }
        if m > 0.0 { c / m } else { Vec3::ZERO }
    }
    pub fn finite(&self) -> bool { self.u.iter().chain(&self.v).chain(&self.w).chain(&self.density).chain(&self.temp).all(|x| x.is_finite()) }
}

#[cfg(test)] mod tests {
    use super::*;
    fn plume() -> FluidGrid { let mut f = FluidGrid::new(24, 0.25, Vec3::ZERO); f.add_source(Vec3::new(3.0, 0.8, 3.0), 0.7, 3.0, 4.0, Vec3::ZERO); f }
    #[test] fn projection_removes_divergence() {
        let mut f = FluidGrid::new(20, 0.3, Vec3::ZERO); f.add_source(Vec3::new(3.0, 3.0, 3.0), 1.2, 0.0, 0.0, Vec3::new(2.0, 4.0, -1.0));
        let before = f.max_divergence(); f.project(); let after = f.max_divergence();
        assert!(before > 1.0 && after < before * 0.2, "divergence {before} -> {after}");
    }
    #[test] fn hot_smoke_rises_and_stays_finite() {
        let mut f = plume(); let y0 = f.centre_of_density().y;
        for _ in 0..90 { f.step(1.0 / 30.0); } assert!(f.finite());
        let y1 = f.centre_of_density().y; assert!(y1 > y0 + 0.6, "centre rose {y0} -> {y1}");
        assert!(f.velocity_at(Vec3::new(3.0, 1.8, 3.0)).y > 0.05, "updraft above the source");
    }
    #[test] fn smoke_mass_is_conserved_until_it_dissipates() {
        let mut f = plume(); f.dissipation = 0.0; f.cooling = 0.0; let m0 = f.total_density();
        for _ in 0..40 { f.step(1.0 / 30.0); } let m1 = f.total_density();
        assert!((m1 - m0).abs() / m0 < 0.12, "mass {m0} -> {m1}");
        let mut g = plume(); g.dissipation = 1.5; for _ in 0..60 { g.step(1.0 / 30.0); } assert!(g.total_density() < m0 * 0.3, "dissipation must fade the smoke");
    }
    #[test] fn smoke_does_not_cross_solid_walls_and_is_symmetric_without_forcing() {
        let mut f = FluidGrid::new(16, 0.3, Vec3::ZERO); f.buoyancy = 0.0; f.density_weight = 0.0; f.vorticity = 0.0;
        f.add_source(Vec3::new(2.4, 2.4, 2.4), 0.8, 2.0, 0.0, Vec3::ZERO); for _ in 0..30 { f.step(1.0 / 30.0); }
        let c = f.centre_of_density(); assert!((c - Vec3::splat(2.4)).length() < 0.15, "centre drifted to {c}");
    }
    #[test] fn wind_impulse_carries_the_smoke_downstream() {
        let mut f = plume(); f.add_source(Vec3::new(3.0, 3.0, 3.0), 3.0, 0.0, 0.0, Vec3::new(1.5, 0.0, 0.0)); let x0 = f.centre_of_density().x;
        for _ in 0..40 { f.step(1.0 / 30.0); } assert!(f.centre_of_density().x > x0 + 0.1);
    }
}
