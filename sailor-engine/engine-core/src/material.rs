//! Deterministic in-memory PBR textures: no downloads or working-directory dependencies.
/// Map resolution. Patterns are authored on a 256-texel lattice (`BASE`) and sampled at SIZE, so raising SIZE adds
/// detail without changing the look; micro detail (pores, fibres) is added at full resolution on top.
pub const SIZE: u32 = 1024; pub const BASE: u32 = 512; pub const SCALE: u32 = SIZE / BASE;
/// Mip levels down to 4×4.
pub const MIPS: u32 = SIZE.trailing_zeros() - 1;
/// 0 floor, 1 crate, 2 gold, 3 grid, 4 skin, 5 woven fabric, 6 weathered metal, 7 rock/bark grain, 8 leaf.
pub const LAYERS: u32 = 13;
/// 9 concrete/stucco, 10 painted wood planks, 11 rubber, 12 chipped paint over bare metal.
pub const CONCRETE_LAYER: u32 = 9; pub const WOOD_LAYER: u32 = 10; pub const RUBBER_LAYER: u32 = 11; pub const PAINT_LAYER: u32 = 12;
pub const SKIN_LAYER: u32 = 4; pub const FABRIC_LAYER: u32 = 5; pub const METAL_LAYER: u32 = 6; pub const ROCK_LAYER: u32 = 7; pub const LEAF_LAYER: u32 = 8;
/// Layers 4.. hold the imported .glb asset's per-material maps (or neutral fallbacks), one per slot.
pub const IMPORTED_LAYER: u32 = LAYERS;
pub const IMPORTED_SLOTS: u32 = 4;
pub const SKIN_LUT_LAYER: u32 = LAYERS + IMPORTED_SLOTS;
/// Photographic scan layers (see scans.rs) follow the skin lookup so existing layer ids never move.
pub const SCAN_LAYER: u32 = SKIN_LUT_LAYER + 1; pub const SCAN_COUNT: u32 = 16;
pub const TOTAL_LAYERS: u32 = SCAN_LAYER + SCAN_COUNT;

#[derive(Copy, Clone)]
pub struct Material { pub roughness: f32, pub metallic: f32, pub tiling: f32, pub layer: u32 }
/// Layers at or above this are surface modes the shader shades procedurally (terrain splat, water), not texture layers.
pub const SURFACE_MODE: u32 = 100;
pub const MATERIALS: [Material; 34] = [
    Material { roughness: 0.95, metallic: 0.0, tiling: 40.0, layer: 0 },
    Material { roughness: 0.78, metallic: 0.0, tiling: 3.0, layer: 1 },
    Material { roughness: 0.27, metallic: 0.95, tiling: 2.0, layer: 2 },
    Material { roughness: 0.9, metallic: 0.0, tiling: 3.0, layer: 3 },
    // Imported asset: factors are baked into its ORM layer, so params stay neutral.
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: IMPORTED_LAYER },
    // Terrain splat (grass/dirt/rock/snow by height, slope, moisture) and the lake surface.
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.0, layer: SURFACE_MODE },
    Material { roughness: 0.05, metallic: 0.0, tiling: 1.0, layer: SURFACE_MODE + 1 },
    // 7..10: synthesized surfaces. Roughness/metallic multiply the ORM maps; layers >= METAL_LAYER project triplanar in world space.
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.0, layer: SKIN_LAYER },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 7 },
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.6, layer: ROCK_LAYER },
    Material { roughness: 1.0, metallic: 0.0, tiling: 2.5, layer: LEAF_LAYER },
    // 11: grass blades (shader mode 102: wind sway, root-to-tip colour, no texture).
    Material { roughness: 0.6, metallic: 0.0, tiling: 1.0, layer: SURFACE_MODE + 2 },
    // 12: glossy lacquer/ice/wet stone (smooth, plain base). 13: emissive (shader mode 103: colour is light, not paint).
    Material { roughness: 0.1, metallic: 0.0, tiling: 3.0, layer: 1 },
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.0, layer: SURFACE_MODE + 3 },
    // 14..17: concrete, wood, rubber, chipped paint (roughness/metal multiply their maps; triplanar in world space).
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.0, layer: SCAN_LAYER + 3 },
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.0, layer: SCAN_LAYER + 5 },
    Material { roughness: 1.0, metallic: 0.0, tiling: 2.5, layer: RUBBER_LAYER },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 8 },
    // 18..33: the scan layers in scans.rs order, 2 m per tile at tiling 1.0.
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 0 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 1 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 2 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 3 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 4 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 5 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 6 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 7 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 8 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 9 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 10 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 11 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 12 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 13 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 14 },
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: SCAN_LAYER + 15 },
];
pub const SCAN_MATERIAL: u32 = 18;
pub const CONCRETE_MATERIAL: u32 = 14; pub const WOOD_MATERIAL: u32 = 15; pub const RUBBER_MATERIAL: u32 = 16; pub const PAINT_MATERIAL: u32 = 17;
pub const GLOSSY_MATERIAL: u32 = 12; pub const GLOW_MATERIAL: u32 = 13;
pub const GRASS_MATERIAL: u32 = 11;
pub const METAL_MATERIAL: u32 = 8; pub const BARK_MATERIAL: u32 = 9; pub const LEAF_MATERIAL: u32 = 10;
impl Material {
    pub fn params(self) -> [f32; 4] { [self.roughness, self.metallic, self.tiling, self.layer as f32] }
}
pub struct Textures { pub albedo: Vec<u8>, pub normal: Vec<u8>, pub orm: Vec<u8> }
fn noise(x: u32, y: u32, layer: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ layer.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h & 65535) as f32 / 65535.0
}
fn height(x: u32, y: u32, layer: u32) -> f32 {
    let x = x % BASE; let y = y % BASE;
    let n = noise(x, y, layer);
    match layer {
        0 => n * 0.18 + (x as f32 * 0.6).sin() * 0.05,
        1 => if x < 2 || y < 2 { 0.0 } else { 0.35 + n * 0.05 },
        2 => (y as f32 * 0.9).sin() * 0.012 + n * 0.01,
        _ => ((x % 4) as f32 + (y % 4) as f32) * 0.025,
    }
}

