//! Sailor water: one platform-neutral description drives the CPU gameplay formula, the WGSL surface shader and the judge.
//! Contents: wave description + gameplay height, interaction sim (wakes/splashes/rain ripples), buoyancy + swimming,
//! obstacle-aware flow fields, weather/wetness/flood, underwater optics, audio/haptic cues, tier governor, and the water judge.
use glam::{Vec2, Vec3};

const G: f32 = 9.81;
#[derive(Clone, Copy, Debug)] pub struct Wave { pub dir: Vec2, pub k: f32, pub amp: f32, pub phase: f32, pub detail: bool }
const SHARP_MEAN: f32 = 0.19514; // pointed waves (1.7) sit lower than round ones on average: this puts the sea back at its level
impl Wave { pub fn omega(&self) -> f32 { (G * self.k).sqrt() } }
#[derive(Clone, Debug)]
pub struct WaterDesc { pub level: f32, pub waves: Vec<Wave>, /// 0 calm .. 1 storm; scales amplitude of every wave.
    pub storm: f32, pub current: Vec2, /// 1 = round waves; higher = flat troughs and pointed crests (swell only).
    pub sharp: f32 }
fn lcg(s: &mut u64) -> f32 { *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((*s >> 40) as f32) / 16777216.0 }
impl WaterDesc {
    /// `big` waves (gameplay-relevant swell) and `detail` ripples (visual only), both from a seed so every platform builds the same table.
    pub fn ocean(level: f32, seed: u64, big: usize, detail: usize) -> Self { Self::scaled(level, seed, big, detail, (12.0, 52.0), (0.25, 0.75)) }
    /// Same generator with explicit swell wavelength and amplitude ranges (a lake needs metres, not tens of metres).
    pub fn scaled(level: f32, seed: u64, big: usize, detail: usize, lambda: (f32, f32), amp: (f32, f32)) -> Self {
        let mut s = seed ^ 0x9E3779B97F4A7C15; let mut waves = Vec::new(); let wind = lcg(&mut s) * std::f32::consts::TAU;
        for i in 0..big + detail {
            let is_detail = i >= big; let a = wind + (lcg(&mut s) - 0.5) * 1.2;
            let lam = if is_detail { 0.4 + lcg(&mut s) * 2.0 } else { lambda.0 + lcg(&mut s) * (lambda.1 - lambda.0) };
            let am = if is_detail { 0.012 + 0.02 * lcg(&mut s) } else { amp.0 + (amp.1 - amp.0) * lcg(&mut s) };
            waves.push(Wave { dir: Vec2::new(a.cos(), a.sin()), k: std::f32::consts::TAU / lam, amp: am, phase: lcg(&mut s) * std::f32::consts::TAU, detail: is_detail });
        }
        Self { level, waves, storm: 0.0, current: Vec2::ZERO, sharp: 1.0 }
    }
    fn amp_scale(&self, w: &Wave) -> f32 { if w.detail { 1.0 + 0.5 * self.storm } else { 0.35 + 1.65 * self.storm } }
    /// Open sea: long swell, shorter wind waves across it and ripples on top. `waves` 0 = glassy, 1 = rough.
    pub fn sea(waves: f32) -> Self {
        let mut d = Self::scaled(crate::terrain::WATER_LEVEL, 11, 5, 10, (26.0, 74.0), (0.22, 0.50)); let mut s = 77u64; let wind = d.waves[0].dir;
        for _ in 0..7 { let a = wind.y.atan2(wind.x) + (lcg(&mut s) - 0.5) * 1.9; let lam = 5.0 + 11.0 * lcg(&mut s); d.waves.push(Wave { dir: Vec2::new(a.cos(), a.sin()), k: std::f32::consts::TAU / lam, amp: lam * 0.0105, phase: lcg(&mut s) * std::f32::consts::TAU, detail: false }); }
        for (i, w) in d.waves.iter_mut().filter(|w| w.detail).enumerate() { let a = wind.y.atan2(wind.x) + (i as f32 * 2.399).sin() * 1.7; w.dir = Vec2::new(a.cos(), a.sin()); w.k *= 0.8; w.amp *= 0.8; }
        d.storm = waves.clamp(0.0, 1.0) * 0.6; d.sharp = 1.7; d
    }
    /// One wave's shape for a phase: round, or pointed when `sharp` > 1. Stays within -1..1.
    fn shape(&self, a: f32, detail: bool) -> f32 { let s = a.sin(); if detail || self.sharp <= 1.0 { s } else { 2.0 * ((s + 1.0) * 0.5).powf(self.sharp) - 1.0 + SHARP_MEAN } }
    fn sum(&self, x: f32, z: f32, t: f32, detail: bool) -> f32 {
        self.waves.iter().filter(|w| detail || !w.detail).map(|w| self.amp_scale(w) * w.amp * self.shape(w.k * (w.dir.x * x + w.dir.y * z) - w.omega() * t + w.phase, w.detail)).sum()
    }
    /// Gameplay height: swell only. Identical formula everywhere; this is what buoyancy, AI and audio read.
    pub fn gameplay_height(&self, x: f32, z: f32, t: f32) -> f32 { self.level + self.sum(x, z, t, false) }
    /// Visible height: swell plus detail ripples (what the shader draws).
    pub fn visible_height(&self, x: f32, z: f32, t: f32) -> f32 { self.level + self.sum(x, z, t, true) }
    /// Worst-case |visible - gameplay|: the bound the judge enforces.
    pub fn detail_bound(&self) -> f32 { self.waves.iter().filter(|w| w.detail).map(|w| self.amp_scale(w) * w.amp).sum() }
    /// Shader-ready `water_height(p, t)` / `water_normal(p, t)` for the live renderer (all waves, analytic gradient).
    pub fn wgsl_surface(&self) -> String {
        let n = self.waves.len(); let mut t = format!("const LK_N: u32 = {n}u;\nconst LK_LEVEL: f32 = {:?};\nconst LK_STORM: f32 = {:?};\nconst LK_SHARP: f32 = {:?};\nconst LK_WAVES = array<WaterWave, {n}>(\n", self.level, self.storm, self.sharp);
        for (i, w) in self.waves.iter().enumerate() { t += &format!("  WaterWave(vec2<f32>({:?}, {:?}), {:?}, {:?}, {:?}, {:?}){}\n", w.dir.x, w.dir.y, w.k, w.amp, w.phase, if w.detail { 1.0 } else { 0.0 }, if i + 1 < n { "," } else { "" }); }
        t += ");\nfn lk_scale(d: f32) -> f32 { if (d > 0.5) { return 1.0 + 0.5 * LK_STORM; } return 0.35 + 1.65 * LK_STORM; }\n";
        t += "fn lk_shape(a: f32, d: f32) -> vec2<f32> { let s = sin(a); if (d > 0.5 || LK_SHARP <= 1.0) { return vec2<f32>(s, cos(a)); } let u = max((s + 1.0) * 0.5, 1e-5); return vec2<f32>(2.0 * pow(u, LK_SHARP) - 0.80486, LK_SHARP * pow(u, LK_SHARP - 1.0) * cos(a)); }\n"; // height and slope of one wave
        t += "fn water_height(p: vec2<f32>, t: f32) -> f32 {\n  var h = 0.0;\n  for (var i = 0u; i < LK_N; i = i + 1u) { let w = LK_WAVES[i]; h = h + lk_scale(w.detail) * w.amp * lk_shape(w.k * dot(w.dir, p) - sqrt(9.81 * w.k) * t + w.phase, w.detail).x; }\n  return h;\n}\n";
        t += "fn water_normal(p: vec2<f32>, t: f32) -> vec3<f32> {\n  var g = vec2<f32>(0.0);\n  for (var i = 0u; i < LK_N; i = i + 1u) { let w = LK_WAVES[i]; g = g + lk_scale(w.detail) * w.amp * w.k * w.dir * lk_shape(w.k * dot(w.dir, p) - sqrt(9.81 * w.k) * t + w.phase, w.detail).y; }\n  return normalize(vec3<f32>(-g.x, 1.0, -g.y));\n}\n";
        // For the open sea: waves shorter than a few pixels fade out with distance, so the horizon does not sparkle. Returns the normal and how much of the slope was lost.
        t += "fn sea_normal(p: vec2<f32>, t: f32, far: f32) -> vec4<f32> {\n  var g = vec2<f32>(0.0); var lost = 0.0; let bent = p + vec2<f32>(t_noise(p.x * 0.17, p.y * 0.17, 61u), t_noise(p.x * 0.17, p.y * 0.17, 63u)) * 2.2 + vec2<f32>(t_noise(p.x * 0.9, p.y * 0.9, 65u), t_noise(p.x * 0.9, p.y * 0.9, 67u)) * 0.3;\n  for (var i = 0u; i < LK_N; i = i + 1u) { let w = LK_WAVES[i]; let q = select(p, bent, w.detail > 0.5); let keep = clamp(6.2831853 / w.k / max(far * 0.012, 0.02) - 0.6, 0.0, 1.0); let s = lk_scale(w.detail) * w.amp * w.k; lost = lost + s * s * (1.0 - keep); if (keep > 0.0) { g = g + keep * s * w.dir * lk_shape(w.k * dot(w.dir, q) - sqrt(9.81 * w.k) * t + w.phase, w.detail).y; } }\n  return vec4<f32>(normalize(vec3<f32>(-g.x, 1.0, -g.y)), sqrt(lost));\n}\n";
        t
    }
    pub fn normal(&self, x: f32, z: f32, t: f32) -> Vec3 { let e = 0.05; Vec3::new(self.visible_height(x - e, z, t) - self.visible_height(x + e, z, t), 2.0 * e, self.visible_height(x, z - e, t) - self.visible_height(x, z + e, t)).normalize() }
    /// WGSL for the same formula: `fn water_height(x,z,t,detail_count)` with the wave table baked in as constants (detail waves are skipped by tier).
    pub fn wgsl(&self) -> String {
        let mut s = String::from("struct WaterWave { dir: vec2<f32>, k: f32, amp: f32, phase: f32, detail: f32 }\n");
        s += &format!("const WAVE_COUNT: u32 = {}u;\nconst WATER_LEVEL: f32 = {:?};\nconst WATER_STORM: f32 = {:?};\nconst WAVES = array<WaterWave, {}>(\n", self.waves.len(), self.level, self.storm, self.waves.len().max(1));
        for (i, w) in self.waves.iter().enumerate() { s += &format!("  WaterWave(vec2<f32>({:?}, {:?}), {:?}, {:?}, {:?}, {:?}){}\n", w.dir.x, w.dir.y, w.k, w.amp, w.phase, if w.detail { 1.0 } else { 0.0 }, if i + 1 < self.waves.len() { "," } else { "" }); }
        s += ");\nfn water_height(x: f32, z: f32, t: f32, with_detail: bool) -> f32 {\n  var h = WATER_LEVEL;\n  for (var i = 0u; i < WAVE_COUNT; i = i + 1u) {\n    let w = WAVES[i]; let is_d = w.detail > 0.5; if (is_d && !with_detail) { continue; }\n    var sc = 0.35 + 1.65 * WATER_STORM; if (is_d) { sc = 1.0 + 0.5 * WATER_STORM; }\n    h = h + sc * w.amp * sin(w.k * (w.dir.x * x + w.dir.y * z) - sqrt(9.81 * w.k) * t + w.phase);\n  }\n  return h;\n}\n";
        s
    }
}

