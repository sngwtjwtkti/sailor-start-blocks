//! glTF 2.0 / .glb import with validation, tangent synthesis, weight normalisation and neutral fallbacks.
use crate::mesh::Vertex;
use glam::{Vec2, Vec3};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct RgbaImage { pub width: u32, pub height: u32, pub pixels: Vec<u8> }

#[derive(Clone, Debug)]
pub struct ImportedMaterial {
    pub base_color: [f32; 4], pub metallic: f32, pub roughness: f32, pub normal_scale: f32,
    pub albedo: Option<usize>, pub normal: Option<usize>, pub metallic_roughness: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct ImportedMesh { pub vertices: Vec<Vertex>, pub indices: Vec<u32>, pub material: Option<usize> }

#[derive(Clone, Debug, Default)]
pub struct ImportedMeshBundle { pub meshes: Vec<ImportedMesh>, pub materials: Vec<ImportedMaterial>, pub images: Vec<RgbaImage> }

#[derive(Debug)]
pub enum AssetError { Import(String), Invalid(String) }
impl std::fmt::Display for AssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { Self::Import(e) => write!(f, "glTF import failed: {e}"), Self::Invalid(e) => write!(f, "invalid mesh: {e}") }
    }
}

pub fn load_glb(path: &Path) -> Result<ImportedMeshBundle, AssetError> {
    let (doc, buffers, images) = gltf::import(path).map_err(|e| AssetError::Import(e.to_string()))?;
    let images = images.into_iter().map(to_rgba).collect::<Result<Vec<_>, _>>()?;
    let materials = doc.materials().map(|m| {
        let pbr = m.pbr_metallic_roughness();
        ImportedMaterial {
            base_color: pbr.base_color_factor(), metallic: pbr.metallic_factor(), roughness: pbr.roughness_factor().max(0.04),
            normal_scale: m.normal_texture().map_or(1.0, |n| n.scale()),
            albedo: pbr.base_color_texture().map(|t| t.texture().source().index()),
            normal: m.normal_texture().map(|t| t.texture().source().index()),
            metallic_roughness: pbr.metallic_roughness_texture().map(|t| t.texture().source().index()),
        }
    }).collect();
    let mut meshes = vec![];
    // Walk the default scene so node transforms (wheels, sub-parts) are baked in; skinned nodes stay in bind space.
    let roots: Vec<gltf::Node> = doc.default_scene().or_else(|| doc.scenes().next()).map(|sc| sc.nodes().collect()).unwrap_or_default();
    let mut stack: Vec<(gltf::Node, glam::Mat4)> = roots.into_iter().map(|n| (n, glam::Mat4::IDENTITY)).collect();
    let mut seen = false;
    while let Some((node, parent)) = stack.pop() {
        let world = parent * glam::Mat4::from_cols_array_2d(&node.transform().matrix());
        if let Some(mesh) = node.mesh() { seen = true; add_mesh(&mesh, &buffers, if node.skin().is_some() { None } else { Some(world) }, &mut meshes)?; }
        for c in node.children() { stack.push((c, world)); }
    }
    if !seen { for mesh in doc.meshes() { add_mesh(&mesh, &buffers, None, &mut meshes)?; } }
    if meshes.is_empty() { return Err(AssetError::Invalid("no triangle primitives".into())); }
    Ok(ImportedMeshBundle { meshes, materials, images })
}