fn hash(x: u32, y: u32, seed: u32) -> f32 { noise(x, y, seed.wrapping_add(97)) }
/// Smooth value noise tiling every `period` texels (period divides SIZE), so mip chains stay grain-free.
fn vnoise(x: f32, y: f32, period: u32, seed: u32) -> f32 {
    let (xf, yf) = (x.floor(), y.floor()); let (fx, fy) = (x - xf, y - yf);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let w = |a: f32| (a as i64).rem_euclid(period as i64) as u32;
    let (x0, y0, x1, y1) = (w(xf), w(yf), w(xf + 1.0), w(yf + 1.0));
    let a = hash(x0, y0, seed) + (hash(x1, y0, seed) - hash(x0, y0, seed)) * u;
    let b = hash(x0, y1, seed) + (hash(x1, y1, seed) - hash(x0, y1, seed)) * u;
    a + (b - a) * v
}
/// Tileable fBm in [0,1] sampled at texel (x, y), base period `p` lattice cells across the texture.
pub fn fbm(x: f32, y: f32, p: u32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut per) = (0.0, 0.5, 0.0, p);
    for o in 0..octaves {
        let k = per as f32 / BASE as f32;
        sum += vnoise(x * k, y * k, per, seed + o * 31) * amp; norm += amp; amp *= 0.5; per *= 2;
    }
    sum / norm
}