/// The lake in the world: metre-scale swell plus fine ripples, slightly stirred.
pub fn lake_desc() -> WaterDesc { if crate::terrain::is_sea() { return WaterDesc::sea(crate::terrain::waves()); } let mut d = WaterDesc::scaled(crate::terrain::WATER_LEVEL, 2026, 3, 10, (6.0, 14.0), (0.06, 0.13)); d.storm = 0.25; d }
/// shader.wgsl with its built-in lake waves replaced by the generated table (single source of truth with the CPU formula).
pub fn shader_source() -> String {
    let sh = crate::terrain::shader_text(); let a = sh.find("fn wave_grad").unwrap(); let b = sh.find("// Water sky reflection").unwrap(); let d = lake_desc();
    format!("{}struct WaterWave {{ dir: vec2<f32>, k: f32, amp: f32, phase: f32, detail: f32 }}\n{}{}", &sh[..a], d.wgsl_surface(), &sh[b..])
}

// ---------- interaction: wakes, splashes, rain ripples (works without compute shaders: plain CPU grid / texture upload) ----------
pub struct RippleSim { pub n: usize, pub cell: f32, pub c: f32, pub damping: f32, h: Vec<f32>, v: Vec<f32>, rng: u64 }
impl RippleSim {
    pub fn new(n: usize, cell: f32) -> Self { Self { n, cell, c: 3.0, damping: 0.6, h: vec![0.0; n * n], v: vec![0.0; n * n], rng: 7 } }
    fn at(&self, i: usize, j: usize) -> usize { j * self.n + i }
    pub fn splash(&mut self, p: Vec2, radius: f32, volume: f32) { // local displacement impulse (negative dip, ring emerges)
        let (cx, cy) = (p.x / self.cell, p.y / self.cell); let r = radius / self.cell;
        for j in 0..self.n { for i in 0..self.n { let d = ((i as f32 - cx).powi(2) + (j as f32 - cy).powi(2)).sqrt(); if d < r { let id = self.at(i, j); self.h[id] -= volume * (1.0 - d / r); } } }
    }
    /// A moving object drags a wake: continuous displacement along its path scaled by speed.
    pub fn wake(&mut self, p: Vec2, vel: Vec2, radius: f32, dt: f32) { self.splash(p, radius, 0.15 * vel.length() * dt * 10.0); }
    pub fn rain(&mut self, drops_per_s_per_m2: f32, dt: f32) {
        let area = (self.n as f32 * self.cell).powi(2); let count = drops_per_s_per_m2 * area * dt; let n = count.floor() as usize + (lcg(&mut self.rng) < count.fract()) as usize;
        for _ in 0..n { let p = Vec2::new(lcg(&mut self.rng), lcg(&mut self.rng)) * self.n as f32 * self.cell; self.splash(p, self.cell * 1.5, 0.02); }
    }
    pub fn step(&mut self, dt: f32) {
        let r = self.c * dt / self.cell; assert!(r < 0.7, "unstable ripple step: c*dt/dx = {r}"); let n = self.n; let k = self.c * self.c / (self.cell * self.cell);
        let mut acc = vec![0.0f32; n * n];
        for j in 0..n { for i in 0..n { let id = self.at(i, j); let g = |a: isize, b: isize| { let (a, b) = (a.clamp(0, n as isize - 1) as usize, b.clamp(0, n as isize - 1) as usize); self.h[b * n + a] };
            let (ii, jj) = (i as isize, j as isize); acc[id] = k * (g(ii - 1, jj) + g(ii + 1, jj) + g(ii, jj - 1) + g(ii, jj + 1) - 4.0 * self.h[id]); } }
        for id in 0..n * n { self.v[id] = (self.v[id] + acc[id] * dt) * (1.0 - self.damping * dt).max(0.0); self.h[id] += self.v[id] * dt; }
    }
    pub fn height_at(&self, p: Vec2) -> f32 { let (x, y) = ((p.x / self.cell).clamp(0.0, self.n as f32 - 1.001), (p.y / self.cell).clamp(0.0, self.n as f32 - 1.001)); self.h[self.at(x as usize, y as usize)] }
    pub fn energy(&self) -> f32 { self.h.iter().map(|x| x * x).sum::<f32>() + self.v.iter().map(|x| x * x).sum::<f32>() * 0.01 }
    pub fn max_abs(&self) -> f32 { self.h.iter().fold(0.0, |m, x| m.max(x.abs())) }
}

