//! Ingest any glTF/GLB (e.g. TRELLIS.2 output) into a look Scene so it can be rendered in every Sailor style.
use super::scene::{mat, ImpMat, Palette, Scene, Tex};
use glam::{Vec2, Vec3};

/// `yaw_deg` rotates the model about Y so its front faces -Z (Sailor convention). glTF models usually face +Z, so the default is 180.
pub fn scene_from_glb(path: &str, yaw_deg: f32) -> Result<Scene, String> {
    let b = crate::asset_loader::load_glb(std::path::Path::new(path)).map_err(|e| e.to_string())?;
    let mut sc = Scene::default();
    sc.palette = Some(Palette { skin: [0.8; 3], skin_deep: [0.6; 3], hair: [0.2; 3], hair_tip: [0.3; 3], cloth_a: [0.5; 3], cloth_b: [0.4; 3], trim: [0.8; 3], iris: [0.3; 3], lip: [0.6; 3], body: [0.6; 3], belly: [0.7; 3], accent: [0.8; 3], glow: [1.0; 3] });
    sc.textures = b.images.iter().map(|i| Tex { w: i.width, h: i.height, px: i.pixels.clone() }).collect();
    sc.imp_mats = b.materials.iter().map(|m| ImpMat { base: m.base_color, rough: m.roughness, metal: m.metallic, albedo: m.albedo }).collect();
    if sc.imp_mats.is_empty() { sc.imp_mats.push(ImpMat { base: [0.7, 0.7, 0.7, 1.0], rough: 0.6, metal: 0.0, albedo: None }); }
    let rot = glam::Mat3::from_rotation_y(yaw_deg.to_radians());
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for m in &b.meshes { for v in &m.vertices { let p = rot * Vec3::from(v.pos); lo = lo.min(p); hi = hi.max(p); } }
    let h = (hi.y - lo.y).max(1e-4); let k = 1.7 / h; let c = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
    for m in &b.meshes {
        let base = sc.pos.len() as u32; let mi = m.material.unwrap_or(0).min(sc.imp_mats.len() - 1) as u16;
        for v in &m.vertices { let p = (rot * Vec3::from(v.pos) - c) * k; let n = (rot * Vec3::from(v.normal)).normalize_or_zero(); let t = (rot * Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2])).normalize_or_zero();
            sc.push_vert(p, if n == Vec3::ZERO { Vec3::Y } else { n }, if t == Vec3::ZERO { Vec3::X } else { t }, Vec2::from(v.uv)); }
        for t in m.indices.chunks(3) { if t.len() == 3 { sc.push_tri(base + t[0], base + t[1], base + t[2], mat::IMPORTED, mi, false); } }
    }
    sc.height = 1.7; sc.head_c = Vec3::new(0.0, 1.55, 0.0); sc.head_r = 0.12;
    Ok(sc)
}