fn ss(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Value noise with separate periods per axis (long grain along x, fine across y).
fn vn2(x: f32, y: f32, px: u32, py: u32, seed: u32) -> f32 {
    let (xf, yf) = (x.floor(), y.floor()); let (fx, fy) = (x - xf, y - yf);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (x0, y0, x1, y1) = ((xf as i64).rem_euclid(px as i64) as u32, (yf as i64).rem_euclid(py as i64) as u32, ((xf + 1.0) as i64).rem_euclid(px as i64) as u32, ((yf + 1.0) as i64).rem_euclid(py as i64) as u32);
    let a = hash(x0, y0, seed) + (hash(x1, y0, seed) - hash(x0, y0, seed)) * u; let b = hash(x0, y1, seed) + (hash(x1, y1, seed) - hash(x0, y1, seed)) * u; a + (b - a) * v
}
/// Anisotropic tileable fBm: `px` cells across the tile in x, `py` in y, octaves doubling both.
pub fn fbm2(x: f32, y: f32, px: u32, py: u32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut ax, mut ay) = (0.0, 0.5, 0.0, px, py);
    for o in 0..octaves { sum += vn2(x * ax as f32 / BASE as f32, y * ay as f32 / BASE as f32, ax, ay, seed + o * 37) * amp; norm += amp; amp *= 0.5; ax *= 2; ay *= 2; }
    sum / norm
}
/// Like `worley` plus the vector (in cell units) from the sample to its nearest feature point.
fn worley_v(x: f32, y: f32, cells: u32, seed: u32) -> (f32, f32, u32, f32, f32) {
    let k = cells as f32 / BASE as f32; let (u, v) = (x * k, y * k); let (iu, iv) = (u.floor() as i32, v.floor() as i32);
    let (mut f1, mut f2, mut id, mut vx, mut vy) = (9.0f32, 9.0f32, 0u32, 0.0f32, 0.0f32);
    for dj in -1..=1 { for di in -1..=1 {
        let (cx, cy) = ((iu + di).rem_euclid(cells as i32) as u32, (iv + dj).rem_euclid(cells as i32) as u32);
        let (px, py) = ((iu + di) as f32 + hash(cx, cy, seed), (iv + dj) as f32 + hash(cx, cy, seed + 7));
        let d = ((px - u).powi(2) + (py - v).powi(2)).sqrt();
        if d < f1 { f2 = f1; f1 = d; id = cx * 131 + cy; vx = u - px; vy = v - py; } else if d < f2 { f2 = d; }
    } }
    (f1, f2, id, vx, vy)
}
/// Tileable cellular noise: (nearest distance, second nearest, id of the nearest cell), distances in cell units.
fn worley(x: f32, y: f32, cells: u32, seed: u32) -> (f32, f32, u32) {
    let k = cells as f32 / BASE as f32; let (u, v) = (x * k, y * k); let (iu, iv) = (u.floor() as i32, v.floor() as i32);
    let (mut f1, mut f2, mut id) = (9.0f32, 9.0f32, 0u32);
    for dj in -1..=1 { for di in -1..=1 {
        let (cx, cy) = ((iu + di).rem_euclid(cells as i32) as u32, (iv + dj).rem_euclid(cells as i32) as u32);
        let (px, py) = ((iu + di) as f32 + hash(cx, cy, seed), (iv + dj) as f32 + hash(cx, cy, seed + 7));
        let d = ((px - u).powi(2) + (py - v).powi(2)).sqrt();
        if d < f1 { f2 = f1; f1 = d; id = cx * 131 + cy; } else if d < f2 { f2 = d; }
    } }
    (f1, f2, id)
}
/// A synthesized texel: linear albedo, height (for the normal map), roughness, metallic, cavity AO.
#[derive(Clone, Copy)]
pub struct Texel { pub albedo: [f32; 3], pub height: f32, pub rough: f32, pub metal: f32, pub ao: f32 }
/// Texel at full map resolution: the BASE-lattice pattern plus full-resolution micro detail.
pub fn synth(layer: u32, x: u32, y: u32) -> Texel {
    let (fx, fy) = (x as f32 / SCALE as f32, y as f32 / SCALE as f32);
    let mut t = synth_base(layer, x / SCALE, y / SCALE, fx, fy);
    let (gx, gy) = (x as f32, y as f32); let full = |p: u32, s: u32| { let k = p as f32 / SIZE as f32; vnoise(gx * k, gy * k, p, s) };
    match layer {
        SKIN_LAYER => {
            // Micro relief: fine pores and a cross-hatch of shallow skin lines (relief and gloss only, no albedo, so triplanar blends can't streak).
            let micro = (full(SIZE / 3, 61) - 0.55).max(0.0) * 2.2;
            let lines = { // Whole cycles per map so the lines tile.
            let w = std::f32::consts::TAU / SIZE as f32; let a = ((gx * 50.0 + gy * 29.0) * w + full(64, 67) * 9.0).sin(); let b = ((gx * -28.0 + gy * 47.0) * w + full(64, 71) * 9.0).sin(); (1.0 - a.abs()).powi(12) + (1.0 - b.abs()).powi(12) };
            t.height += -micro * 0.0025 - lines * 0.0006; t.ao *= 1.0 - micro * 0.03 - lines * 0.02;
            t.rough = (t.rough + micro * 0.06 + lines * 0.03).min(1.0);
        }
        FABRIC_LAYER => {
            // Individual fibres inside each thread: fine striations along the thread direction plus stray fuzz.
            let warp = (((x / SCALE) / 4) % 2) == (((y / SCALE) / 4) % 2);
            let along = if warp { gx } else { gy }; let fib = 0.5 + 0.5 * (along * 171.0 * std::f32::consts::TAU / SIZE as f32 + full(SIZE / 4, 79) * 6.0).sin();
            t.height += fib * 0.02; t.albedo = t.albedo.map(|c| c * (0.95 + 0.07 * fib)); t.rough = (t.rough + 0.04 * (1.0 - fib)).min(1.0);
        }
        _ => {}
    }
    t.albedo = t.albedo.map(|c| c.clamp(0.02, 0.95)); t.ao = t.ao.clamp(0.0, 1.0); t.rough = t.rough.clamp(0.04, 1.0);
    t
}
fn synth_base(layer: u32, x: u32, y: u32, fx: f32, fy: f32) -> Texel {
    match layer {
        SKIN_LAYER => { // warm undertone, low-frequency tone/flush variation, pores as tiny soft dimples
            let tone = fbm(fx, fy, 4, 3, 11); let flush = fbm(fx, fy, 8, 2, 13);
            let pore = (fbm(fx, fy, 32, 1, 17) - 0.5).max(0.0) * 2.0;
            let base = [0.62 + tone * 0.1 + flush * 0.05, 0.42 + tone * 0.07, 0.33 + tone * 0.05];
            Texel { albedo: base.map(|c| c * (1.0 - pore * 0.025)), height: -pore * 0.012 + tone * 0.003, rough: 0.42 + pore * 0.14 + flush * 0.05, metal: 0.0, ao: 1.0 - pore * 0.035 }
        }
        FABRIC_LAYER => { // plain weave: warp and weft threads alternate over/under every 4 texels
            let (cx, cy) = ((x / 4) % 2, (y / 4) % 2); let warp = cx == cy;
            let t = if warp { (fy * std::f32::consts::PI / 4.0).sin().abs() } else { (fx * std::f32::consts::PI / 4.0).sin().abs() };
            let fuzz = fbm(fx, fy, 16, 2, 19); let slub = fbm(fx, fy, 4, 2, 23);
            let v = 0.74 + t * 0.12 + fuzz * 0.06 - slub * 0.05 - if warp { 0.0 } else { 0.03 };
            Texel { albedo: [v; 3], height: t * 0.25 + fuzz * 0.05, rough: 0.82 + fuzz * 0.12, metal: 0.0, ao: 0.82 + t * 0.18 }
        }
        METAL_LAYER => { // brushed steel: long anisotropic grain, fine scratches, dents, patina and ragged rust patches
            let brush = fbm2(fx, fy, 2, 240, 3, 531); let fine = fbm2(fx, fy, 3, 420, 2, 533); let dent = fbm(fx, fy, 6, 3, 535);
            let ph = std::f32::consts::TAU * (fx * 5.0 + fy * 11.0) / BASE as f32 + fbm(fx, fy, 4, 3, 537) * 6.0; let scr = (1.0 - ph.sin().abs() * 40.0).clamp(0.0, 1.0) * ss(0.5, 0.8, fbm(fx, fy, 7, 2, 539));
            let patina = ss(0.55, 0.8, fbm(fx, fy, 5, 4, 541)); let (f1, _, cid) = worley(fx, fy, 9, 543); let rag = fbm(fx, fy, 48, 4, 545);
            let rust = ss(0.5, 0.62, 1.0 - f1 / 0.6 + (rag - 0.5) * 0.9) * (hash(cid, 3, 547) > 0.8) as u8 as f32;
            let steel = 0.62 + (brush - 0.5) * 0.14 + (fine - 0.5) * 0.06 + scr * 0.16 - patina * 0.1; let r = [0.36, 0.16, 0.07];
            let a = [0, 1, 2].map(|i| steel * (1.0 - rust) + r[i] * (0.7 + rag * 0.5) * rust);
            Texel { albedo: a, height: (dent - 0.5) * 0.1 + (brush - 0.5) * 0.03 - scr * 0.05 + rust * 0.12, rough: (0.3 + (brush - 0.5) * 0.14 + patina * 0.18 - scr * 0.12) * (1.0 - rust) + 0.92 * rust, metal: 1.0 - rust, ao: 1.0 - rust * 0.2 }
        }
        ROCK_LAYER => { // fractured rock: warped strata, fracture lines from cell borders, mineral grain and speckle
            let (wx, wy) = (fx + 30.0 * (fbm(fx, fy, 3, 3, 401) - 0.5), fy + 30.0 * (fbm(fx, fy, 3, 3, 403) - 0.5));
            let big = fbm(wx, wy, 4, 5, 405); let grain = fbm(fx, fy, 64, 4, 407); let strata = 0.5 + 0.5 * (std::f32::consts::TAU * (fy / BASE as f32 * 5.0 + (fbm(fx, fy, 3, 2, 409) - 0.5) * 0.8)).sin();
            let (f1, f2, id) = worley(wx, wy, 9, 411); let crack = 1.0 - ss(0.0, 0.07, f2 - f1); let plate = hash(id, 5, 413);
            let speck = (hash(x, y, 415) > 0.95) as u8 as f32;
            let v = 0.36 + (big - 0.5) * 0.34 + (grain - 0.5) * 0.24 + strata * 0.05 + (plate - 0.5) * 0.12 - crack * 0.20 + speck * 0.10;
            Texel { albedo: [v * 1.02, v * 0.97, v * 0.9], height: big * 0.35 + (grain - 0.5) * 0.14 + plate * 0.12 - crack * 0.5, rough: 0.8 + (grain - 0.5) * 0.2 - speck * 0.1, metal: 0.0, ao: 1.0 - crack * 0.6 }
        }
        CONCRETE_LAYER => { // poured concrete: broad tone, fine mottle, aggregate, air pits, formwork joints, hairline cracks, streaks
            let (wx, wy) = (fx + 36.0 * (fbm(fx, fy, 3, 2, 421) - 0.5), fy + 36.0 * (fbm(fx, fy, 3, 2, 423) - 0.5));
            let big = fbm(wx, wy, 3, 4, 425); let mid = fbm(fx, fy, 16, 4, 427); let fine = fbm(fx, fy, 96, 3, 429);
            let board = (fy / (BASE as f32 / 4.0)).fract(); let seam = (board < 0.010 || board > 0.990) as u8 as f32;
            let (p1, _, pid) = worley(fx, fy, 70, 431); let pore = (1.0 - p1 / 0.26).clamp(0.0, 1.0) * (hash(pid, 1, 433) > 0.6) as u8 as f32;
            let (g1, _, gid) = worley(fx, fy, 150, 435); let agg = (1.0 - g1 / 0.34).clamp(0.0, 1.0) * (0.4 + hash(gid, 2, 437) * 0.6); let aggtone = hash(gid, 3, 439) - 0.5;
            let cmask = ss(0.55, 0.72, fbm(fx, fy, 3, 2, 441)); let crack = (1.0 - (fbm(wx, wy, 10, 4, 443) - 0.5).abs() * 26.0).clamp(0.0, 1.0) * cmask;
            let stain = fbm2(fx, fy, 22, 3, 3, 445) * ss(0.4, 0.8, fbm(fx, fy, 4, 2, 447));
            let v = 0.50 + (big - 0.5) * 0.30 + (mid - 0.5) * 0.16 + (fine - 0.5) * 0.12 + aggtone * agg * 0.2 - pore * 0.28 - seam * 0.16 - crack * 0.36 - stain * 0.16;
            Texel { albedo: [v * 1.0, v * 0.985, v * 0.94], height: (mid - 0.5) * 0.10 + (fine - 0.5) * 0.06 + agg * 0.05 - pore * 0.5 - seam * 0.5 - crack * 0.6, rough: 0.84 + (fine - 0.5) * 0.12 + stain * 0.06 - agg * 0.08, metal: 0.0, ao: 1.0 - pore * 0.55 - seam * 0.5 - crack * 0.5 }
        }
        WOOD_LAYER => { // four boards across the tile: warped growth rings, long fibres, dash pores, per-board tone, seams and knots
            let pyf = fy / (BASE as f32 / 4.0); let pid = pyf.floor() as u32 % 4; let pf = pyf.fract(); let tone = hash(pid, 7, 451); let gx = fx + hash(pid, 9, 453) * BASE as f32;
            let warp = (fbm2(gx, fy, 3, 8, 3, 455) - 0.5) * 1.6; let ring = 0.5 + 0.5 * (std::f32::consts::TAU * (pf * (4.0 + tone * 3.0) + warp)).sin();
            let fiber = fbm2(gx, fy, 5, 200, 3, 457); let fine = fbm2(gx, fy, 20, 360, 2, 459); let pore = (fbm2(gx, fy, 40, 260, 2, 461) > 0.74) as u8 as f32;
            let seam = (pf < 0.014 || pf > 0.986) as u8 as f32; let kx = hash(pid, 11, 463) * BASE as f32; let dxk = (fx - kx).abs().min(BASE as f32 - (fx - kx).abs()); let dyk = (pf - 0.5) * (BASE as f32 / 4.0);
            let knot = (1.0 - ((dxk * dxk * 0.25 + dyk * dyk).sqrt() / 16.0)).clamp(0.0, 1.0) * (hash(pid, 12, 465) > 0.6) as u8 as f32;
            let v = 0.56 + tone * 0.14 + ring * 0.12 + (fiber - 0.5) * 0.24 + (fine - 0.5) * 0.08 - pore * 0.14 - seam * 0.3 - knot * 0.3;
            Texel { albedo: [v, v * 0.87, v * 0.7], height: ring * 0.05 + fiber * 0.06 + (fine - 0.5) * 0.03 - pore * 0.22 - seam * 0.6 - knot * 0.08, rough: 0.52 + fine * 0.22 + pore * 0.2 + seam * 0.3, metal: 0.0, ao: 1.0 - seam * 0.7 - pore * 0.25 - knot * 0.1 }
        }
        RUBBER_LAYER => { // moulded rubber: pebbled micro-texture, mottled tone, faint scuffs
            let (f1, _, id) = worley(fx, fy, 130, 471); let peb = (1.0 - f1 / 0.75).clamp(0.0, 1.0); let mot = fbm(fx, fy, 8, 3, 473); let grit = hash(x, y, 475);
            let scuff = (1.0 - ((std::f32::consts::TAU * (fx * 3.0 + fy * 8.0) / BASE as f32 + fbm(fx, fy, 6, 3, 477) * 7.0).sin()).abs() * 18.0).clamp(0.0, 1.0) * ss(0.5, 0.8, fbm(fx, fy, 5, 2, 479));
            let v = 0.6 + (mot - 0.5) * 0.14 + (hash(id, 1, 481) - 0.5) * 0.10 + scuff * 0.14;
            Texel { albedo: [v; 3], height: peb * 0.18 + (grit - 0.5) * 0.03 - scuff * 0.04, rough: 0.78 - peb * 0.12 + (grit - 0.5) * 0.12 - scuff * 0.2, metal: 0.0, ao: 0.78 + peb * 0.22 }
        }
        PAINT_LAYER => { // painted steel: orange peel, ragged chips down to bare metal with rust halos, scratches, vertical grime
            let peel = fbm(fx, fy, 160, 2, 491); let (f1, _, cid) = worley(fx, fy, 12, 493); let rag = fbm(fx, fy, 56, 4, 495);
            let m = 1.0 - f1 / 0.62 + (rag - 0.5) * 0.9; let live = (hash(cid, 3, 497) > 0.78) as u8 as f32; let chip = ss(0.42, 0.52, m) * live; let halo = (ss(0.22, 0.42, m) - ss(0.42, 0.52, m)).max(0.0) * live;
            let ph = std::f32::consts::TAU * (fx * 4.0 + fy * 9.0) / BASE as f32 + fbm(fx, fy, 4, 3, 499) * 5.0; let scr = (1.0 - ph.sin().abs() * 38.0).clamp(0.0, 1.0) * ss(0.55, 0.85, fbm(fx, fy, 6, 2, 501));
            let streak = fbm2(fx, fy, 30, 3, 3, 503);
            let coat = 0.84 - streak * 0.18 + (peel - 0.5) * 0.04; let bare = 0.5 + (fbm2(fx, fy, 4, 160, 2, 505) - 0.5) * 0.16; let rust = [0.38, 0.17, 0.07];
            let paint = coat * (1.0 - scr * 0.5); let a = [0, 1, 2].map(|i| (paint * (1.0 - chip) + bare * chip) * (1.0 - halo * 0.6) + rust[i] * halo * 0.9);
            Texel { albedo: a, height: chip * -0.2 + (peel - 0.5) * 0.03 - scr * 0.06 + halo * 0.03, rough: (0.42 + streak * 0.2 + (peel - 0.5) * 0.06) * (1.0 - chip) + 0.36 * chip + halo * 0.4, metal: chip * (1.0 - halo), ao: 1.0 - chip * 0.15 - scr * 0.1 }
        }
        _ => { // LEAF: overlapping leaves with midrib, side veins, per-leaf tone and dark overlaps
            let (f1, f2, id, vx, vy) = worley_v(fx, fy, 30, 511); let ang = hash(id, 2, 513) * std::f32::consts::TAU; let (c, sn) = (ang.cos(), ang.sin());
            let (a, b) = (vx * c + vy * sn, -vx * sn + vy * c); let inside = (1.0 - (a * a * 1.6 + b * b * 5.5).sqrt() / 0.9).clamp(0.0, 1.0);
            let rib = (1.0 - ss(0.0, 0.05, b.abs())) * (a.abs() < 0.8) as u8 as f32; let side = (1.0 - ((a * 26.0 + b.abs() * 22.0).sin()).abs() * 3.0).clamp(0.0, 1.0) * inside * 0.5;
            let tone = hash(id, 3, 515); let mot = fbm(fx, fy, 24, 4, 517); let overlap = 1.0 - ss(0.0, 0.09, f2 - f1);
            let v = 0.62 + (tone - 0.5) * 0.3 + (mot - 0.5) * 0.18 - overlap * 0.25 - rib * 0.1 - side * 0.05;
            Texel { albedo: [v * 0.92, v, v * 0.78], height: inside * 0.3 - rib * 0.15 - side * 0.08 - overlap * 0.3, rough: 0.52 + mot * 0.18 + rib * 0.1, metal: 0.0, ao: 1.0 - overlap * 0.5 - rib * 0.1 }
        }
    }
}
/// Builds every layer in parallel rows; one synthesis per texel, normals from the height grid (slopes per BASE texel).
pub fn generate() -> Textures {
    let mut t = Textures { albedo: vec![], normal: vec![], orm: vec![] };
    let q = |f: f32| (f.clamp(0.0, 1.0) * 255.0).round() as u8;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16) as u32;
    for layer in 0..LAYERS {
        let mut grid = vec![Texel { albedo: [0.0; 3], height: 0.0, rough: 0.0, metal: 0.0, ao: 0.0 }; (SIZE * SIZE) as usize];
        let rows = SIZE.div_ceil(threads);
        std::thread::scope(|s| for (k, chunk) in grid.chunks_mut((rows * SIZE) as usize).enumerate() { s.spawn(move || {
            for (i, texel) in chunk.iter_mut().enumerate() { let i = k as u32 * rows * SIZE + i as u32; let (x, y) = (i % SIZE, i / SIZE);
                *texel = if layer < SKIN_LAYER { legacy(layer, x, y) } else { synth(layer, x, y) }; } }); });
        let (hmin, hmax) = grid.iter().fold((f32::MAX, f32::MIN), |a, t| (a.0.min(t.height), a.1.max(t.height))); let hspan = (hmax - hmin).max(1e-4);
        let h = |x: i32, y: i32| grid[(y.rem_euclid(SIZE as i32) * SIZE as i32 + x.rem_euclid(SIZE as i32)) as usize].height;
        for y in 0..SIZE as i32 { for x in 0..SIZE as i32 {
            let s = &grid[(y * SIZE as i32 + x) as usize];
            if layer < SKIN_LAYER { t.albedo.extend(s.albedo.map(|f| (f * 255.0) as u8)); } else { t.albedo.extend(s.albedo.map(|c| q(c.max(0.0).powf(1.0 / 2.2)))); }
            t.albedo.push(255);
            let k = 2.0 * SCALE as f32 * (BASE as f32 / 256.0);
            let n = glam::Vec3::new(-(h(x + 1, y) - h(x - 1, y)) * k, -(h(x, y + 1) - h(x, y - 1)) * k, 1.0).normalize();
            t.normal.extend(n.to_array().map(|f| q(f * 0.5 + 0.5))); t.normal.push(255);
            t.orm.extend([q(s.ao), q(s.rough), q(s.metal), q((s.height - hmin) / hspan)]); // alpha = height 0..1 (parallax, cavity and wear masks)
        } }
    }
    t
}
/// The simple arena layers (floor, crate, gold, grid), on the BASE lattice.
fn legacy(layer: u32, x: u32, y: u32) -> Texel {
    let (x, y) = (x / SCALE, y / SCALE); let n = noise(x, y, layer);
    let base: [f32; 3] = match layer {
        0 => [0.68 + n * 0.3, 0.78 + n * 0.2, 0.54 + n * 0.3],
        1 => { let f = if x < 2 || y < 2 { 0.34 } else { 0.8 + n * 0.18 }; [f; 3] },
        2 => [0.92 + n * 0.08, 0.72 + n * 0.06, 0.22 + n * 0.04],
        _ => { let f = 0.72 + ((x + y) % 4) as f32 * 0.06; [f; 3] },
    };
    let ao = if layer == 1 && (x < 2 || y < 2) { 160.0 / 255.0 } else { 1.0 };
    Texel { albedo: base.map(|f| f.min(1.0)), height: height(x, y, layer) / SCALE as f32, rough: (210.0 + n * 45.0) / 255.0, metal: 1.0, ao }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_repeatable_texture_layers_and_material_factors() {
        let t = generate(); let expected = (SIZE * SIZE * LAYERS * 4) as usize;
        assert_eq!(t.albedo.len(), expected); assert_eq!(t.normal.len(), expected); assert_eq!(t.orm.len(), expected);
        assert_eq!(t.albedo, generate().albedo);
        assert_ne!(&t.albedo[..256], &t.albedo[(SIZE * SIZE * 4) as usize..(SIZE * SIZE * 4) as usize + 256]);
        for m in MATERIALS { assert!((m.layer < TOTAL_LAYERS || m.layer >= SURFACE_MODE) && m.roughness >= 0.04 && m.roughness <= 1.0 && m.metallic >= 0.0 && m.metallic <= 1.0); }
        assert_eq!(MATERIALS[0].tiling, 40.0);
        assert_eq!(MATERIALS[2].metallic, 0.95);
        let px = (2 * SIZE * SIZE * 4) as usize; let (r, g, b) = (t.albedo[px], t.albedo[px + 1], t.albedo[px + 2]);
        assert!(r > g && g > b && (b as f32) < r as f32 * 0.4, "metal layer is gold, not silver: {r} {g} {b}");
    }
    #[test]
    fn synthesized_surfaces_stay_in_physical_ranges_and_are_deterministic() {
        for layer in SKIN_LAYER..LAYERS { for y in 0..SIZE { for x in 0..SIZE {
            let s = synth(layer, x, y);
            assert!(s.albedo.iter().all(|c| c.is_finite() && *c >= 0.02 && *c <= 0.95), "albedo energy bounded (layer {layer})");
            assert!((0.04..=1.0).contains(&s.rough) && (0.0..=1.0).contains(&s.metal) && (0.0..=1.0).contains(&s.ao) && s.height.is_finite());
        } } }
        let a = generate(); let b = generate(); assert_eq!(a.normal, b.normal); assert_eq!(a.orm, b.orm);
    }
    #[test]
    fn each_material_has_its_own_character() {
        let avg = |l: u32, f: &dyn Fn(&Texel) -> f32| (0..SIZE * SIZE).map(|i| f(&synth(l, i % SIZE, i / SIZE))).sum::<f32>() / (SIZE * SIZE) as f32;
        // Skin is warm (red > green > blue) and semi-glossy; fabric is rough; weathered metal is mostly metallic but not entirely.
        let (r, g, b) = (avg(SKIN_LAYER, &|t| t.albedo[0]), avg(SKIN_LAYER, &|t| t.albedo[1]), avg(SKIN_LAYER, &|t| t.albedo[2]));
        assert!(r > g && g > b, "skin has warm undertones");
        assert!(avg(SKIN_LAYER, &|t| t.rough) < avg(FABRIC_LAYER, &|t| t.rough));
        let metal = avg(METAL_LAYER, &|t| t.metal); assert!(metal > 0.6 && metal < 0.99, "metal is weathered: {metal}");
        assert!(avg(ROCK_LAYER, &|t| t.metal) == 0.0 && avg(LEAF_LAYER, &|t| t.metal) == 0.0);
    }
    #[test]
    fn noise_tiles_seamlessly_and_is_smooth() {
        for y in 0..SIZE { let (a, b) = (fbm(0.0, y as f32, 4, 4, 3), fbm(SIZE as f32, y as f32, 4, 4, 3)); assert!((a - b).abs() < 1e-5); }
        // Neighbouring texels differ only a little at the base octave: no per-pixel grain.
        for x in 0..SIZE - 1 { assert!((fbm(x as f32, 5.0, 4, 1, 3) - fbm(x as f32 + 1.0, 5.0, 4, 1, 3)).abs() < 0.12); }
    }
    #[test]
    fn maps_are_high_resolution_and_tile_without_seams() {
        assert!(SIZE >= 512 && 4 << MIPS == SIZE * 2 && SIZE % BASE == 0);
        // Wrapping across the map edge changes a texel no more than stepping inside it: tiled skin and cloth show no seam.
        for layer in [SKIN_LAYER, FABRIC_LAYER] { let mut inner = 0f32; let mut edge = 0f32;
            for y in (0..SIZE).step_by(7) { let d = |a: u32, b: u32| (synth(layer, a, y).height - synth(layer, b, y).height).abs() + (synth(layer, a, y).rough - synth(layer, b, y).rough).abs();
                edge = edge.max(d(SIZE - 1, 0)); for x in [37, 151, 300] { inner = inner.max(d(x, x + 1)); } }
            assert!(edge <= inner * 1.5 + 1e-3, "layer {layer}: edge {edge} vs inner {inner}"); }
    }
    #[test]
    fn encoded_normals_are_unit_length() {
        for p in generate().normal.chunks_exact(4) {
            let n = glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0 * 2.0 - glam::Vec3::ONE;
            assert!((n.length() - 1.0).abs() < 0.015);
        }
    }
}