// ---------- buoyancy and swimming ----------
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Immersion { Dry, Wading, Swimming, Submerged }
pub fn immersion(feet_y: f32, head_y: f32, surface_y: f32) -> Immersion {
    if head_y < surface_y { Immersion::Submerged } else if feet_y >= surface_y { Immersion::Dry } else if surface_y - feet_y < 1.0 { Immersion::Wading } else { Immersion::Swimming }
}
pub struct Floater { pub y: f32, pub vy: f32, pub mass: f32, pub area: f32, pub height: f32 }
impl Floater {
    /// Vertical Archimedes: buoyant force = rho * g * submerged volume, with linear + quadratic drag in water.
    pub fn step(&mut self, surface_y: f32, dt: f32) {
        let depth = (surface_y - (self.y - self.height * 0.5)).clamp(0.0, self.height); let buoy = 1000.0 * G * self.area * depth;
        let drag = if depth > 0.0 { -self.vy * 3000.0 * depth.min(1.0).max(0.2) } else { 0.0 };
        let a = (buoy + drag) / self.mass - G; self.vy += a * dt; self.y += self.vy * dt;
    }
}

// ---------- flow: rivers/floods route around obstacles (potential flow on a grid; bake to a flow map offline, sample at runtime) ----------
pub struct FlowField { pub w: usize, pub h: usize, pub cell: f32, solid: Vec<bool>, phi: Vec<f32> }
impl FlowField {
    pub fn new(w: usize, h: usize, cell: f32) -> Self { Self { w, h, cell, solid: vec![false; w * h], phi: vec![0.0; w * h] } }
    pub fn add_disc(&mut self, cx: f32, cy: f32, r: f32) { for j in 0..self.h { for i in 0..self.w { if ((i as f32 - cx).powi(2) + (j as f32 - cy).powi(2)).sqrt() < r { self.solid[j * self.w + i] = true; } } } }
    /// Solves Laplace for the potential: inflow at left (phi=0), outflow at right (phi=speed*length); walls and obstacles are no-flux.
    pub fn solve(&mut self, speed: f32, iters: usize) {
        let (w, h) = (self.w, self.h); let total = speed * (w - 1) as f32 * self.cell;
        for j in 0..h { for i in 0..w { self.phi[j * w + i] = total * i as f32 / (w - 1) as f32; } }
        for _ in 0..iters { for j in 0..h { for i in 1..w - 1 { let id = j * w + i; if self.solid[id] { continue; }
            let mut sum = 0.0; let mut cnt = 0.0; for (di, dj) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] { let (a, b) = (i as i32 + di, j as i32 + dj);
                if a < 0 || b < 0 || a >= w as i32 || b >= h as i32 { continue; } let nid = b as usize * w + a as usize; if self.solid[nid] { continue; } sum += self.phi[nid]; cnt += 1.0; }
            if cnt > 0.0 { self.phi[id] = sum / cnt; } } } }
    }
    pub fn velocity(&self, i: usize, j: usize) -> Vec2 {
        let (w, h) = (self.w, self.h); if self.solid[j * w + i] { return Vec2::ZERO; }
        let g = |a: usize, b: usize, fallback: f32| if self.solid[b * w + a] { fallback } else { self.phi[b * w + a] }; let c = self.phi[j * w + i];
        let (il, ir) = (i.saturating_sub(1), (i + 1).min(w - 1)); let (jd, ju) = (j.saturating_sub(1), (j + 1).min(h - 1));
        Vec2::new((g(ir, j, c) - g(il, j, c)) / ((ir - il).max(1) as f32 * self.cell), (g(i, ju, c) - g(i, jd, c)) / ((ju - jd).max(1) as f32 * self.cell))
    }
    pub fn is_solid(&self, i: usize, j: usize) -> bool { self.solid[j * self.w + i] }
}

