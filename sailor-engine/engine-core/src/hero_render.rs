//! Hero-character showcase renderer: draws one rigged, textured character at full texture resolution with a studio
//! key/fill/rim rig, soft shadows, pre-integrated skin + dual-lobe specular, cloth sheen, texture micro-normals,
//! baked ambient occlusion, jittered supersampling and an ACES filmic tonemap. Runs on any wgpu adapter (lavapipe here).
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

#[repr(C)] #[derive(Copy, Clone, Pod, Zeroable)]
pub struct HVertex { pub pos: [f32; 3], pub n: [f32; 3], pub uv: [f32; 2], pub skin: f32, pub ao: f32, pub col: [f32; 3], pub mat: f32 }

#[repr(C)] #[derive(Copy, Clone, Pod, Zeroable)]
struct U { vp: [[f32; 4]; 4], eye: [f32; 4], lvp: [[[f32; 4]; 4]; 3], ldir: [[f32; 4]; 3], lcol: [[f32; 4]; 3], p: [f32; 4], r: [f32; 4] }

pub struct HeroMesh { pub verts: Vec<HVertex>, pub idx: Vec<u32>, pub shadow_count: u32, pub glass: Vec<u32>, pub texture: image::RgbaImage, pub skin_maps: Option<(image::RgbaImage, image::RgbaImage)>, pub eye_map: Option<image::RgbaImage>, pub hair_map: Option<image::RgbaImage>, pub mat_map: Option<image::RgbaImage>, pub body_maps: Option<(image::RgbaImage, image::RgbaImage)>, pub fabrics: Option<crate::fabrics::FabricLib> }

/// Area-weighted normals accumulated across UV-seam duplicates so seams don't show as lighting creases.
pub fn welded_normals(pos: &[Vec3], idx: &[u32]) -> Vec<Vec3> {
    let q = |p: Vec3| ((p.x * 20000.0).round() as i64, (p.y * 20000.0).round() as i64, (p.z * 20000.0).round() as i64);
    let mut weld: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let rep: Vec<usize> = pos.iter().enumerate().map(|(i, p)| *weld.entry(q(*p)).or_insert(i)).collect();
    let mut n = vec![Vec3::ZERO; pos.len()];
    for t in idx.chunks(3) {
        let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let f = (b - a).cross(c - a); for &i in t { n[rep[i as usize]] += f; }
    }
    (0..pos.len()).map(|i| n[rep[i]].normalize_or(Vec3::Y)).collect()
}

/// Ambient occlusion per vertex: voxelise the surface, then march cosine-distributed hemisphere rays through the grid.
pub fn vertex_ao(pos: &[Vec3], nrm: &[Vec3], idx: &[u32], res: usize, rays: usize, reach: f32) -> Vec<f32> {
    let lo = pos.iter().fold(Vec3::splat(f32::MAX), |a, p| a.min(*p)) - Vec3::splat(reach * 0.1);
    let hi = pos.iter().fold(Vec3::splat(f32::MIN), |a, p| a.max(*p)) + Vec3::splat(reach * 0.1);
    let cell = (hi - lo).max_element() / res as f32;
    let dims = (((hi - lo) / cell).ceil() + Vec3::ONE).as_uvec3();
    let (dx, dy, dz) = (dims.x as usize, dims.y as usize, dims.z as usize);
    let mut occ = vec![false; dx * dy * dz];
    let at = |p: Vec3| -> Option<usize> { let c = ((p - lo) / cell).floor(); if c.min_element() < 0.0 { return None; }
        let (x, y, z) = (c.x as usize, c.y as usize, c.z as usize); if x >= dx || y >= dy || z >= dz { None } else { Some((z * dy + y) * dx + x) } };
    for t in idx.chunks(3) {
        let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let n = (((b - a).length().max((c - a).length()).max((c - b).length())) / (cell * 0.5)).ceil().max(1.0) as usize;
        for i in 0..=n { for j in 0..=(n - i) { let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            if let Some(k) = at(a + (b - a) * u + (c - a) * v) { occ[k] = true; } } }
    }
    // fixed cosine-weighted directions around +Z, rotated into each vertex frame
    let dirs: Vec<Vec3> = (0..rays).map(|i| { let u1 = (i as f32 + 0.5) / rays as f32; let u2 = (i as f32 * 0.618034).fract();
        let r = u1.sqrt(); let phi = u2 * std::f32::consts::TAU; Vec3::new(r * phi.cos(), r * phi.sin(), (1.0 - u1).sqrt()) }).collect();
    let steps = (reach / cell).ceil() as usize;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let chunk = pos.len().div_ceil(threads);
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|t| { let (occ, dirs, at) = (&occ, &dirs, &at); s.spawn(move || {
            let r0 = t * chunk; let r1 = ((t + 1) * chunk).min(pos.len());
            (r0..r1).map(|i| {
                let n = nrm[i]; let (tx, ty) = n.any_orthonormal_pair(); let o = pos[i] + n * cell * 1.8;
                let mut vis = 0.0;
                for d in dirs.iter() { let w = tx * d.x + ty * d.y + n * d.z; let mut hit = 1.0;
                    for k in 1..=steps { let p = o + w * (k as f32 * cell);
                        if let Some(c) = at(p) { if occ[c] { hit = (k as f32 / steps as f32).powf(0.6); break; } } else { break; } }
                    vis += hit; }
                vis / dirs.len() as f32
            }).collect::<Vec<f32>>() }) }).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// Per-vertex weight on bones whose surface can be bare skin (head, neck, hands, fingers, forearms).
