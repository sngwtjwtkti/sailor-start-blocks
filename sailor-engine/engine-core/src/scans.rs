//! Real photographic PBR scans (ambientCG, CC0 1.0), embedded in the binary and decoded into texture-array layers.
//! Each layer: albedo, tangent-space normal (OpenGL), ORM (R ambient occlusion, G roughness, B metalness, A height).
use crate::material::SIZE;
pub struct Scan { pub name: &'static str, pub color: &'static [u8], pub normal: &'static [u8], pub rough: &'static [u8],
    pub metal: Option<&'static [u8]>, pub ao: Option<&'static [u8]>, pub height: Option<&'static [u8]> }
pub const SCANS: [Scan; 16] = [
    Scan { name: "Asphalt033", color: include_bytes!("../assets/scans/Asphalt033/color.jpg"), normal: include_bytes!("../assets/scans/Asphalt033/normal.jpg"), rough: include_bytes!("../assets/scans/Asphalt033/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/Asphalt033/ao.jpg")), height: Some(include_bytes!("../assets/scans/Asphalt033/height.jpg")) },
    Scan { name: "Bricks105", color: include_bytes!("../assets/scans/Bricks105/color.jpg"), normal: include_bytes!("../assets/scans/Bricks105/normal.jpg"), rough: include_bytes!("../assets/scans/Bricks105/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/Bricks105/ao.jpg")), height: Some(include_bytes!("../assets/scans/Bricks105/height.jpg")) },
    Scan { name: "Bricks108A", color: include_bytes!("../assets/scans/Bricks108A/color.jpg"), normal: include_bytes!("../assets/scans/Bricks108A/normal.jpg"), rough: include_bytes!("../assets/scans/Bricks108A/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/Bricks108A/ao.jpg")), height: Some(include_bytes!("../assets/scans/Bricks108A/height.jpg")) },
    Scan { name: "Concrete034", color: include_bytes!("../assets/scans/Concrete034/color.jpg"), normal: include_bytes!("../assets/scans/Concrete034/normal.jpg"), rough: include_bytes!("../assets/scans/Concrete034/rough.jpg"), metal: None, ao: None, height: Some(include_bytes!("../assets/scans/Concrete034/height.jpg")) },
    Scan { name: "Concrete049", color: include_bytes!("../assets/scans/Concrete049/color.jpg"), normal: include_bytes!("../assets/scans/Concrete049/normal.jpg"), rough: include_bytes!("../assets/scans/Concrete049/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/Concrete049/ao.jpg")), height: Some(include_bytes!("../assets/scans/Concrete049/height.jpg")) },
    Scan { name: "Wood099", color: include_bytes!("../assets/scans/Wood099/color.jpg"), normal: include_bytes!("../assets/scans/Wood099/normal.jpg"), rough: include_bytes!("../assets/scans/Wood099/rough.jpg"), metal: None, ao: None, height: Some(include_bytes!("../assets/scans/Wood099/height.jpg")) },
    Scan { name: "Planks040", color: include_bytes!("../assets/scans/Planks040/color.jpg"), normal: include_bytes!("../assets/scans/Planks040/normal.jpg"), rough: include_bytes!("../assets/scans/Planks040/rough.jpg"), metal: Some(include_bytes!("../assets/scans/Planks040/metal.jpg")), ao: Some(include_bytes!("../assets/scans/Planks040/ao.jpg")), height: Some(include_bytes!("../assets/scans/Planks040/height.jpg")) },
    Scan { name: "Metal063", color: include_bytes!("../assets/scans/Metal063/color.jpg"), normal: include_bytes!("../assets/scans/Metal063/normal.jpg"), rough: include_bytes!("../assets/scans/Metal063/rough.jpg"), metal: Some(include_bytes!("../assets/scans/Metal063/metal.jpg")), ao: None, height: Some(include_bytes!("../assets/scans/Metal063/height.jpg")) },
    Scan { name: "PaintedMetal004", color: include_bytes!("../assets/scans/PaintedMetal004/color.jpg"), normal: include_bytes!("../assets/scans/PaintedMetal004/normal.jpg"), rough: include_bytes!("../assets/scans/PaintedMetal004/rough.jpg"), metal: Some(include_bytes!("../assets/scans/PaintedMetal004/metal.jpg")), ao: None, height: Some(include_bytes!("../assets/scans/PaintedMetal004/height.jpg")) },
    Scan { name: "Plaster001", color: include_bytes!("../assets/scans/Plaster001/color.jpg"), normal: include_bytes!("../assets/scans/Plaster001/normal.jpg"), rough: include_bytes!("../assets/scans/Plaster001/rough.jpg"), metal: None, ao: None, height: Some(include_bytes!("../assets/scans/Plaster001/height.jpg")) },
    Scan { name: "Plaster007", color: include_bytes!("../assets/scans/Plaster007/color.jpg"), normal: include_bytes!("../assets/scans/Plaster007/normal.jpg"), rough: include_bytes!("../assets/scans/Plaster007/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/Plaster007/ao.jpg")), height: Some(include_bytes!("../assets/scans/Plaster007/height.jpg")) },
    Scan { name: "Rock064", color: include_bytes!("../assets/scans/Rock064/color.jpg"), normal: include_bytes!("../assets/scans/Rock064/normal.jpg"), rough: include_bytes!("../assets/scans/Rock064/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/Rock064/ao.jpg")), height: Some(include_bytes!("../assets/scans/Rock064/height.jpg")) },
    Scan { name: "Tiles141", color: include_bytes!("../assets/scans/Tiles141/color.jpg"), normal: include_bytes!("../assets/scans/Tiles141/normal.jpg"), rough: include_bytes!("../assets/scans/Tiles141/rough.jpg"), metal: None, ao: None, height: Some(include_bytes!("../assets/scans/Tiles141/height.jpg")) },
    Scan { name: "PavingStones153", color: include_bytes!("../assets/scans/PavingStones153/color.jpg"), normal: include_bytes!("../assets/scans/PavingStones153/normal.jpg"), rough: include_bytes!("../assets/scans/PavingStones153/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/PavingStones153/ao.jpg")), height: Some(include_bytes!("../assets/scans/PavingStones153/height.jpg")) },
    Scan { name: "Gravel041", color: include_bytes!("../assets/scans/Gravel041/color.jpg"), normal: include_bytes!("../assets/scans/Gravel041/normal.jpg"), rough: include_bytes!("../assets/scans/Gravel041/rough.jpg"), metal: None, ao: Some(include_bytes!("../assets/scans/Gravel041/ao.jpg")), height: Some(include_bytes!("../assets/scans/Gravel041/height.jpg")) },
    Scan { name: "Marble012", color: include_bytes!("../assets/scans/Marble012/color.jpg"), normal: include_bytes!("../assets/scans/Marble012/normal.jpg"), rough: include_bytes!("../assets/scans/Marble012/rough.jpg"), metal: None, ao: None, height: Some(include_bytes!("../assets/scans/Marble012/height.jpg")) },
];
pub struct ScanLayer { pub albedo: Vec<u8>, pub normal: Vec<u8>, pub orm: Vec<u8> }
fn dec(b: &[u8]) -> image::RgbaImage {
    let i = image::load_from_memory_with_format(b, image::ImageFormat::Jpeg).expect("embedded scan decodes");
    let i = if i.width() != SIZE || i.height() != SIZE { i.resize_exact(SIZE, SIZE, image::imageops::FilterType::Lanczos3) } else { i };
    i.to_rgba8()
}
pub fn layer(s: &Scan) -> ScanLayer {
    let c = dec(s.color); let n = dec(s.normal); let r = dec(s.rough);
    let m = s.metal.map(dec); let a = s.ao.map(dec); let h = s.height.map(dec);
    let px = (SIZE * SIZE) as usize;
    let (mut albedo, mut normal, mut orm) = (Vec::with_capacity(px * 4), Vec::with_capacity(px * 4), Vec::with_capacity(px * 4));
    for i in 0..px {
        let g = |im: &Option<image::RgbaImage>, d: u8| im.as_ref().map(|x| x.as_raw()[i * 4]).unwrap_or(d);
        albedo.extend_from_slice(&c.as_raw()[i * 4..i * 4 + 3]); albedo.push(255);
        normal.extend_from_slice(&n.as_raw()[i * 4..i * 4 + 3]); normal.push(255);
        orm.extend_from_slice(&[g(&a, 255), r.as_raw()[i * 4], g(&m, 0), g(&h, 128)]);
    }
    ScanLayer { albedo, normal, orm }
}
pub fn all() -> Vec<ScanLayer> { SCANS.iter().map(layer).collect() }
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn scans_decode_to_full_maps() {
        for s in SCANS.iter() {
            let l = layer(s); let n = (SIZE * SIZE * 4) as usize;
            assert_eq!(l.albedo.len(), n); assert_eq!(l.normal.len(), n); assert_eq!(l.orm.len(), n);
            let mean = l.albedo.chunks(4).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).sum::<u32>() as f32 / (SIZE * SIZE * 3) as f32;
            assert!(mean > 15.0 && mean < 245.0, "{} albedo mean {mean}", s.name);
            let nz = l.normal.chunks(4).map(|p| p[2] as u32).sum::<u32>() as f32 / (SIZE * SIZE) as f32;
            assert!(nz > 150.0, "{} normal looks wrong (blue mean {nz})", s.name);
        }
    }
}