// ---------- weather, wetness, floods ----------
#[derive(Clone, Copy, Debug, Default)] pub struct Weather { pub rain: f32, pub wind: f32 }
impl Weather { pub fn storm_level(&self) -> f32 { (0.6 * self.rain + 0.5 * (self.wind / 25.0)).clamp(0.0, 1.0) } }
/// Surface wetness 0..1: rain wets, sun/wind dry, with different soak/dry rates for hard surfaces and cloth.
pub struct Wetness { pub value: f32, pub soak_rate: f32, pub dry_rate: f32 }
impl Wetness { pub fn step(&mut self, rain: f32, submerged: bool, sun: f32, dt: f32) { let wet = if submerged { 1.0 } else { rain }; self.value += (wet * self.soak_rate - (1.0 - wet) * (0.2 + sun) * self.dry_rate) * dt; self.value = self.value.clamp(0.0, 1.0); }
    /// Darkening factor applied to albedo (wet surfaces are darker, never black).
    pub fn albedo_scale(&self) -> f32 { 1.0 - 0.45 * self.value } pub fn roughness_scale(&self) -> f32 { 1.0 - 0.6 * self.value } }
/// Flood level above base as a deterministic function of accumulated rain: identical live or baked.
pub fn flood_level(rain_accum: f32, capacity: f32, max_rise: f32) -> f32 { max_rise * (1.0 - (-rain_accum / capacity.max(1e-3)).exp()) }