fn add_mesh(mesh: &gltf::Mesh, buffers: &[gltf::buffer::Data], world: Option<glam::Mat4>, meshes: &mut Vec<ImportedMesh>) -> Result<(), AssetError> {
    for prim in mesh.primitives() {
        if prim.mode() != gltf::mesh::Mode::Triangles { continue; }
        let r = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
        let pos: Vec<[f32; 3]> = r.read_positions().ok_or_else(|| AssetError::Invalid("primitive without POSITION".into()))?.collect();
        let n = pos.len();
        let indices: Vec<u32> = r.read_indices().map(|i| i.into_u32().collect()).unwrap_or_else(|| (0..n as u32).collect());
        let normals: Option<Vec<[f32; 3]>> = r.read_normals().map(|i| i.collect());
        let uvs: Vec<[f32; 2]> = r.read_tex_coords(0).map(|i| i.into_f32().collect()).unwrap_or_else(|| vec![[0.0; 2]; n]);
        let tangents: Option<Vec<[f32; 4]>> = r.read_tangents().map(|i| i.collect());
        let joints: Vec<[u16; 4]> = r.read_joints(0).map(|i| i.into_u16().collect()).unwrap_or_else(|| vec![[0; 4]; n]);
        let weights: Vec<[f32; 4]> = r.read_weights(0).map(|i| i.into_f32().collect()).unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 0.0]; n]);
        let mut v: Vec<Vertex> = (0..n).map(|i| Vertex {
            pos: pos[i], normal: normals.as_ref().map_or([0.0; 3], |a| a[i]), uv: *uvs.get(i).unwrap_or(&[0.0; 2]),
            tangent: tangents.as_ref().map_or([0.0; 4], |a| a[i]),
            joints: joints.get(i).map_or([0; 4], |j| j.map(u32::from)), weights: *weights.get(i).unwrap_or(&[1.0, 0.0, 0.0, 0.0]),
        }).collect();
        validate(&v, &indices)?;
        if normals.is_none() { compute_normals(&mut v, &indices); }
        if tangents.is_none() { compute_tangents(&mut v, &indices); }
        if let Some(w) = world { bake_transform(&mut v, w); }
        sanitize(&mut v);
        meshes.push(ImportedMesh { vertices: v, indices, material: prim.material().index() });
    }
    Ok(())
}

/// Bake a node's world matrix into positions, normals and tangents (inverse-transpose for normals).
pub fn bake_transform(v: &mut [Vertex], world: glam::Mat4) {
    let nm = glam::Mat3::from_mat4(world).inverse().transpose();
    let flip = glam::Mat3::from_mat4(world).determinant() < 0.0;
    for x in v.iter_mut() {
        x.pos = world.transform_point3(Vec3::from(x.pos)).into();
        x.normal = (nm * Vec3::from(x.normal)).normalize_or_zero().into();
        let t = (glam::Mat3::from_mat4(world) * Vec3::new(x.tangent[0], x.tangent[1], x.tangent[2])).normalize_or_zero();
        x.tangent = [t.x, t.y, t.z, if flip { -x.tangent[3] } else { x.tangent[3] }];
    }
}

/// Decode a standalone PNG/JPEG texture to RGBA8.
pub fn load_texture_file(path: &Path) -> Result<RgbaImage, AssetError> {
    let img = image::open(path).map_err(|e| AssetError::Import(e.to_string()))?.to_rgba8();
    Ok(RgbaImage { width: img.width(), height: img.height(), pixels: img.into_raw() })
}

fn to_rgba(d: gltf::image::Data) -> Result<RgbaImage, AssetError> {
    use gltf::image::Format::*;
    let px = d.pixels;
    let pixels = match d.format {
        R8G8B8A8 => px,
        R8G8B8 => px.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        R8G8 => px.chunks_exact(2).flat_map(|c| [c[0], c[1], 0, 255]).collect(),
        R8 => px.iter().flat_map(|&c| [c, c, c, 255]).collect(),
        f => return Err(AssetError::Invalid(format!("unsupported image format {f:?}"))),
    };
    Ok(RgbaImage { width: d.width, height: d.height, pixels })
}

pub fn validate(v: &[Vertex], idx: &[u32]) -> Result<(), AssetError> {
    if v.is_empty() || idx.is_empty() { return Err(AssetError::Invalid("empty vertices or indices".into())); }
    if idx.len() % 3 != 0 { return Err(AssetError::Invalid("index count not a multiple of 3".into())); }
    if let Some(i) = idx.iter().find(|&&i| i as usize >= v.len()) { return Err(AssetError::Invalid(format!("index {i} >= {}", v.len()))); }
    if v.iter().any(|x| !x.pos.iter().chain(&x.uv).all(|f| f.is_finite())) { return Err(AssetError::Invalid("non-finite position/uv".into())); }
    Ok(())
}

pub fn compute_normals(v: &mut [Vertex], idx: &[u32]) {
    let mut acc = vec![Vec3::ZERO; v.len()];
    for t in idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(v[i as usize].pos));
        let n = (b - a).cross(c - a);
        for &i in t { acc[i as usize] += n; }
    }
    for (x, n) in v.iter_mut().zip(acc) { x.normal = n.into(); }
}