pub fn skin_region(bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]]) -> Vec<f32> {
    let bare: Vec<f32> = bones.iter().map(|b| { let n = b.name.to_lowercase();
        if ["head", "neck", "jaw", "eye", "hand", "index", "middle", "ring", "pinky", "thumb", "lowerarm", "forearm"].iter().any(|k| n.contains(k)) { 1.0 } else { 0.0 } }).collect();
    skin.iter().map(|s| s.iter().map(|(j, w)| bare.get(*j as usize).copied().unwrap_or(0.0) * w).sum::<f32>().clamp(0.0, 1.0)).collect()
}

/// Feet on y=0, centred on x/z, real-world height in metres.
pub fn to_studio(pos: &[Vec3], height: f32) -> Vec<Vec3> {
    let lo = pos.iter().fold(Vec3::splat(f32::MAX), |a, p| a.min(*p)); let hi = pos.iter().fold(Vec3::splat(f32::MIN), |a, p| a.max(*p));
    let s = height / (hi.y - lo.y); let c = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
    pos.iter().map(|p| (*p - c) * s).collect()
}

pub fn build_mesh(pos: &[Vec3], uv: &[[f32; 2]], idx: &[u32], region: &[f32], texture: image::RgbaImage) -> HeroMesh {
    build_mesh_ex(pos, uv, idx, region, &vec![0.0; pos.len()], &vec![[1.0; 3]; pos.len()], texture)
}

/// `mats` per vertex (head_swap::mat ids); triangles made only of cornea vertices go to the glass pass and never occlude AO.
pub fn build_mesh_ex(pos: &[Vec3], uv: &[[f32; 2]], idx: &[u32], region: &[f32], mats: &[f32], cols: &[[f32; 3]], texture: image::RgbaImage) -> HeroMesh {
    let (mut opaque, mut glass, mut occl, mut hair) = (vec![], vec![], vec![], vec![]);
    for t in idx.chunks(3) {
        let m = mats[t[0] as usize];
        if m == 6.0 { glass.extend_from_slice(t); } else if m == 8.0 { hair.extend_from_slice(t); } else { opaque.extend_from_slice(t); if m != 5.0 { occl.extend_from_slice(t); } }
    }
    let n = welded_normals(pos, idx);
    let t0 = std::time::Instant::now();
    let ao = vertex_ao(pos, &n, &occl, 320, 64, 0.35);
    eprintln!("hero: ambient occlusion for {} vertices in {:.1}s", pos.len(), t0.elapsed().as_secs_f32());
    let verts = (0..pos.len()).map(|i| HVertex { pos: pos[i].into(), n: n[i].into(), uv: uv[i], skin: region[i], ao: ao[i], col: cols[i], mat: mats[i] }).collect();
    let shadow_count = opaque.len() as u32; opaque.extend_from_slice(&hair);
    HeroMesh { verts, idx: opaque, shadow_count, glass, texture, skin_maps: None, eye_map: None, hair_map: None, mat_map: None, body_maps: None, fabrics: None }
}

pub struct Shot { pub name: String, pub eye: Vec3, pub target: Vec3, pub fov_deg: f32, pub w: u32, pub h: u32 }