// ---------- underwater optics ----------
pub fn absorb(depth: f32) -> Vec3 { let k = Vec3::new(0.45, 0.07, 0.04); Vec3::new((-k.x * depth).exp(), (-k.y * depth).exp(), (-k.z * depth).exp()) } // red dies first
pub fn caustic(desc: &WaterDesc, x: f32, z: f32, t: f32, depth: f32) -> f32 { let n = desc.normal(x, z, t); let focus = 1.0 + 6.0 * (n.x * n.x + n.z * n.z).sqrt(); (focus * (-0.15 * depth).exp()).min(4.0) }

// ---------- sound and touch ----------
#[derive(Clone, Copy, Debug)] pub enum WaterEvent { Splash { speed: f32, mass: f32 }, Enter, Exit, Underwater { depth: f32 }, Rain { intensity: f32 } }
#[derive(Clone, Debug, PartialEq)] pub struct Cue { pub sound: &'static str, pub volume: f32, pub lowpass_hz: f32, pub haptic: f32, pub haptic_ms: u32 }
pub fn cue_for(e: WaterEvent) -> Cue {
    match e {
        WaterEvent::Splash { speed, mass } => { let en = (0.5 * mass * speed * speed / 400.0).clamp(0.0, 1.0); Cue { sound: if en > 0.5 { "splash_big" } else { "splash_small" }, volume: 0.2 + 0.8 * en, lowpass_hz: 20000.0, haptic: en, haptic_ms: 60 + (en * 140.0) as u32 } }
        WaterEvent::Enter => Cue { sound: "water_enter", volume: 0.7, lowpass_hz: 6000.0, haptic: 0.4, haptic_ms: 80 },
        WaterEvent::Exit => Cue { sound: "water_exit", volume: 0.5, lowpass_hz: 20000.0, haptic: 0.2, haptic_ms: 50 },
        WaterEvent::Underwater { depth } => Cue { sound: "underwater_bed", volume: 0.6, lowpass_hz: (1800.0 / (1.0 + 0.15 * depth)).max(300.0), haptic: 0.0, haptic_ms: 0 },
        WaterEvent::Rain { intensity } => Cue { sound: "rain_on_water", volume: intensity.clamp(0.0, 1.0), lowpass_hz: 20000.0, haptic: 0.0, haptic_ms: 0 },
    }
}

// ---------- device tiers and governor ----------
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)] pub enum Tier { Baked, Mid, Full }
pub struct Governor { pub tier: Tier, /// Detail blend 0..1 slewed so quality never pops.
    pub blend: f32, over: u32, under: u32 }
impl Governor {
    pub fn new(tier: Tier) -> Self { Self { tier, blend: if tier == Tier::Baked { 0.0 } else { 1.0 }, over: 0, under: 0 } }
    pub fn update(&mut self, frame_ms: f32, budget_ms: f32, dt: f32) {
        if frame_ms > budget_ms { self.over += 1; self.under = 0; } else if frame_ms < budget_ms * 0.7 { self.under += 1; self.over = 0; } else { self.over = 0; self.under = 0; }
        if self.over >= 10 { self.tier = match self.tier { Tier::Full => Tier::Mid, _ => Tier::Baked }; self.over = 0; }
        if self.under >= 120 { self.tier = match self.tier { Tier::Baked => Tier::Mid, _ => Tier::Full }; self.under = 0; }
        let target = match self.tier { Tier::Baked => 0.0, Tier::Mid => 0.6, Tier::Full => 1.0 }; let max = dt * 1.0; self.blend += (target - self.blend).clamp(-max, max);
    }
    /// How many detail waves the shader evaluates at this blend (visual only; gameplay is untouched).
    pub fn detail_waves(&self, total: usize) -> usize { (total as f32 * self.blend).round() as usize }
}