/// Per-triangle UV-gradient tangents, Gram-Schmidt orthonormalised against the normal, with handedness in w.
pub fn compute_tangents(v: &mut [Vertex], idx: &[u32]) {
    let (mut tan, mut bit) = (vec![Vec3::ZERO; v.len()], vec![Vec3::ZERO; v.len()]);
    for t in idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| v[i as usize]);
        let (e1, e2) = (Vec3::from(b.pos) - Vec3::from(a.pos), Vec3::from(c.pos) - Vec3::from(a.pos));
        let (d1, d2) = (Vec2::from(b.uv) - Vec2::from(a.uv), Vec2::from(c.uv) - Vec2::from(a.uv));
        let det = d1.x * d2.y - d2.x * d1.y;
        if det.abs() < 1e-12 { continue; }
        let r = 1.0 / det;
        let (tv, bv) = ((e1 * d2.y - e2 * d1.y) * r, (e2 * d1.x - e1 * d2.x) * r);
        for &i in t { tan[i as usize] += tv; bit[i as usize] += bv; }
    }
    for (i, x) in v.iter_mut().enumerate() {
        let n = safe_normal(x.normal);
        let mut t = tan[i] - n * n.dot(tan[i]);
        if t.length_squared() < 1e-12 || !t.is_finite() { t = n.any_orthonormal_vector(); }
        let t = t.normalize();
        let w = if n.cross(t).dot(bit[i]) < 0.0 { -1.0 } else { 1.0 };
        x.tangent = [t.x, t.y, t.z, w];
    }
}

fn safe_normal(n: [f32; 3]) -> Vec3 {
    let n = Vec3::from(n);
    if n.is_finite() && n.length_squared() > 1e-12 { n.normalize() } else { Vec3::Y }
}

pub fn normalize_weights(w: [f32; 4]) -> [f32; 4] {
    let w = w.map(|x| if x.is_finite() && x > 0.0 { x } else { 0.0 });
    let s: f32 = w.iter().sum();
    if s > 0.0 { w.map(|x| x / s) } else { [1.0, 0.0, 0.0, 0.0] }
}

/// Final guarantees: unit normals, finite unit tangents with w = ±1, weights summing to 1.
pub fn sanitize(v: &mut [Vertex]) {
    for x in v {
        let n = safe_normal(x.normal); x.normal = n.into();
        let t = Vec3::new(x.tangent[0], x.tangent[1], x.tangent[2]);
        let t = if t.is_finite() && t.length_squared() > 1e-12 { (t - n * n.dot(t)).try_normalize().unwrap_or(n.any_orthonormal_vector()) } else { n.any_orthonormal_vector() };
        x.tangent = [t.x, t.y, t.z, if x.tangent[3] < 0.0 { -1.0 } else { 1.0 }];
        x.weights = normalize_weights(x.weights);
    }
}

pub fn fallback_albedo_rgba8() -> RgbaImage { RgbaImage { width: 4, height: 4, pixels: [255u8, 255, 255, 255].repeat(16) } }
pub fn fallback_normal_rgba8() -> RgbaImage { RgbaImage { width: 4, height: 4, pixels: [128u8, 128, 255, 255].repeat(16) } }
/// R = occlusion, G = roughness (~0.7), B = metallic.
pub fn fallback_orm_rgba8() -> RgbaImage { RgbaImage { width: 4, height: 4, pixels: [255u8, 180, 0, 255].repeat(16) } }

/// One SIZE×SIZE RGBA8 layer per map, ready to append to the renderer's material arrays.
#[derive(Clone, Debug, PartialEq)]
pub struct AssetLayer { pub albedo: Vec<u8>, pub normal: Vec<u8>, pub orm: Vec<u8> }

