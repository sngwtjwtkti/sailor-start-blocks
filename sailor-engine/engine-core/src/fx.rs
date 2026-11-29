//! Visual effects state: deterministic CPU particles, decal ring buffer, transient light pool with budget, post-process presets.
use glam::Vec3;

#[derive(Clone, Debug)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self { Self(seed | 1) }
    pub fn next(&mut self) -> f32 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; ((self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 40) as f32) / (1u64 << 24) as f32 }
    pub fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}

#[derive(Clone, Debug)]
pub struct EmitterDef {
    pub rate: f32, pub burst: u32, pub life: (f32, f32), pub speed: (f32, f32), pub cone_deg: f32, pub gravity: f32, pub drag: f32,
    pub size: (f32, f32), pub color0: [f32; 4], pub color1: [f32; 4], pub stretch: f32, pub max: usize, pub looping: bool,
}
impl EmitterDef {
    pub fn sparks() -> Self { Self { rate: 0.0, burst: 24, life: (0.2, 0.5), speed: (4.0, 9.0), cone_deg: 35.0, gravity: -9.8, drag: 0.5, size: (0.05, 0.01), color0: [1.0, 0.8, 0.3, 1.0], color1: [1.0, 0.2, 0.0, 0.0], stretch: 0.08, max: 128, looping: false } }
    pub fn dust() -> Self { Self { rate: 0.0, burst: 10, life: (0.5, 1.0), speed: (0.5, 1.5), cone_deg: 80.0, gravity: 0.3, drag: 2.0, size: (0.2, 0.6), color0: [0.7, 0.65, 0.55, 0.5], color1: [0.7, 0.65, 0.55, 0.0], stretch: 0.0, max: 64, looping: false } }
}
#[derive(Clone, Copy, Debug)]
pub struct Particle { pub pos: Vec3, pub vel: Vec3, pub age: f32, pub life: f32 }