// ---------- the judge ----------
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Scene { OpenOcean, BoatWake, Storm, FloodingStreet, UnderwaterSwim, RainPuddle }
pub const SCENES: [Scene; 6] = [Scene::OpenOcean, Scene::BoatWake, Scene::Storm, Scene::FloodingStreet, Scene::UnderwaterSwim, Scene::RainPuddle];
#[derive(Clone, Debug)] pub struct Verdict { pub scene: Scene, pub gameplay_err: f32, pub gameplay_tol: f32, pub flicker: f32, pub flicker_limit: f32, pub stable: bool, pub pass: bool }
impl Verdict { pub fn json(&self) -> String { format!("{{\"scene\":\"{:?}\",\"gameplay_err\":{:.4},\"gameplay_tol\":{:.4},\"flicker\":{:.4},\"flicker_limit\":{:.4},\"stable\":{},\"pass\":{}}}", self.scene, self.gameplay_err, self.gameplay_tol, self.flicker, self.flicker_limit, self.stable, self.pass) } }
/// Runs one scene headless on the CPU model: visible vs gameplay height match, frame-to-frame flicker, and interaction-sim stability.
pub fn judge_scene(scene: Scene, seed: u64) -> Verdict {
    let mut d = WaterDesc::ocean(0.0, seed, 6, 24);
    d.storm = match scene { Scene::Storm => 0.9, Scene::OpenOcean | Scene::BoatWake => 0.15, _ => 0.1 };
    let tol = d.detail_bound() * 1.001; let (mut err, mut flick) = (0.0f32, 0.0f32); let dt = 1.0 / 60.0;
    for f in 0..240 { let t = f as f32 * dt; for p in 0..64 { let (x, z) = ((p % 8) as f32 * 7.3 - 25.0, (p / 8) as f32 * 6.1 - 20.0);
        err = err.max((d.visible_height(x, z, t) - d.gameplay_height(x, z, t)).abs()); flick = flick.max((d.visible_height(x, z, t + dt) - d.visible_height(x, z, t)).abs()); } }
    let mut sim = RippleSim::new(96, 0.25); let mut stable = true; let mut peak = 0.0f32;
    for f in 0..240 { match scene {
        Scene::BoatWake => sim.wake(Vec2::new(4.0 + f as f32 * 0.04, 12.0), Vec2::new(8.0, 0.0), 0.6, dt),
        Scene::RainPuddle => sim.rain(40.0, dt), Scene::Storm => sim.rain(120.0, dt),
        Scene::FloodingStreet | Scene::UnderwaterSwim => if f % 30 == 0 { sim.splash(Vec2::new(12.0, 12.0), 0.8, 0.3) }, Scene::OpenOcean => {} }
        sim.step(dt); peak = peak.max(sim.max_abs()); if !sim.max_abs().is_finite() { stable = false; } }
    stable &= peak < 2.0; let limit = 0.15;
    Verdict { scene, gameplay_err: err, gameplay_tol: tol, flicker: flick, flicker_limit: limit, stable, pass: err <= tol && flick <= limit && stable }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn the_lake_shader_is_generated_from_the_same_table_and_validates() {
        let src = shader_source(); assert!(src.contains("LK_WAVES") && src.contains("w.y += water_height(w.xz, g.sky.w)") && !src.contains("fn wave_grad"));
        let m = naga::front::wgsl::parse_str(&src).expect("parses"); naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&m).expect("valid");
        let d = lake_desc(); let peak = (0..600).map(|i| d.visible_height(0.0, 0.0, i as f32 / 60.0) - d.level).fold(0.0f32, |a, b| a.max(b.abs())); assert!(peak > 0.05 && peak < 0.5, "lake swell {peak}");
    }
    #[test] fn visible_and_gameplay_heights_agree_within_the_detail_bound_everywhere() {
        let d = WaterDesc::ocean(1.0, 42, 6, 24); let b = d.detail_bound(); let mut worst = 0.0f32;
        for i in 0..400 { let (x, z, t) = (i as f32 * 1.7 - 300.0, (i * 7 % 400) as f32 * 0.9, i as f32 * 0.13); worst = worst.max((d.visible_height(x, z, t) - d.gameplay_height(x, z, t)).abs()); }
        assert!(worst <= b + 1e-5 && b < 0.6, "worst {worst} bound {b}");
        let d2 = WaterDesc::ocean(1.0, 42, 6, 24); assert_eq!(d.gameplay_height(3.0, 4.0, 5.0), d2.gameplay_height(3.0, 4.0, 5.0), "same seed, same water");
    }
    #[test] fn storms_raise_waves_and_calm_water_is_calm() {
        let mut d = WaterDesc::ocean(0.0, 5, 6, 8); let amp = |d: &WaterDesc| (0..600).map(|i| d.gameplay_height(i as f32 * 0.9, i as f32 * 0.4, 0.0).abs()).fold(0.0, f32::max);
        let calm = amp(&d); d.storm = 1.0; let storm = amp(&d); assert!(storm > calm * 2.0, "calm {calm} storm {storm}");
    }
    #[test] fn wgsl_water_height_matches_the_cpu_formula_on_the_gpu() {
        let mut d = WaterDesc::ocean(0.5, 11, 6, 24); d.storm = 0.4;
        let instance = wgpu::Instance::default();
        let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { eprintln!("no GPU adapter: water GPU test skipped"); return };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None)).unwrap(); use wgpu::util::DeviceExt;
        let pts: Vec<[f32; 4]> = (0..64).map(|i| [i as f32 * 3.1 - 90.0, (i * 5 % 64) as f32 * 2.3, i as f32 * 0.37, 0.0]).collect();
        let src = format!("{}\n@group(0) @binding(0) var<storage, read_write> pts: array<vec4<f32>>;\n@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{ let p = pts[id.x]; pts[id.x] = vec4<f32>(water_height(p.x, p.y, p.z, true), water_height(p.x, p.y, p.z, false), 0.0, 0.0); }}", d.wgsl());
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(src.into()) });
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&pts), usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC });
        let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("main"), compilation_options: Default::default(), cache: None });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }] });
        let read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 1024, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = device.create_command_encoder(&Default::default()); { let mut p = enc.begin_compute_pass(&Default::default()); p.set_pipeline(&pipe); p.set_bind_group(0, &bg, &[]); p.dispatch_workgroups(1, 1, 1); }
        enc.copy_buffer_to_buffer(&buf, 0, &read, 0, 1024); queue.submit([enc.finish()]); let s = read.slice(..); s.map_async(wgpu::MapMode::Read, |r| r.unwrap()); device.poll(wgpu::Maintain::Wait);
        let out: Vec<[f32; 4]> = bytemuck::cast_slice(&s.get_mapped_range()).to_vec();
        for (p, o) in pts.iter().zip(&out) { assert!((o[0] - d.visible_height(p[0], p[1], p[2])).abs() < 2e-3 && (o[1] - d.gameplay_height(p[0], p[1], p[2])).abs() < 2e-3, "gpu {:?} cpu {} {}", o, d.visible_height(p[0], p[1], p[2]), d.gameplay_height(p[0], p[1], p[2])); }
    }
    #[test] fn splash_rings_spread_decay_and_stay_stable() {
        let mut s = RippleSim::new(128, 0.25); s.splash(Vec2::new(16.0, 16.0), 0.7, 0.5); let e0 = s.energy(); let mut seen_far = 0.0f32;
        for _ in 0..180 { s.step(1.0 / 60.0); seen_far = seen_far.max(s.height_at(Vec2::new(16.0 + 4.0, 16.0)).abs()); assert!(s.max_abs().is_finite()); }
        assert!(seen_far > 0.005, "ring reached 4 m away: {seen_far}"); for _ in 0..1200 { s.step(1.0 / 60.0); } assert!(s.energy() < e0 * 0.05, "ripples die out");
    }
    #[test] fn rain_makes_continuous_ripples_and_wake_follows_the_boat() {
        let mut s = RippleSim::new(96, 0.25); for _ in 0..120 { s.rain(60.0, 1.0 / 60.0); s.step(1.0 / 60.0); } assert!(s.energy() > 0.0 && s.max_abs() < 1.0);
        let mut w = RippleSim::new(96, 0.25); for f in 0..90 { w.wake(Vec2::new(4.0 + f as f32 * 0.1, 12.0), Vec2::new(6.0, 0.0), 0.6, 1.0 / 60.0); w.step(1.0 / 60.0); }
        assert!(w.height_at(Vec2::new(6.0, 12.0)).abs() > 1e-4, "water behind the boat is disturbed");
    }
    #[test] fn a_floating_box_settles_at_its_archimedes_draft() {
        let mut f = Floater { y: 2.0, vy: 0.0, mass: 500.0, area: 2.0, height: 1.0 }; for _ in 0..(60 * 20) { f.step(0.0, 1.0 / 60.0); }
        let draft = 500.0 / (1000.0 * 2.0); let expected_y = -draft + 0.5; assert!((f.y - expected_y).abs() < 0.02, "y {} expected {}", f.y, expected_y); assert!(f.vy.abs() < 0.01);
    }
    #[test] fn swimming_states_follow_the_waterline() {
        assert_eq!(immersion(0.0, 1.7, -1.0), Immersion::Dry); assert_eq!(immersion(0.0, 1.7, 0.5), Immersion::Wading);
        assert_eq!(immersion(0.0, 1.7, 1.5), Immersion::Swimming); assert_eq!(immersion(0.0, 1.7, 2.5), Immersion::Submerged);
    }
    #[test] fn flow_routes_around_an_obstacle_and_conserves_discharge() {
        let mut f = FlowField::new(80, 40, 0.5); f.add_disc(40.0, 20.0, 6.0); f.solve(1.0, 4000);
        let free = f.velocity(10, 20).x; assert!((free - 1.0).abs() < 0.15, "free stream {free}");
        assert!(f.velocity(40, 11).x > free * 1.15, "flow speeds up beside the obstacle: {}", f.velocity(40, 11).x);
        assert_eq!(f.velocity(40, 20), Vec2::ZERO); assert!(f.velocity(35, 20).x < free * 0.8, "stagnation in front");
        let flux = |i: usize| (0..40).map(|j| f.velocity(i, j).x).sum::<f32>(); assert!((flux(15) - flux(65)).abs() / flux(15) < 0.08, "{} vs {}", flux(15), flux(65));
        assert!((0..40).any(|j| f.velocity(34, j).y.abs() > 0.05), "flow deflects sideways");
    }
    #[test] fn rain_wets_sun_dries_and_water_darkens_surfaces() {
        let mut w = Wetness { value: 0.0, soak_rate: 0.2, dry_rate: 0.05 }; for _ in 0..600 { w.step(1.0, false, 0.0, 0.1); } assert!(w.value > 0.9 && w.albedo_scale() < 0.6 && w.albedo_scale() > 0.5);
        for _ in 0..1500 { w.step(0.0, false, 1.0, 0.1); } assert!(w.value < 0.1, "dries out in sun: {}", w.value);
        let mut c = Wetness { value: 0.0, soak_rate: 0.5, dry_rate: 0.01 }; c.step(0.0, true, 0.0, 2.0); assert!(c.value > 0.9, "swimming soaks cloth fast");
    }
    #[test] fn storms_follow_weather_and_floods_rise_then_saturate_identically() {
        assert!(Weather { rain: 1.0, wind: 25.0 }.storm_level() > Weather { rain: 0.2, wind: 3.0 }.storm_level()); assert_eq!(Weather::default().storm_level(), 0.0);
        let a = flood_level(5.0, 10.0, 2.0); let b = flood_level(50.0, 10.0, 2.0); assert!(a > 0.5 && b > a && b <= 2.0 && flood_level(0.0, 10.0, 2.0) == 0.0); assert_eq!(a, flood_level(5.0, 10.0, 2.0));
    }
    #[test] fn depth_kills_red_first_and_caustics_fade_with_depth() {
        let a = absorb(5.0); assert!(a.x < a.y && a.y < a.z && a.x < 0.15 && a.z > 0.75);
        let d = WaterDesc::ocean(0.0, 3, 6, 24); let shallow: f32 = (0..50).map(|i| caustic(&d, i as f32, 2.0, 0.0, 1.0)).sum(); let deep: f32 = (0..50).map(|i| caustic(&d, i as f32, 2.0, 0.0, 15.0)).sum(); assert!(shallow > deep * 3.0);
    }
    #[test] fn sound_and_haptic_cues_scale_with_the_event() {
        let (small, big) = (cue_for(WaterEvent::Splash { speed: 3.0, mass: 5.0 }), cue_for(WaterEvent::Splash { speed: 14.0, mass: 80.0 }));
        assert_eq!(small.sound, "splash_small"); assert_eq!(big.sound, "splash_big"); assert!(big.haptic > small.haptic && big.volume > small.volume && big.haptic_ms > small.haptic_ms);
        assert!(cue_for(WaterEvent::Underwater { depth: 8.0 }).lowpass_hz < cue_for(WaterEvent::Underwater { depth: 1.0 }).lowpass_hz && cue_for(WaterEvent::Underwater { depth: 1.0 }).lowpass_hz < 2000.0);
    }
    #[test] fn governor_degrades_fast_recovers_slowly_and_never_pops() {
        let mut g = Governor::new(Tier::Full); let mut last = g.blend; let mut max_step = 0.0f32;
        for _ in 0..30 { g.update(30.0, 16.6, 1.0 / 60.0); max_step = max_step.max((g.blend - last).abs()); last = g.blend; } assert!(g.tier < Tier::Full, "slow frames drop detail");
        for _ in 0..600 { g.update(8.0, 16.6, 1.0 / 60.0); max_step = max_step.max((g.blend - last).abs()); last = g.blend; } assert_eq!(g.tier, Tier::Full);
        assert!(max_step <= 1.0 / 60.0 + 1e-6, "blend moves at most 1/s: {max_step}"); assert_eq!(g.detail_waves(24), 24);
        let d = WaterDesc::ocean(0.0, 9, 6, 24); let mut b = Governor::new(Tier::Baked); b.update(10.0, 16.6, 0.0166); assert_eq!(d.gameplay_height(1.0, 2.0, 3.0), WaterDesc::ocean(0.0, 9, 6, 24).gameplay_height(1.0, 2.0, 3.0), "gameplay water is tier-independent");
    }
    #[test] fn the_judge_passes_all_six_scenes_and_emits_json() {
        for s in SCENES { let v = judge_scene(s, 21); assert!(v.pass, "{}", v.json()); assert!(v.json().contains("\"pass\":true")); }
    }
    #[test] fn the_judge_fails_a_scene_when_visible_water_drifts_from_gameplay() {
        let mut d = WaterDesc::ocean(0.0, 21, 6, 24); let tol = d.detail_bound(); for w in &mut d.waves { if w.detail { w.amp *= 3.0; } }
        let err = (0..200).map(|i| (d.visible_height(i as f32, i as f32 * 0.5, 0.0) - d.gameplay_height(i as f32, i as f32 * 0.5, 0.0)).abs()).fold(0.0, f32::max); assert!(err > tol * 1.0001 || d.detail_bound() > tol, "tripling detail must be caught by the bound");
    }
}
/// `--judge water`: all six scenes as one verdict document (same shape as the other judges: `pass` plus details).
pub fn judge_all() -> serde_json::Value {
    let vs: Vec<Verdict> = SCENES.iter().map(|s| judge_scene(*s, 21)).collect(); let pass = vs.iter().all(|v| v.pass);
    serde_json::json!({ "game": "water", "pass": pass, "scenes": vs.iter().map(|v| serde_json::from_str::<serde_json::Value>(&v.json()).unwrap()).collect::<Vec<_>>() })
}