/// Box-filter (downscale) or nearest (upscale) an image to `size`×`size`.
pub fn resample(img: &RgbaImage, size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    if img.width == 0 || img.height == 0 || img.pixels.len() < (img.width * img.height * 4) as usize { return [255u8; 4].repeat((size * size) as usize); }
    for y in 0..size { for x in 0..size {
        let (x0, x1) = (x * img.width / size, ((x + 1) * img.width / size).max(x * img.width / size + 1).min(img.width));
        let (y0, y1) = (y * img.height / size, ((y + 1) * img.height / size).max(y * img.height / size + 1).min(img.height));
        let mut sum = [0u32; 4]; let mut n = 0;
        for sy in y0..y1 { for sx in x0..x1 { let i = ((sy * img.width + sx) * 4) as usize; for c in 0..4 { sum[c] += img.pixels[i + c] as u32; } n += 1; } }
        out.extend(sum.map(|v| (v / n.max(1)) as u8));
    } }
    out
}
fn neutral_layer(size: u32) -> AssetLayer {
    AssetLayer { albedo: resample(&fallback_albedo_rgba8(), size), normal: resample(&fallback_normal_rgba8(), size), orm: resample(&fallback_orm_rgba8(), size) }
}
/// Build the asset's GPU layer from its first material: embedded maps when present, neutral 4×4 fallbacks otherwise,
/// with glTF base colour / roughness / metallic factors baked in.
pub fn asset_layer(b: &ImportedMeshBundle, size: u32) -> AssetLayer {
    material_layer(b, b.meshes.iter().find_map(|m| m.material).and_then(|i| b.materials.get(i)).or(b.materials.first()), size)
}
/// One GPU layer for one glTF material (None = neutral).
pub fn material_layer(b: &ImportedMeshBundle, m: Option<&ImportedMaterial>, size: u32) -> AssetLayer {
    let mut l = neutral_layer(size);
    let Some(m) = m else { return l };
    let pick = |i: Option<usize>| i.and_then(|i| b.images.get(i)).map(|img| resample(img, size));
    if let Some(a) = pick(m.albedo) { l.albedo = a; }
    if let Some(n) = pick(m.normal) { l.normal = n; }
    if let Some(mr) = pick(m.metallic_roughness) { for (o, s) in l.orm.chunks_exact_mut(4).zip(mr.chunks_exact(4)) { o[1] = s[1]; o[2] = s[2]; } }
    for p in l.albedo.chunks_exact_mut(4) {
        for c in 0..3 { let lin = (p[c] as f32 / 255.0).powf(2.2) * m.base_color[c].clamp(0.0, 1.0); p[c] = (lin.powf(1.0 / 2.2) * 255.0).round() as u8; }
    }
    for p in l.orm.chunks_exact_mut(4) {
        p[1] = (p[1] as f32 * m.roughness.clamp(0.0, 1.0)).round() as u8; p[2] = (p[2] as f32 * m.metallic.clamp(0.0, 1.0)).round() as u8;
    }
    l
}
/// A contiguous index range of the merged asset drawn with one material slot (array layer IMPORTED_LAYER + slot).
#[derive(Clone, Debug, PartialEq)]
pub struct AssetSubmesh { pub start: u32, pub count: u32, pub slot: u32 }

/// A merged, renderer-ready asset: one vertex/index buffer, per-material submeshes and exactly
/// `material::IMPORTED_SLOTS` texture layers (unused slots are neutral).
pub struct LoadedAsset { pub vertices: Vec<Vertex>, pub indices: Vec<u32>, pub submeshes: Vec<AssetSubmesh>, pub layers: Vec<AssetLayer>, pub error: Option<String> }

/// Map each distinct glTF material (in first-use order) to a slot; materials beyond the slot budget share the last slot.
pub fn material_slots(b: &ImportedMeshBundle, max: usize) -> Vec<(Option<usize>, u32)> {
    let mut order: Vec<Option<usize>> = vec![];
    for m in &b.meshes { if !order.contains(&m.material) { order.push(m.material); } }
    order.into_iter().enumerate().map(|(i, m)| (m, i.min(max - 1) as u32)).collect()
}

/// Merge every primitive, group indices by material slot, and build one texture layer per slot.
pub fn build_asset(b: &ImportedMeshBundle, size: u32) -> LoadedAsset {
    let max = crate::material::IMPORTED_SLOTS as usize;
    let slots = material_slots(b, max);
    let slot_of = |m: Option<usize>| slots.iter().find(|(k, _)| *k == m).map_or(0, |(_, s)| *s);
    let mut vertices = vec![]; let mut per_slot: Vec<Vec<u32>> = vec![vec![]; max];
    for m in &b.meshes {
        let base = vertices.len() as u32; vertices.extend_from_slice(&m.vertices);
        per_slot[slot_of(m.material) as usize].extend(m.indices.iter().map(|x| x + base));
    }
    let (mut indices, mut submeshes) = (vec![], vec![]);
    for (slot, idx) in per_slot.into_iter().enumerate() {
        if idx.is_empty() { continue; }
        submeshes.push(AssetSubmesh { start: indices.len() as u32, count: idx.len() as u32, slot: slot as u32 }); indices.extend(idx);
    }
    let mut layers: Vec<AssetLayer> = (0..max).map(|_| neutral_layer(size)).collect();
    for (m, slot) in slots.iter().rev() { // reverse so the first material wins a shared overflow slot
        layers[*slot as usize] = material_layer(b, m.and_then(|i| b.materials.get(i)), size);
    }
    LoadedAsset { vertices, indices, submeshes, layers, error: None }
}