#[derive(Clone, Debug)]
pub struct Emitter { pub def: EmitterDef, pub pos: Vec3, pub dir: Vec3, rng: Rng, acc: f32, pending: u32, pub particles: Vec<Particle> }
impl Emitter {
    pub fn new(def: EmitterDef, pos: Vec3, dir: Vec3, seed: u64) -> Self { Self { def, pos, dir: dir.normalize_or_zero(), rng: Rng::new(seed), acc: 0.0, pending: 0, particles: vec![] } }
    pub fn burst(&mut self) { self.pending += self.def.burst; }
    fn spawn(&mut self) {
        if self.particles.len() >= self.def.max { return; }
        let p1 = self.dir.any_orthonormal_vector(); let p2 = self.dir.cross(p1);
        let (a, r) = (self.rng.next() * std::f32::consts::TAU, self.rng.next().sqrt() * self.def.cone_deg.to_radians().tan());
        let d = (self.dir + (p1 * a.cos() + p2 * a.sin()) * r).normalize();
        let sp = self.rng.range(self.def.speed.0, self.def.speed.1);
        let life = self.rng.range(self.def.life.0, self.def.life.1);
        self.particles.push(Particle { pos: self.pos, vel: d * sp, age: 0.0, life });
    }
    pub fn update(&mut self, dt: f32) {
        for _ in 0..std::mem::take(&mut self.pending) { self.spawn(); }
        if self.def.looping { self.acc += self.def.rate * dt; while self.acc >= 1.0 { self.acc -= 1.0; self.spawn(); } }
        let (g, drag) = (self.def.gravity, self.def.drag);
        for p in &mut self.particles { p.vel.y += g * dt; p.vel *= (1.0 - drag * dt).max(0.0); p.pos += p.vel * dt; p.age += dt; }
        self.particles.retain(|p| p.age < p.life);
    }
    pub fn done(&self) -> bool { !self.def.looping && self.pending == 0 && self.particles.is_empty() }
    /// (size, rgba, length scale along velocity) for drawing a particle.
    pub fn look(&self, p: &Particle) -> (f32, [f32; 4], f32) {
        let t = (p.age / p.life).clamp(0.0, 1.0); let (a, b) = (self.def.color0, self.def.color1);
        (self.def.size.0 + (self.def.size.1 - self.def.size.0) * t, std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t), 1.0 + self.def.stretch * p.vel.length())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Decal { pub pos: Vec3, pub normal: Vec3, pub size: f32, pub age: f32, pub life: f32, pub kind: u8 }
/// Fixed-size pool: when full, the oldest decal is replaced. Fades out over the last quarter of its life.
#[derive(Clone, Debug)]
pub struct DecalPool { pub decals: Vec<Decal>, cap: usize }
impl DecalPool {
    pub fn new(cap: usize) -> Self { Self { decals: vec![], cap } }
    pub fn add(&mut self, d: Decal) { if self.decals.len() >= self.cap { self.decals.remove(0); } self.decals.push(d); }
    pub fn update(&mut self, dt: f32) { for d in &mut self.decals { d.age += dt; } self.decals.retain(|d| d.age < d.life); }
    pub fn alpha(d: &Decal) -> f32 { let f = d.age / d.life; if f < 0.75 { 1.0 } else { ((1.0 - f) / 0.25).clamp(0.0, 1.0) } }
}

#[derive(Clone, Copy, Debug)]
pub struct FxLight { pub pos: Vec3, pub color: [f32; 3], pub peak: f32, pub life: f32, pub age: f32, pub flicker: bool }
impl FxLight {
    pub fn intensity(&self) -> f32 {
        let k = (1.0 - self.age / self.life).clamp(0.0, 1.0); self.peak * k * k * if self.flicker { 0.85 + 0.15 * (self.age * 90.0).sin() } else { 1.0 }
    }
}
/// Pick the lights worth shading with this frame: strongest after distance falloff, stable on ties.
pub fn select_lights(lights: &[FxLight], cam: Vec3, max: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..lights.len()).filter(|&i| lights[i].age < lights[i].life).collect();
    let score = |i: usize| lights[i].intensity() / (1.0 + lights[i].pos.distance_squared(cam));
    idx.sort_by(|&a, &b| score(b).total_cmp(&score(a)).then(a.cmp(&b))); idx.truncate(max); idx
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostSettings { pub bloom: f32, pub exposure: f32, pub saturation: f32, pub vignette: f32, pub motion_blur: f32, pub dof_focus: f32 }
impl PostSettings {
    pub fn cinematic() -> Self { Self { bloom: 0.6, exposure: 1.0, saturation: 1.1, vignette: 0.35, motion_blur: 0.4, dof_focus: 8.0 } }
    pub fn mobile_lite() -> Self { Self { bloom: 0.25, exposure: 1.0, saturation: 1.05, vignette: 0.15, motion_blur: 0.0, dof_focus: 0.0 } }
    pub fn validated(self) -> Self {
        let f = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        Self { bloom: f(self.bloom, 0.0, 2.0), exposure: f(self.exposure, 0.1, 4.0), saturation: f(self.saturation, 0.0, 2.0), vignette: f(self.vignette, 0.0, 1.0), motion_blur: f(self.motion_blur, 0.0, 1.0), dof_focus: f(self.dof_focus, 0.0, 500.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(seed: u64) -> Vec<Vec3> { let mut e = Emitter::new(EmitterDef::sparks(), Vec3::ZERO, Vec3::Y, seed); e.burst(); for _ in 0..10 { e.update(1.0 / 60.0); } e.particles.iter().map(|p| p.pos).collect() }
    #[test]
    fn burst_spawns_exactly_its_count_and_all_die() {
        let mut e = Emitter::new(EmitterDef::sparks(), Vec3::ZERO, Vec3::Y, 1); e.burst(); e.update(0.001);
        assert_eq!(e.particles.len(), 24); for _ in 0..120 { e.update(1.0 / 60.0); } assert!(e.particles.is_empty() && e.done());
    }
    #[test]
    fn particles_are_deterministic_per_seed_and_stay_in_the_cone() {
        assert_eq!(run(5), run(5)); assert_ne!(run(5), run(6));
        let mut e = Emitter::new(EmitterDef::sparks(), Vec3::ZERO, Vec3::Y, 9); e.burst(); e.update(0.0);
        for p in &e.particles { assert!(p.vel.normalize().dot(Vec3::Y) >= 35f32.to_radians().cos() - 1e-4); }
    }
    #[test]
    fn looping_emitter_respects_rate_and_pool_cap() {
        let mut d = EmitterDef::dust(); d.looping = true; d.rate = 60.0; d.life = (10.0, 10.0); d.max = 30;
        let mut e = Emitter::new(d, Vec3::ZERO, Vec3::Y, 2); for _ in 0..30 { e.update(1.0 / 60.0); } assert_eq!(e.particles.len(), 30);
        for _ in 0..120 { e.update(1.0 / 60.0); } assert_eq!(e.particles.len(), 30, "capped");
    }
    #[test]
    fn particle_look_fades_and_stretches_with_speed() {
        let e = Emitter::new(EmitterDef::sparks(), Vec3::ZERO, Vec3::Y, 1);
        let fast = Particle { pos: Vec3::ZERO, vel: Vec3::Y * 10.0, age: 0.0, life: 1.0 }; let old = Particle { age: 0.99, ..fast };
        assert!(e.look(&fast).2 > 1.5 && e.look(&fast).1[3] > 0.99 && e.look(&old).1[3] < 0.05 && e.look(&old).0 < e.look(&fast).0);
    }
    #[test]
    fn decal_pool_evicts_oldest_and_fades() {
        let mut p = DecalPool::new(3); for i in 0..5 { p.add(Decal { pos: Vec3::splat(i as f32), normal: Vec3::Y, size: 1.0, age: 0.0, life: 4.0, kind: 0 }); }
        assert_eq!(p.decals.len(), 3); assert_eq!(p.decals[0].pos.x, 2.0);
        p.update(3.5); assert!(DecalPool::alpha(&p.decals[0]) < 0.6 && DecalPool::alpha(&p.decals[0]) > 0.4); p.update(1.0); assert!(p.decals.is_empty());
    }
    #[test]
    fn light_budget_picks_strongest_nearby_and_skips_dead() {
        let mk = |x: f32, peak: f32, age: f32| FxLight { pos: Vec3::new(x, 0.0, 0.0), color: [1.0; 3], peak, life: 1.0, age, flicker: false };
        let ls = [mk(50.0, 10.0, 0.0), mk(1.0, 5.0, 0.0), mk(2.0, 5.0, 2.0), mk(3.0, 8.0, 0.0)];
        assert_eq!(select_lights(&ls, Vec3::ZERO, 2), [1, 3]); assert!(ls[1].intensity() > ls[1].peak * 0.99 && (FxLight { age: 0.5, ..ls[1] }.intensity() - 1.25).abs() < 1e-4);
    }
    #[test]
    fn post_settings_clamp_bad_values() {
        let p = PostSettings { bloom: 99.0, exposure: f32::NAN, saturation: -1.0, vignette: 0.5, motion_blur: 2.0, dof_focus: 1.0 }.validated();
        assert_eq!((p.bloom, p.saturation, p.motion_blur), (2.0, 0.0, 1.0)); assert!(p.exposure.is_finite());
        assert_eq!(PostSettings::mobile_lite().motion_blur, 0.0); assert_eq!(PostSettings::cinematic(), PostSettings::cinematic().validated());
    }
}
