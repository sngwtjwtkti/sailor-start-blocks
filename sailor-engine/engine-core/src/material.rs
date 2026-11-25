//! Deterministic in-memory PBR textures: no downloads or working-directory dependencies.
pub const SIZE: u32 = 256;
/// 0 floor, 1 crate, 2 gold, 3 grid, 4 skin, 5 woven fabric, 6 weathered metal, 7 rock/bark grain, 8 leaf.
pub const LAYERS: u32 = 9;
pub const SKIN_LAYER: u32 = 4; pub const FABRIC_LAYER: u32 = 5; pub const METAL_LAYER: u32 = 6; pub const ROCK_LAYER: u32 = 7; pub const LEAF_LAYER: u32 = 8;
/// Layers 4.. hold the imported .glb asset's per-material maps (or neutral fallbacks), one per slot.
pub const IMPORTED_LAYER: u32 = LAYERS;
pub const IMPORTED_SLOTS: u32 = 4;
pub const TOTAL_LAYERS: u32 = LAYERS + IMPORTED_SLOTS;

#[derive(Copy, Clone)]
pub struct Material { pub roughness: f32, pub metallic: f32, pub tiling: f32, pub layer: u32 }
/// Layers at or above this are surface modes the shader shades procedurally (terrain splat, water), not texture layers.
pub const SURFACE_MODE: u32 = 100;
pub const MATERIALS: [Material; 11] = [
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
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.2, layer: METAL_LAYER },
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.6, layer: ROCK_LAYER },
    Material { roughness: 1.0, metallic: 0.0, tiling: 2.5, layer: LEAF_LAYER },
];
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
    let x = x % SIZE; let y = y % SIZE;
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
        let k = per as f32 / SIZE as f32;
        sum += vnoise(x * k, y * k, per, seed + o * 31) * amp; norm += amp; amp *= 0.5; per *= 2;
    }
    sum / norm
}
/// A synthesized texel: linear albedo, height (for the normal map), roughness, metallic, cavity AO.
pub struct Texel { pub albedo: [f32; 3], pub height: f32, pub rough: f32, pub metal: f32, pub ao: f32 }
pub fn synth(layer: u32, x: u32, y: u32) -> Texel {
    let (fx, fy) = (x as f32, y as f32);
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
        METAL_LAYER => { // brushed steel streaks, thin scratches and rust/paint-loss patches that kill metalness
            let brush = fbm(fx * 0.06, fy * 2.0, 8, 3, 29);
            let scratch = { let a = (fx * 0.37 + fy * 0.81 + fbm(fx, fy, 4, 1, 31) * 18.0).sin(); (a.abs() < 0.04) as u8 as f32 };
            let rust = ((fbm(fx, fy, 4, 4, 37) - 0.58) * 6.0).clamp(0.0, 1.0);
            let steel = 0.56 + brush * 0.12 + scratch * 0.15; let r = [0.33, 0.15, 0.07];
            let a = [0, 1, 2].map(|i| steel * (1.0 - rust) + r[i] * (0.8 + brush * 0.4) * rust);
            Texel { albedo: a, height: brush * 0.03 - scratch * 0.05 + rust * 0.08, rough: (0.3 + brush * 0.12 - scratch * 0.1) * (1.0 - rust) + 0.9 * rust, metal: 1.0 - rust, ao: 1.0 - rust * 0.15 }
        }
        ROCK_LAYER => { // layered grain with speckled minerals and crack cavities
            let g = fbm(fx, fy, 4, 5, 41); let speck = (hash(x, y, 43) > 0.93) as u8 as f32;
            let crack = (1.0 - (fbm(fx, fy, 8, 2, 47) - 0.5).abs() * 14.0).clamp(0.0, 1.0);
            let v = 0.38 + g * 0.3 + speck * 0.12 - crack * 0.15;
            Texel { albedo: [v, v * 0.96, v * 0.9], height: g * 0.3 - crack * 0.2, rough: 0.78 + g * 0.15, metal: 0.0, ao: 1.0 - crack * 0.35 }
        }
        _ => { // LEAF: overlapping leaf cells with mottling and darker veins between them
            let cell = fbm(fx, fy, 8, 1, 53); let mot = fbm(fx, fy, 4, 3, 59);
            let vein = (1.0 - (cell - 0.5).abs() * 10.0).clamp(0.0, 1.0);
            let v = 0.72 + mot * 0.2 - vein * 0.18;
            Texel { albedo: [v * 0.95, v, v * 0.85], height: cell * 0.25 - vein * 0.1, rough: 0.6 + mot * 0.2, metal: 0.0, ao: 1.0 - vein * 0.2 }
        }
    }
}
pub fn generate() -> Textures {
    let mut t = Textures { albedo: vec![], normal: vec![], orm: vec![] };
    for layer in 0..SKIN_LAYER { for y in 0..SIZE { for x in 0..SIZE {
        let n = noise(x, y, layer);
        let base: [f32; 3] = match layer {
            0 => [0.68 + n * 0.3, 0.78 + n * 0.2, 0.54 + n * 0.3],
            1 => { let f = if x < 2 || y < 2 { 0.34 } else { 0.8 + n * 0.18 }; [f; 3] },
            2 => [0.92 + n * 0.08, 0.72 + n * 0.06, 0.22 + n * 0.04],
            _ => { let f = 0.72 + ((x + y) % 4) as f32 * 0.06; [f; 3] },
        };
        t.albedo.extend(base.map(|f| (f * 255.0) as u8)); t.albedo.push(255);
        let dx = height((x + 1) % SIZE, y, layer) - height((x + SIZE - 1) % SIZE, y, layer);
        let dy = height(x, (y + 1) % SIZE, layer) - height(x, (y + SIZE - 1) % SIZE, layer);
        let normal = glam::Vec3::new(-dx * 2.0, -dy * 2.0, 1.0).normalize();
        t.normal.extend(normal.to_array().map(|f| ((f * 0.5 + 0.5) * 255.0) as u8)); t.normal.push(255);
        let ao = if layer == 1 && (x < 2 || y < 2) { 160 } else { 255 };
        t.orm.extend([ao, (210.0 + n * 45.0) as u8, 255, 255]);
    } } }
    let q = |f: f32| (f.clamp(0.0, 1.0) * 255.0).round() as u8;
    for layer in 4..LAYERS { for y in 0..SIZE { for x in 0..SIZE {
        let s = synth(layer, x, y);
        // Albedo is stored sRGB (texture format decodes it).
        t.albedo.extend(s.albedo.map(|c| q(c.max(0.0).powf(1.0 / 2.2)))); t.albedo.push(255);
        let h = |dx: i32, dy: i32| synth(layer, ((x as i32 + dx).rem_euclid(SIZE as i32)) as u32, ((y as i32 + dy).rem_euclid(SIZE as i32)) as u32).height;
        let n = glam::Vec3::new(-(h(1, 0) - h(-1, 0)) * 2.0, -(h(0, 1) - h(0, -1)) * 2.0, 1.0).normalize();
        t.normal.extend(n.to_array().map(|f| q(f * 0.5 + 0.5))); t.normal.push(255);
        t.orm.extend([q(s.ao), q(s.rough), q(s.metal), 255]);
    } } }
    t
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
    fn encoded_normals_are_unit_length() {
        for p in generate().normal.chunks_exact(4) {
            let n = glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0 * 2.0 - glam::Vec3::ONE;
            assert!((n.length() - 1.0).abs() < 0.015);
        }
    }
}