fn mips(img: &image::RgbaImage) -> Vec<image::RgbaImage> {
    let mut out = vec![img.clone()];
    while out.last().unwrap().width() > 1 || out.last().unwrap().height() > 1 {
        let l = out.last().unwrap(); let (w, h) = ((l.width() / 2).max(1), (l.height() / 2).max(1));
        out.push(image::imageops::resize(l, w, h, image::imageops::FilterType::Triangle));
    }
    out
}
fn halton(mut i: u32, b: u32) -> f32 { let (mut f, mut r) = (1.0f32, 0.0f32); while i > 0 { f /= b as f32; r += f * (i % b) as f32; i /= b; } r }

/// Render every shot of the mesh; returns the PNG paths written.
pub fn render(mesh: &HeroMesh, shots: &[Shot], samples: u32, out_dir: &str) -> Result<Vec<String>, String> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok_or("no graphics adapter")?;
    let mut limits = wgpu::Limits::downlevel_defaults(); limits.max_texture_dimension_2d = 8192; limits.max_buffer_size = 1 << 30;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: None, required_features: wgpu::Features::empty(),
        required_limits: limits, memory_hints: Default::default() }, None)).map_err(|e| e.to_string())?;
    eprintln!("hero: rendering on {}", adapter.get_info().name);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hero"), source: wgpu::ShaderSource::Wgsl(include_str!("hero_render.wgsl").into()) });
    let post = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("hero post"), source: wgpu::ShaderSource::Wgsl(POST.into()) });

    // geometry: character + floor disc (skin = -1 marks the floor)
    let mut verts = mesh.verts.clone(); let mut idx = mesh.idx.clone(); let glass_start = idx.len() as u32;
    let base = verts.len() as u32; let seg = 96; let rad = 8.0f32;
    verts.push(HVertex { pos: [0.0, 0.0, 0.0], n: [0.0, 1.0, 0.0], uv: [0.0, 0.0], skin: -1.0, ao: 1.0, col: [1.0; 3], mat: -1.0 });
    for k in 0..seg { let a = k as f32 / seg as f32 * std::f32::consts::TAU; verts.push(HVertex { pos: [rad * a.cos(), 0.0, rad * a.sin()], n: [0.0, 1.0, 0.0], uv: [0.0, 0.0], skin: -1.0, ao: 1.0, col: [1.0; 3], mat: -1.0 }); }
    for k in 0..seg as u32 { idx.extend([base, base + 1 + (k + 1) % seg as u32, base + 1 + k]); }
    let char_tris = mesh.idx.len() as u32;
    let opaque_count = idx.len() as u32; idx.extend_from_slice(&mesh.glass); let _ = glass_start;
    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("hero verts"), contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("hero idx"), contents: bytemuck::cast_slice(&idx), usage: wgpu::BufferUsages::INDEX });

    // full-resolution mipmapped textures
    let upload = |img: &image::RgbaImage, fmt: wgpu::TextureFormat| {
        let levels = mips(img);
        let tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("hero texture"), size: wgpu::Extent3d { width: img.width(), height: img.height(), depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: fmt,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
        for (m, l) in levels.iter().enumerate() {
            queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: m as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, l.as_raw(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * l.width()), rows_per_image: Some(l.height()) },
                wgpu::Extent3d { width: l.width(), height: l.height(), depth_or_array_layers: 1 });
        }
        tex.create_view(&Default::default())
    };
    let tv = upload(&mesh.texture, wgpu::TextureFormat::Rgba8UnormSrgb);
    let flat = image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128, 128, 255]));
    let (sa, sd) = match &mesh.skin_maps { Some((a, d)) => (upload(a, wgpu::TextureFormat::Rgba8UnormSrgb), upload(d, wgpu::TextureFormat::Rgba8Unorm)),
        None => (upload(&flat, wgpu::TextureFormat::Rgba8UnormSrgb), upload(&flat, wgpu::TextureFormat::Rgba8Unorm)) };
    let opt = |m: &Option<image::RgbaImage>, f: wgpu::TextureFormat| upload(m.as_ref().unwrap_or(&flat), f);
    let (ba, bd) = match &mesh.body_maps { Some((a, d)) => (upload(a, wgpu::TextureFormat::Rgba8UnormSrgb), upload(d, wgpu::TextureFormat::Rgba8Unorm)),
        None => (upload(&flat, wgpu::TextureFormat::Rgba8UnormSrgb), upload(&flat, wgpu::TextureFormat::Rgba8Unorm)) };
    let (ev, hv_, mv) = (opt(&mesh.eye_map, wgpu::TextureFormat::Rgba8UnormSrgb), opt(&mesh.hair_map, wgpu::TextureFormat::Rgba8UnormSrgb), opt(&mesh.mat_map, wgpu::TextureFormat::Rgba8Unorm));
    // fabric library as 2D-array textures (colour = sRGB tint/print, nr = normal xy + roughness + tile size); one flat layer when absent
    let upload_array = |imgs: &[&image::RgbaImage], fmt: wgpu::TextureFormat| {
        let n = imgs.len() as u32; let (w, h) = (imgs[0].width(), imgs[0].height());
        let levels: Vec<Vec<image::RgbaImage>> = imgs.iter().map(|i| mips(i)).collect(); let nm = levels[0].len() as u32;
        let tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("fabric array"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: n },
            mip_level_count: nm, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: fmt, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
        for (li, lv) in levels.iter().enumerate() { for (m, l) in lv.iter().enumerate() {
            queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: m as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: li as u32 }, aspect: wgpu::TextureAspect::All }, l.as_raw(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * l.width()), rows_per_image: Some(l.height()) }, wgpu::Extent3d { width: l.width(), height: l.height(), depth_or_array_layers: 1 }); } }
        tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    };
    let (fc, fnr) = match &mesh.fabrics {
        Some(f) if !f.color.is_empty() => (upload_array(&f.color.iter().collect::<Vec<_>>(), wgpu::TextureFormat::Rgba8UnormSrgb), upload_array(&f.nr.iter().collect::<Vec<_>>(), wgpu::TextureFormat::Rgba8Unorm)),
        _ => (upload_array(&[&flat], wgpu::TextureFormat::Rgba8UnormSrgb), upload_array(&[&flat], wgpu::TextureFormat::Rgba8Unorm)) };
    let fsamp = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::FilterMode::Linear,
        anisotropy_clamp: 16, address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, ..Default::default() });
    let samp = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::FilterMode::Linear,
        anisotropy_clamp: 16, address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, ..Default::default() });

    // studio lights: (direction towards the light, colour * intensity)
    let lights = [(Vec3::new(-0.62, 0.72, 0.78), Vec3::new(1.0, 0.91, 0.80) * 3.1), (Vec3::new(0.85, 0.25, 0.55), Vec3::new(0.72, 0.83, 1.0) * 0.55),
                  (Vec3::new(0.55, 0.62, -0.85), Vec3::new(0.92, 0.96, 1.0) * 2.6)];
    let focus = Vec3::new(0.0, 0.9, 0.0);
    let lvp: Vec<Mat4> = lights.iter().map(|(d, _)| { let d = d.normalize(); let up = if d.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
        Mat4::orthographic_rh(-1.25, 1.25, -1.25, 1.25, 0.1, 8.0) * Mat4::look_at_rh(focus + d * 4.0, focus, up) }).collect();

    // shadow maps
    const SM: u32 = 2048;
    let smap = device.create_texture(&wgpu::TextureDescriptor { label: Some("hero shadows"), size: wgpu::Extent3d { width: SM, height: SM, depth_or_array_layers: 3 }, mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Depth32Float, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
    let sm_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }] });
    let pos_layout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<HVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3] };
    let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("hero shadow"),
        layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&sm_layout], push_constant_ranges: &[] })),
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_shadow"), compilation_options: Default::default(), buffers: &[pos_layout] }, fragment: None,
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(),
            bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 } }), multisample: Default::default(), multiview: None, cache: None });
    {
        let mut enc = device.create_command_encoder(&Default::default());
        for (l, m) in lvp.iter().enumerate() {
            let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&m.to_cols_array()), usage: wgpu::BufferUsages::UNIFORM });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &sm_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }] });
            let view = smap.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: l as u32, array_layer_count: Some(1), ..Default::default() });
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                timestamp_writes: None, occlusion_query_set: None });
            rp.set_pipeline(&shadow_pipe); rp.set_bind_group(0, &bg, &[]); rp.set_vertex_buffer(0, vb.slice(..)); rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..mesh.shadow_count.min(char_tris), 0, 0..1);
        }
        queue.submit([enc.finish()]);
    }
    let smap_view = smap.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    let ssamp = device.create_sampler(&wgpu::SamplerDescriptor { compare: Some(wgpu::CompareFunction::LessEqual), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });

    // main pipelines
    let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("hero uniforms"), size: std::mem::size_of::<U>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let main_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
        wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 4, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison), count: None },
        wgpu::BindGroupLayoutEntry { binding: 5, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 6, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 7, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 8, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 9, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 10, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 11, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 12, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 13, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 14, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
    ] });
    let main_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &main_layout, entries: &[
        wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&tv) },
        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&samp) }, wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&smap_view) },
        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&ssamp) },
        wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&sa) }, wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&sd) },
        wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&ev) }, wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&hv_) }, wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&mv) },
        wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&ba) }, wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&bd) },
        wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&fc) }, wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(&fnr) }, wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::Sampler(&fsamp) } ] });
    let main_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&main_layout], push_constant_ranges: &[] });
    let hdr_fmt = wgpu::TextureFormat::Rgba16Float;
    let vlayout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<HVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32, 4 => Float32, 5 => Float32x3, 6 => Float32] };
    let main_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("hero main"), layout: Some(&main_pl),
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[vlayout] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(hdr_fmt.into())] }),
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
        multisample: Default::default(), multiview: None, cache: None });
    let bg_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("hero backdrop"), layout: Some(&main_pl),
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_bg"), compilation_options: Default::default(), targets: &[Some(hdr_fmt.into())] }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: false, depth_compare: wgpu::CompareFunction::Always, stencil: Default::default(), bias: Default::default() }),
        multisample: Default::default(), multiview: None, cache: None });
    let glass_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("hero glass"), layout: Some(&main_pl),
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<HVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32, 4 => Float32, 5 => Float32x3, 6 => Float32] }] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_glass"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: hdr_fmt,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }),
        primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: false, depth_compare: wgpu::CompareFunction::LessEqual, stencil: Default::default(), bias: Default::default() }),
        multisample: Default::default(), multiview: None, cache: None });
    let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
        wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None } ] });
    let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&tex_layout], push_constant_ranges: &[] });
    let accum_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("hero accumulate"), layout: Some(&post_pl),
        vertex: wgpu::VertexState { module: &post, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &post, entry_point: Some("accum"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: hdr_fmt,
            blend: Some(wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add }, alpha: wgpu::BlendComponent::REPLACE }),
            write_mask: wgpu::ColorWrites::ALL })] }),
        primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None });
    let ldr_fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    let tone_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("hero tonemap"), layout: Some(&post_pl),
        vertex: wgpu::VertexState { module: &post, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &post, entry_point: Some("tonemap"), compilation_options: Default::default(), targets: &[Some(ldr_fmt.into())] }),
        primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None });

    let mut written = vec![];
    for shot in shots {
        let (w, h) = (shot.w, shot.h);
        let mk = |fmt: wgpu::TextureFormat, usage: wgpu::TextureUsages| device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: fmt, usage, view_formats: &[] });
        let hdr = mk(hdr_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let acc = mk(hdr_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let ldr = mk(ldr_fmt, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let depth = mk(wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let (hv, av, lv, dv) = (hdr.create_view(&Default::default()), acc.create_view(&Default::default()), ldr.create_view(&Default::default()), depth.create_view(&Default::default()));
        let post_u = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bg_hdr = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &tex_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&hv) }, wgpu::BindGroupEntry { binding: 1, resource: post_u.as_entire_binding() }] });
        let bg_acc = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &tex_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&av) }, wgpu::BindGroupEntry { binding: 1, resource: post_u.as_entire_binding() }] });
        let proj = Mat4::perspective_rh(shot.fov_deg.to_radians(), w as f32 / h as f32, 0.05, 50.0);
        let vp = proj * Mat4::look_at_rh(shot.eye, shot.target, Vec3::Y);
        let t0 = std::time::Instant::now();
        for s in 0..samples {
            let (jx, jy) = if samples > 1 { ((halton(s + 1, 2) - 0.5) * 2.0 / w as f32, (halton(s + 1, 3) - 0.5) * 2.0 / h as f32) } else { (0.0, 0.0) };
            let mut u = U { vp: vp.to_cols_array_2d(), eye: shot.eye.extend(1.0).into(), lvp: [[[0.0; 4]; 4]; 3], ldir: [[0.0; 4]; 3], lcol: [[0.0; 4]; 3],
                p: [jx, jy, 0.0, 0.0], r: [w as f32, h as f32, 1.0, s as f32] };
            for (i, (d, c)) in lights.iter().enumerate() { u.lvp[i] = lvp[i].to_cols_array_2d(); u.ldir[i] = d.normalize().extend(0.0).into(); u.lcol[i] = c.extend(1.0).into(); }
            queue.write_buffer(&ubuf, 0, bytemuck::bytes_of(&u));
            queue.write_buffer(&post_u, 0, bytemuck::cast_slice(&[1.0 / samples as f32, 1.0, s as f32, 0.0]));
            let mut enc = device.create_command_encoder(&Default::default());
            { let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &hv, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &dv, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                timestamp_writes: None, occlusion_query_set: None });
              rp.set_bind_group(0, &main_bg, &[]);
              rp.set_pipeline(&bg_pipe); rp.draw(0..3, 0..1);
              rp.set_pipeline(&main_pipe); rp.set_vertex_buffer(0, vb.slice(..)); rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
              rp.draw_indexed(0..opaque_count, 0, 0..1);
              if idx.len() as u32 > opaque_count { rp.set_pipeline(&glass_pipe); rp.draw_indexed(opaque_count..idx.len() as u32, 0, 0..1); } }
            { let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &av, resolve_target: None, ops: wgpu::Operations { load: if s == 0 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None });
              rp.set_pipeline(&accum_pipe); rp.set_bind_group(0, &bg_hdr, &[]); rp.draw(0..3, 0..1); }
            queue.submit([enc.finish()]);
        }
        let row = (4 * w).div_ceil(256) * 256;
        let rb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = device.create_command_encoder(&Default::default());
        { let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &lv, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None });
          rp.set_pipeline(&tone_pipe); rp.set_bind_group(0, &bg_acc, &[]); rp.draw(0..3, 0..1); }
        enc.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo { texture: &ldr, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &rb, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        queue.submit([enc.finish()]);
        let slice = rb.slice(..); slice.map_async(wgpu::MapMode::Read, |_| {}); device.poll(wgpu::Maintain::Wait);
        let data = slice.get_mapped_range();
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h { px.extend_from_slice(&data[(y * row) as usize..(y * row + 4 * w) as usize]); }
        drop(data); rb.unmap();
        let path = format!("{out_dir}/{}.png", shot.name);
        image::RgbaImage::from_raw(w, h, px).ok_or("readback size")?.save(&path).map_err(|e| e.to_string())?;
        eprintln!("hero: {} {}x{} x{} samples in {:.1}s", shot.name, w, h, samples, t0.elapsed().as_secs_f32());
        written.push(path);
    }
    Ok(written)
}