/// Load a .glb into a multi-material asset, or the built-in cube with neutral maps on any failure.
pub fn load_asset(path: Option<&Path>, size: u32) -> LoadedAsset {
    let fallback = |error: Option<String>| {
        let (v, i) = crate::mesh::cube(); let indices: Vec<u32> = i.into_iter().map(u32::from).collect();
        LoadedAsset { vertices: v, submeshes: vec![AssetSubmesh { start: 0, count: indices.len() as u32, slot: 0 }], indices,
            layers: (0..crate::material::IMPORTED_SLOTS).map(|_| neutral_layer(size)).collect(), error }
    };
    let Some(p) = path else { return fallback(None) };
    match load_glb(p) {
        Ok(b) => { let a = build_asset(&b, size); if a.vertices.is_empty() { fallback(Some(format!("{} has no meshes", p.display()))) } else { a } }
        Err(e) => fallback(Some(e.to_string())),
    }
}

/// Load a glTF into the renderer's u32 mesh format plus its texture layer, or fall back to the built-in cube
/// and neutral maps so runs never fail on a missing file.
pub fn asset_or_fallback(path: Option<&Path>, size: u32) -> ((Vec<Vertex>, Vec<u32>), AssetLayer, Option<String>) {
    let cube = || { let (v, i) = crate::mesh::cube(); (v, i.into_iter().map(u32::from).collect::<Vec<u32>>()) };
    let Some(p) = path else { return (cube(), neutral_layer(size), None) };
    match load_glb(p) {
        Ok(b) => {
            let (mut v, mut i) = (vec![], vec![]);
            for m in &b.meshes { let base = v.len() as u32; v.extend_from_slice(&m.vertices); i.extend(m.indices.iter().map(|x| x + base)); }
            if v.is_empty() { return (cube(), neutral_layer(size), Some(format!("{} has no meshes", p.display()))); }
            let layer = asset_layer(&b, size);
            ((v, i), layer, None)
        }
        Err(e) => (cube(), neutral_layer(size), Some(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write_quad_gltf(dir: &Path) -> std::path::PathBuf {
        // Quad without NORMAL or TANGENT so the loader must synthesise both.
        let mut bin: Vec<u8> = vec![];
        for p in [[0f32, 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]] { for f in p { bin.extend(f.to_le_bytes()); } }
        for t in [[0f32, 0.], [1., 0.], [1., 1.], [0., 1.]] { for f in t { bin.extend(f.to_le_bytes()); } }
        for i in [0u16, 1, 2, 0, 2, 3] { bin.extend(i.to_le_bytes()); }
        std::fs::write(dir.join("quad.bin"), &bin).unwrap();
        let json = r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"quad.bin","byteLength":92}],
          "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":48},{"buffer":0,"byteOffset":48,"byteLength":32},{"buffer":0,"byteOffset":80,"byteLength":12}],
          "accessors":[{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
                       {"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"},{"bufferView":2,"componentType":5123,"count":6,"type":"SCALAR"}],
          "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[1,0.5,0.2,1],"metallicFactor":0.3,"roughnessFactor":0.0}}],
          "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2,"material":0}]}],
          "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0}"#;
        let p = dir.join("quad.gltf"); std::fs::write(&p, json).unwrap(); p
    }
    #[test]
    fn missing_file_is_a_clean_error_and_falls_back() {
        assert!(matches!(load_glb(Path::new("/nope/missing.glb")), Err(AssetError::Import(_))));
        let ((v, i), layer, err) = asset_or_fallback(Some(Path::new("/nope/missing.glb")), 8);
        assert!(err.is_some() && !v.is_empty() && !i.is_empty());
        assert_eq!(layer.albedo.len(), 8 * 8 * 4);
        assert_eq!(&layer.normal[..3], &[128, 128, 255]);
    }
    #[test]
    fn meshes_over_65535_vertices_load_with_u32_indices() {
        // 300×300 grid = 90,000 vertices, far beyond the old u16 cap.
        let n = 300u32; let mut bin: Vec<u8> = vec![];
        for y in 0..n { for x in 0..n { for f in [x as f32, y as f32, 0.0] { bin.extend(f.to_le_bytes()); } } }
        let pos_len = bin.len();
        let mut count = 0;
        for y in 0..n - 1 { for x in 0..n - 1 { let a = y * n + x; for i in [a, a + 1, a + n + 1, a, a + n + 1, a + n] { bin.extend(i.to_le_bytes()); count += 1; } } }
        let dir = std::env::temp_dir().join(format!("sailor-big-{}", std::process::id())); std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("big.bin"), &bin).unwrap();
        let json = format!(r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"uri":"big.bin","byteLength":{}}}],
          "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{}}}],
          "accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[{m},{m},0]}},
                       {{"bufferView":1,"componentType":5125,"count":{count},"type":"SCALAR"}}],
          "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
          bin.len(), bin.len() - pos_len, n * n, m = n - 1);
        std::fs::write(dir.join("big.gltf"), json).unwrap();
        let ((v, i), _, err) = asset_or_fallback(Some(&dir.join("big.gltf")), 8);
        assert!(err.is_none(), "{err:?}");
        assert_eq!(v.len(), 90_000);
        assert_eq!(i.len(), count);
        assert!(i.iter().copied().max().unwrap() > u16::MAX as u32);
        std::fs::remove_dir_all(dir).ok();
    }
    #[test]
    fn embedded_maps_become_the_asset_layer_with_factors_baked_in() {
        let red = RgbaImage { width: 2, height: 2, pixels: [255u8, 0, 0, 255].repeat(4) };
        let mr = RgbaImage { width: 2, height: 2, pixels: [0u8, 200, 100, 255].repeat(4) };
        let mesh = ImportedMesh { vertices: crate::mesh::cube().0, indices: vec![0, 1, 2], material: Some(0) };
        let mat = ImportedMaterial { base_color: [1.0, 1.0, 1.0, 1.0], metallic: 0.5, roughness: 1.0, normal_scale: 1.0,
            albedo: Some(0), normal: None, metallic_roughness: Some(1) };
        let b = ImportedMeshBundle { meshes: vec![mesh], materials: vec![mat], images: vec![red, mr] };
        let l = asset_layer(&b, 4);
        assert_eq!(&l.albedo[..4], &[255, 0, 0, 255]);
        assert_eq!(&l.orm[..3], &[255, 200, 50], "AO kept, roughness from map, metallic × factor");
        assert_eq!(&l.normal[..3], &[128, 128, 255], "missing normal map falls back to flat");
        assert_eq!(asset_layer(&ImportedMeshBundle::default(), 4), asset_layer(&ImportedMeshBundle::default(), 4));
    }
    #[test]
    fn loads_real_gltf_and_synthesises_finite_tangents() {
        let dir = std::env::temp_dir().join(format!("sailor-gltf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = load_glb(&write_quad_gltf(&dir)).unwrap();
        let m = &b.meshes[0];
        assert_eq!((m.vertices.len(), m.indices.len()), (4, 6));
        assert!((b.materials[0].roughness - 0.04).abs() < 1e-6, "roughness clamped");
        for v in &m.vertices {
            let n = Vec3::from(v.normal); let t = Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2]);
            assert!((n.length() - 1.0).abs() < 1e-4 && n.z > 0.99);
            assert!(t.is_finite() && (t.length() - 1.0).abs() < 1e-4 && t.x > 0.99 && v.tangent[3].abs() == 1.0);
        }
        std::fs::remove_dir_all(dir).ok();
    }
    #[test]
    fn bad_indices_and_degenerate_normals_are_handled() {
        let mut v = crate::mesh::cube().0;
        assert!(validate(&v, &[0, 1, 9999]).is_err());
        assert!(validate(&v, &[]).is_err());
        v[0].normal = [0.0; 3]; v[0].tangent = [f32::NAN; 4];
        sanitize(&mut v);
        assert_eq!(v[0].normal, [0.0, 1.0, 0.0]);
        assert!(v[0].tangent.iter().all(|f| f.is_finite()));
    }
    #[test]
    fn bone_weights_normalise_to_one() {
        let w = normalize_weights([2.0, 2.0, 0.0, f32::NAN]);
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-6 && w[0] == 0.5);
        assert_eq!(normalize_weights([0.0; 4]), [1.0, 0.0, 0.0, 0.0]);
    }
    #[test]
    fn fallback_textures_have_exact_sizes_and_neutral_values() {
        for t in [fallback_albedo_rgba8(), fallback_normal_rgba8(), fallback_orm_rgba8()] { assert_eq!(t.pixels.len(), (t.width * t.height * 4) as usize); }
        let n = fallback_normal_rgba8().pixels;
        let decoded = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32) / 255.0 * 2.0 - Vec3::ONE;
        assert!(decoded.x.abs() < 0.01 && decoded.y.abs() < 0.01 && (decoded.z - 1.0).abs() < 1e-6);
        assert_eq!(&fallback_orm_rgba8().pixels[..3], &[255, 180, 0]);
    }
    fn tri(material: Option<usize>, x: f32) -> ImportedMesh {
        let v = |p: [f32; 3]| Vertex { pos: p, normal: [0., 0., 1.], uv: [0.; 2], tangent: [1., 0., 0., 1.], joints: [0; 4], weights: [1., 0., 0., 0.] };
        ImportedMesh { vertices: vec![v([x, 0., 0.]), v([x + 1., 0., 0.]), v([x, 1., 0.])], indices: vec![0, 1, 2], material }
    }
    fn mat(c: [f32; 4]) -> ImportedMaterial { ImportedMaterial { base_color: c, metallic: 0.0, roughness: 1.0, normal_scale: 1.0, albedo: None, normal: None, metallic_roughness: None } }
    #[test]
    fn each_material_gets_its_own_submesh_and_texture_layer() {
        let b = ImportedMeshBundle { meshes: vec![tri(Some(1), 0.), tri(Some(0), 2.), tri(Some(1), 4.)],
            materials: vec![mat([1., 0., 0., 1.]), mat([0., 0., 1., 1.])], images: vec![] };
        let a = build_asset(&b, 4);
        assert_eq!(a.layers.len(), crate::material::IMPORTED_SLOTS as usize);
        // Material 1 is used first -> slot 0 (two triangles), material 0 -> slot 1.
        assert_eq!(a.submeshes, vec![AssetSubmesh { start: 0, count: 6, slot: 0 }, AssetSubmesh { start: 6, count: 3, slot: 1 }]);
        assert_eq!(&a.layers[0].albedo[..3], &[0, 0, 255]);
        assert_eq!(&a.layers[1].albedo[..3], &[255, 0, 0]);
        assert_eq!(a.layers[2], neutral_layer(4));
        // Indices still address the right vertices after regrouping.
        assert_eq!(&a.indices[..6], &[0, 1, 2, 6, 7, 8]);
        assert_eq!(&a.indices[6..], &[3, 4, 5]);
    }
    #[test]
    fn materials_beyond_the_slot_budget_share_the_last_slot() {
        let b = ImportedMeshBundle { meshes: (0..6).map(|i| tri(Some(i), i as f32)).collect(), materials: (0..6).map(|_| mat([1.; 4])).collect(), images: vec![] };
        let slots = material_slots(&b, 4);
        assert_eq!(slots.iter().map(|s| s.1).collect::<Vec<_>>(), vec![0, 1, 2, 3, 3, 3]);
        let a = build_asset(&b, 4);
        assert_eq!(a.submeshes.iter().map(|s| s.count).sum::<u32>(), 18);
        assert!(a.submeshes.iter().all(|s| s.slot < 4));
    }
    #[test]
    fn node_transforms_are_baked_into_positions_and_normals() {
        let mut v = tri(None, 0.).vertices;
        bake_transform(&mut v, glam::Mat4::from_translation(Vec3::new(5., 0., 0.)) * glam::Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2));
        assert!((Vec3::from(v[1].pos) - Vec3::new(5., 0., -1.)).length() < 1e-5);
        assert!((Vec3::from(v[0].normal) - Vec3::X).length() < 1e-5);
    }
}
