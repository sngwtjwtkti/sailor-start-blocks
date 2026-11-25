//! Deterministic in-memory PBR textures: no downloads or working-directory dependencies.
pub const SIZE: u32 = 64;
pub const LAYERS: u32 = 4;
/// Layers 4.. hold the imported .glb asset's per-material maps (or neutral fallbacks), one per slot.
pub const IMPORTED_LAYER: u32 = LAYERS;
pub const IMPORTED_SLOTS: u32 = 4;
pub const TOTAL_LAYERS: u32 = LAYERS + IMPORTED_SLOTS;

#[derive(Copy, Clone)]
pub struct Material { pub roughness: f32, pub metallic: f32, pub tiling: f32, pub layer: u32 }
/// Layers at or above this are surface modes the shader shades procedurally (terrain splat, water), not texture layers.
pub const SURFACE_MODE: u32 = 100;
pub const MATERIALS: [Material; 7] = [
    Material { roughness: 0.95, metallic: 0.0, tiling: 40.0, layer: 0 },
    Material { roughness: 0.78, metallic: 0.0, tiling: 3.0, layer: 1 },
    Material { roughness: 0.27, metallic: 0.95, tiling: 2.0, layer: 2 },
    Material { roughness: 0.9, metallic: 0.0, tiling: 3.0, layer: 3 },
    // Imported asset: factors are baked into its ORM layer, so params stay neutral.
    Material { roughness: 1.0, metallic: 1.0, tiling: 1.0, layer: IMPORTED_LAYER },
    // Terrain splat (grass/dirt/rock/snow by height, slope, moisture) and the lake surface.
    Material { roughness: 1.0, metallic: 0.0, tiling: 1.0, layer: SURFACE_MODE },
    Material { roughness: 0.05, metallic: 0.0, tiling: 1.0, layer: SURFACE_MODE + 1 },
];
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
pub fn generate() -> Textures {
    let mut t = Textures { albedo: vec![], normal: vec![], orm: vec![] };
    for layer in 0..LAYERS { for y in 0..SIZE { for x in 0..SIZE {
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
    fn encoded_normals_are_unit_length() {
        for p in generate().normal.chunks_exact(4) {
            let n = glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0 * 2.0 - glam::Vec3::ONE;
            assert!((n.length() - 1.0).abs() < 0.015);
        }
    }
}