const POST: &str = r#"
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<uniform> k: vec4<f32>;   // sample weight, exposure, sample index, unused
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn accum(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureLoad(src, vec2<i32>(p.xy), 0).rgb * k.x, 1.0);
}
fn rrt_odt(v: vec3<f32>) -> vec3<f32> { let a = v * (v + 0.0245786) - 0.000090537; let b = v * (0.983729 * v + 0.4329510) + 0.238081; return a / b; }
fn aces(c: vec3<f32>) -> vec3<f32> {
    let i = mat3x3<f32>(vec3<f32>(0.59719, 0.07600, 0.02840), vec3<f32>(0.35458, 0.90834, 0.13383), vec3<f32>(0.04823, 0.01566, 0.83777));
    let o = mat3x3<f32>(vec3<f32>(1.60475, -0.10208, -0.00327), vec3<f32>(-0.53108, 1.10813, -0.07276), vec3<f32>(-0.07367, -0.00605, 1.07602));
    return clamp(o * rrt_odt(i * c), vec3<f32>(0.0), vec3<f32>(1.0));
}
@fragment fn tonemap(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src));
    var c = textureLoad(src, vec2<i32>(p.xy), 0).rgb * k.y * 1.45;
    // soft bloom from a sparse ring gather of bright neighbours
    var glow = vec3<f32>(0.0);
    for (var r = 1; r <= 3; r++) { for (var a = 0; a < 8; a++) {
        let ang = f32(a) * 0.785398 + f32(r) * 0.4; let o = vec2<f32>(cos(ang), sin(ang)) * f32(r) * 6.0;
        let q = clamp(vec2<i32>(p.xy + o), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
        glow += clamp(textureLoad(src, q, 0).rgb * 1.45 - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(0.6)); // capped: bright white cloth must not leave a fog halo
    } }
    c += glow / 24.0 * 0.22;
    let q = p.xy / dims - vec2<f32>(0.5);
    c *= 1.0 - 0.35 * dot(q, q) * 1.6;
    var o = aces(c);
    let g = fract(sin(dot(p.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
    o += vec3<f32>(g * 0.012);
    return vec4<f32>(o, 1.0);
}
"#;
