//! Instanced GPU skinning, procedural PBR maps/environment, directional PCF shadows and HDR/ACES.
use crate::{camera::Camera, sim::DrawItem, hud::HudVertex, material::{self, MATERIALS}, mesh::{self, Vertex}};
use glam::{Mat4, Vec3};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const SKY: [f32; 4] = [0.55, 0.75, 0.95, 1.0];
const SHADOW_SIZE: u32 = 2048;
/// Direction the sunlight travels; shared by lighting, the sky pass and the reflection map.
pub const SUN_DIR: Vec3 = Vec3::new(-0.4, -1.0, -0.3);
const ENV_SIZE: u32 = 32;
const ENV_MIPS: u32 = 6;
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct InstanceRaw {
    model: [[f32; 4]; 4], normal: [[f32; 4]; 3], color: [f32; 4], params: [f32; 4], skin_info: [u32; 2],
}
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4], light_proj: [[f32; 4]; 4], sun_dir: [f32; 4], sun_color: [f32; 4],
    ambient: [f32; 4], sky: [f32; 4], eye: [f32; 4],
    light_count: [f32; 4], lights: [GpuLight; MAX_LIGHTS],
    /// x = forest-floor look 0..1 (mossy ground, leaf litter, dappled light), yzw reserved.
    look: [f32; 4],
    /// Ground override: rgb (linear) + roughness; `ground2` = patch rgb + 1 when active (0 = the normal terrain splat).
    ground: [f32; 4], ground2: [f32; 4],
    /// Flat-built places (roads, squares, house footprints) where no grass may grow: x, z, half x, half z; `look.z` of them are used.
    paved: [[f32; 4]; MAX_PAVED],
}
#[repr(C)]
#[derive(Copy, Clone, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuLight { pos_radius: [f32; 4], color_intensity: [f32; 4], dir_cone: [f32; 4] }
use crate::lighting::{LocalLight, MAX_LIGHTS};
/// Per-instance surface flags in `skin_info.y`: low byte = clearcoat strength (0..255), bit 8 = foliage rim/backscatter.
/// Bit 9 of `skin_info.y`: the instance's palette holds dual quaternions (col0 real, col1 dual), not matrices.
pub const DQS_FLAG: u32 = 512;
/// Bit 10: the instance is the sculpted humanoid; its uv.x carries body regions (skin, shirt, trousers, shoes) for the shader.
pub const HUMANOID_FLAG: u32 = 1024; pub const HUMANOID_MESH: u32 = 3;
/// Rigs skin with dual quaternions by default; `SAILOR_SKINNING=linear` falls back to linear blend.
fn dqs_enabled() -> bool { crate::envx::var("SAILOR_SKINNING").as_deref() != Ok("linear") }
/// Seed of the generated creature uploaded as mesh_gen::CREATURE_MESH.
pub const INSPECT_CREATURE_SEED: u32 = 3;
pub fn surface_flags(mesh_id: u32, material_id: u32) -> u32 {
    let coat = match material_id { 2 => 20, 4 => 255, _ => 0 };
    coat | if mesh_id == crate::terrain::CANOPY_MESH || material_id == material::GRASS_MATERIAL { 256 } else { 0 } | if mesh_id == HUMANOID_MESH || mesh_id == crate::character::CORNEA_MESH || crate::actor::is_actor_mesh(mesh_id) || crate::gamecloth::is_cloth_mesh(mesh_id) { HUMANOID_FLAG } else { 0 }
}
fn gpu_lights(lights: &[LocalLight]) -> ([f32; 4], [GpuLight; MAX_LIGHTS]) {
    let mut out = [GpuLight::default(); MAX_LIGHTS]; let n = lights.len().min(MAX_LIGHTS);
    for (o, l) in out.iter_mut().zip(lights) {
        *o = GpuLight { pos_radius: l.pos.extend(l.radius).into(), color_intensity: l.color.extend(l.intensity).into(), dir_cone: l.dir.extend(l.cone_cos).into() };
    }
    ([n as f32, 0.0, 0.0, 0.0], out)
}
#[repr(C)] #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PostGlobals { pub inv_view_proj: [[f32; 4]; 4], pub view_proj: [[f32; 4]; 4], pub sun_dir: [f32; 4], pub eye: [f32; 4], pub ao: [f32; 4], pub transport: [f32; 4], pub prev_view_proj: [[f32; 4]; 4], pub lens: [f32; 4] }
/// SSAO settings: [radius m, strength, samples, 0]. SAILOR_SSAO=0 turns it off, =low uses 6 samples (fast software renders).
/// SAILOR_BACKDROP selects the cinematic portrait set (forest backdrop, back-lit sun) used by character close-ups.
pub fn portrait_set() -> bool { crate::envx::var("SAILOR_BACKDROP").is_ok() }
pub const PORTRAIT_SUN: [f32; 3] = [3.4, 2.75, 1.9];
/// Sun travel direction for the portrait set: from behind the subject, high and to the camera's left.
pub fn portrait_sun(eye: Vec3, target: Vec3) -> Vec3 {
    let back = (eye - target).normalize_or(Vec3::Z); let left = back.cross(Vec3::Y).normalize_or(Vec3::X);
    (back * 0.55 - Vec3::Y * 0.8 - left * 0.5).normalize()
}
/// Streamed LOD terrain is on by default; SAILOR_TERRAIN_LOD=0 restores the fixed 180 m patch.
/// Everything the CPU builds for one terrain tile; produced on worker threads.
pub struct BuiltTile { key: crate::terrain_lod::TileKey, tile: (Vec<Vertex>, Vec<u32>), grass: Option<(Vec<Vertex>, Vec<u32>)>, plants: Vec<crate::terrain::Plant> }
fn build_tile(key: crate::terrain_lod::TileKey) -> BuiltTile {
    BuiltTile { key, tile: crate::terrain_lod::tile_mesh(key), grass: if grass_gpu_enabled() { None } else { crate::vegetation::grass_mesh(key) }, plants: if WILD.load(std::sync::atomic::Ordering::Relaxed) { if crate::terrain::is_open() { crate::vegetation::open_plants(key) } else { crate::vegetation::plants(key) } } else { vec![] } }
}
fn spawn_tile_workers() -> (std::sync::mpsc::Sender<crate::terrain_lod::TileKey>, std::sync::mpsc::Receiver<BuiltTile>) {
    let (req_tx, req_rx) = std::sync::mpsc::channel(); let (done_tx, done_rx) = std::sync::mpsc::channel();
    let req_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
    #[cfg(target_arch = "wasm32")] { std::mem::forget(req_rx); std::mem::forget(done_tx); return (req_tx, done_rx); }
    #[cfg(not(target_arch = "wasm32"))]
    for _ in 0..2 { let (rx, tx) = (req_rx.clone(), done_tx.clone());
        std::thread::spawn(move || loop { let k = match rx.lock().unwrap().recv() { Ok(k) => k, Err(_) => break }; if tx.send(build_tile(k)).is_err() { break; } }); }
    (req_tx, done_rx)
}
/// 0 = low (phones: no light shafts, 6-step clouds, no AA/bounce), 1 = medium, 2 = high (default). SAILOR_QUALITY=low|medium|high.
/// Internal render resolution as a fraction of the output (SAILOR_RENDER_SCALE 0.4..1; the low tier defaults to 0.67 for phones).
pub fn render_scale() -> f32 { crate::envx::var("SAILOR_RENDER_SCALE").ok().and_then(|s| s.parse::<f32>().ok()).map(|v| v.clamp(0.4, 1.0)).unwrap_or(if quality_tier() == 0 { 0.67 } else { 1.0 }) }
pub fn scaled_size(w: u32, h: u32) -> (u32, u32) { let s = render_scale(); (((w as f32 * s).round() as u32).max(1), ((h as f32 * s).round() as u32).max(1)) }
pub fn quality_tier() -> u32 { match crate::envx::var("SAILOR_QUALITY").as_deref() { Ok("low") => 0, Ok("medium") => 1, _ => 2 } }
pub const GRASS_MAX_TILES: usize = 128; const GRASS_STRIDE: u32 = 49152;
/// GPU-generated grass (millions of blades, no vertex data) is the default; SAILOR_GRASS_GPU=0 falls back to baked per-tile meshes.
pub fn grass_gpu_enabled() -> bool { crate::envx::var("SAILOR_GRASS_GPU").as_deref() != Ok("0") }
/// Blades per tile on the GPU path: dense under the player, thinner and larger with distance; the quality tier scales it.
pub fn gpu_blades(level: u8, tier: u32) -> f32 {
    let per_m2 = match level { 0 => 48.0, 1 => 12.0, 2 => 3.0, _ => 0.0 }; let size = crate::terrain_lod::BASE_SIZE * (1u32 << level) as f32;
    (per_m2 * size * size * [0.2, 0.5, 1.0][tier.min(2) as usize]).min(GRASS_STRIDE as f32)
}
pub fn terrain_lod_enabled() -> bool { crate::envx::var("SAILOR_TERRAIN_LOD").as_deref() != Ok("0") }
pub fn grass_enabled() -> bool { crate::envx::var("SAILOR_GRASS").as_deref() != Ok("0") }
pub fn ao_settings() -> [f32; 4] {
    match crate::envx::var("SAILOR_SSAO").as_deref() { Ok("0") => [0.6, 0.0, 0.0, 0.0], Ok("low") => [0.6, 1.1, 6.0, 0.0], _ => [0.6, 1.1, crate::lighting::AO_SAMPLES as f32, 0.0] }
}
/// CPU mirror of tonemap.wgsl `sky()`: linear HDR radiance of the physical atmosphere (crate::atmosphere) for a view direction.
pub fn sky_radiance(dir: Vec3, sun_dir: Vec3) -> Vec3 { let c = crate::atmosphere::radiance(dir, -sun_dir); let k = crate::environment::weather().2; if k <= 0.0 { return c; } let l = crate::atmosphere::radiance(Vec3::Y, -sun_dir).dot(Vec3::new(0.2126, 0.7152, 0.0722)); c.lerp(Vec3::new(0.93, 0.98, 1.06) * l * (0.95 + 0.75 * dir.normalize_or_zero().y.clamp(-0.3, 1.0)), k) }
/// `subs`: index ranges with an optional array-layer override (multi-material imported assets).
static MODELS: std::sync::Mutex<Vec<(Vec<Vertex>, Vec<u32>)>> = std::sync::Mutex::new(Vec::new());
/// Registers the project's shape recipes; call before the renderer is created.
pub fn set_models(m: Vec<(Vec<Vertex>, Vec<u32>)>) { *MODELS.lock().unwrap() = m; }
struct Mesh { /// A person: shadows are drawn from the next simpler version.
    person: bool, /// Has cut-out leaves: its shadow needs the picture's mask.
    cut: bool, vbuf: wgpu::Buffer, ibuf: wgpu::Buffer, subs: Vec<(std::ops::Range<u32>, Option<u32>)>, bound: crate::cull::Bound, lods: Vec<(wgpu::Buffer, Vec<std::ops::Range<u32>>)> }
/// Coarser index sets for static, dense meshes (vertex clustering over the original vertex buffer); two levels, none for small or skinned meshes.
fn build_lods(device: &wgpu::Device, v: &[Vertex], i: &[u32], subs: &[(std::ops::Range<u32>, Option<u32>)], bound: &crate::cull::Bound) -> Vec<(wgpu::Buffer, Vec<std::ops::Range<u32>>)> {
    if i.len() < 3000 || v.iter().any(|x| x.weights[0] < 0.999) || !bound.radius.is_finite() || bound.radius > 1000.0 { return vec![]; }
    let pos: Vec<[f32; 3]> = v.iter().map(|x| x.pos).collect(); let mut out = vec![];
    for div in [12.0f32, 6.0] {
        let cell = (bound.radius / div).max(1e-4); let mut all = vec![]; let mut ranges = vec![]; let mut kept = 0usize;
        for (r, _) in subs { let start = all.len() as u32; let part = crate::cull::cluster_lod(&pos, &i[r.start as usize..r.end as usize], cell); kept += part.len(); all.extend(part); ranges.push(start..all.len() as u32); }
        if kept == 0 || kept * 10 > i.len() * 9 { break; } // no real saving: stop adding levels
        out.push((device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("lod indices"), contents: bytemuck::cast_slice(&all), usage: wgpu::BufferUsages::INDEX }), ranges));
    }
    out
}
/// Draws every (mesh, lod, submesh) run built for a pass.
fn draw_runs<'a>(pass: &mut wgpu::RenderPass<'a>, meshes: &'a [Mesh], runs: &[Vec<Vec<std::ops::Range<u32>>>], cut: Option<bool>) {
    for (m, per_lod) in meshes.iter().zip(runs) {
        if cut.is_some_and(|c| c != m.cut) { continue; }
        if per_lod.iter().all(|l| l.iter().all(|x| x.is_empty())) { continue; }
        pass.set_vertex_buffer(0, m.vbuf.slice(..));
        for (lod, per_sub) in per_lod.iter().enumerate() {
            if per_sub.iter().all(|x| x.is_empty()) { continue; } let lod = if m.person && cut.is_some() { (lod + 1).min(m.lods.len()) } else { lod };
            if lod == 0 { pass.set_index_buffer(m.ibuf.slice(..), wgpu::IndexFormat::Uint32); for ((idx, _), inst) in m.subs.iter().zip(per_sub) { if !inst.is_empty() { pass.draw_indexed(idx.clone(), 0, inst.clone()); } } }
            else { let (ib, subs) = &m.lods[lod - 1]; pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32); for (idx, inst) in subs.iter().zip(per_sub) { if !inst.is_empty() && !idx.is_empty() { pass.draw_indexed(idx.clone(), 0, inst.clone()); } } }
        }
    }
}
pub struct Scene {
    pub device: wgpu::Device, pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline, glass_pipeline: wgpu::RenderPipeline, shadow_pipeline: wgpu::RenderPipeline, shadow_cut: wgpu::RenderPipeline, shadow_cut_bg: wgpu::BindGroup, tone_pipeline: wgpu::RenderPipeline,
    taa_pipeline: wgpu::RenderPipeline, taa_layout: wgpu::BindGroupLayout, taa_buf: wgpu::Buffer, taa_tex: [wgpu::TextureView; 2], taa_bg: [wgpu::BindGroup; 2], taa_tone_bg: [wgpu::BindGroup; 2],
    /// (items submitted, items drawn after culling, items drawn at a coarser LOD) for the last frame.
    pub stats: (usize, usize, usize),
    /// GPU particles: spawn with `scene.vfx.campfire(..)` / `explosion(..)`; the scene simulates and draws them.
    pub vfx: crate::particles::ParticleSystem, vfx_time: f32, vfx_clock: f32, pt_buf: wgpu::Buffer, pt_sim: wgpu::ComputePipeline, pt_sim_bg: wgpu::BindGroup, pt_sim_u: wgpu::Buffer,
    pt_draw: wgpu::RenderPipeline, pt_layout: wgpu::BindGroupLayout, pt_bg: wgpu::BindGroup, pt_u: wgpu::Buffer, cov: wgpu::TextureView,
    gi_pipeline: wgpu::ComputePipeline, gi_bg: wgpu::BindGroup, gi_u: wgpu::Buffer, gi_grid: wgpu::Buffer, gi_origin: Option<(i32, i32)>,
    out_size: (u32, u32), format: wgpu::TextureFormat, low: wgpu::TextureView, up_pipeline: wgpu::RenderPipeline, up_layout: wgpu::BindGroupLayout, up_buf: wgpu::Buffer, up_bg: wgpu::BindGroup,
    pub vp_size: (u32, u32), post_prev_vp: Mat4, taa_flip: usize, taa_prev_vp: Mat4, taa_frame: u32, taa_reset: bool,
    grass_pipeline: wgpu::RenderPipeline, grass_buf: wgpu::Buffer, grass_bg: wgpu::BindGroup, grass_tiles: Vec<[f32; 4]>,
    meshes: Vec<Mesh>, tiles: crate::terrain_lod::TileCache, tile_slots: std::collections::HashMap<crate::terrain_lod::TileKey, usize>, grass_slots: std::collections::HashMap<crate::terrain_lod::TileKey, usize>, tile_plants: std::collections::HashMap<crate::terrain_lod::TileKey, Vec<crate::terrain::Plant>>,
    pending: std::collections::HashSet<crate::terrain_lod::TileKey>, tile_req: std::sync::mpsc::Sender<crate::terrain_lod::TileKey>, tile_done: std::sync::mpsc::Receiver<BuiltTile>, free_slots: Vec<usize>, globals: wgpu::Buffer, bg: wgpu::BindGroup, resources: wgpu::BindGroup,
    skin: wgpu::Buffer, skin_cap: usize, global_layout: wgpu::BindGroupLayout,
    lamp_depth: Vec<wgpu::TextureView>, lamp_globals: Vec<wgpu::Buffer>, lamp_inst: wgpu::Buffer, lamp_cap: usize, lamp_slots: [Option<(Vec3, f32)>; LAMP_SLOTS], lamp_turn: usize,
    inst: wgpu::Buffer, inst_cap: usize, depth: wgpu::TextureView, shadow: Vec<wgpu::TextureView>, cascade_buf: wgpu::Buffer, shadow_globals: Vec<wgpu::Buffer>,
    hdr: wgpu::TextureView, tone_bg: wgpu::BindGroup, tone_layout: wgpu::BindGroupLayout, post: wgpu::Buffer,
    hud_pipeline: wgpu::RenderPipeline, hud_buf: wgpu::Buffer, hud_cap: usize,
    ssao_pipeline: wgpu::RenderPipeline, ssao_layout: wgpu::BindGroupLayout, ssao_bg: wgpu::BindGroup, ao: wgpu::TextureView,
    /// Local point/spot lights for this frame (up to lighting::MAX_LIGHTS); set by the caller.
    pub lights: Vec<LocalLight>,
    transport: crate::subsurface::Transport,
    /// Simulation time in seconds (water waves); set by the caller each frame.
    pub time: f32,
    pub facial_controls: crate::facial_channels::Controls,
    facial_clip: Option<crate::character_face_rig::FacialClip>,
    facial_mesh: crate::character_face_rig::MeshRig,
    facial_glass: crate::character_face_rig::MeshRig,
}
fn hud_buffer(device: &wgpu::Device, cap: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("hud"), size: (cap * std::mem::size_of::<HudVertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}
/// Half-width of the sun shadow box, in metres around the camera focus.
pub const SHADOW_HALF: f32 = 60.0;
/// Sun shadow projection centred on `focus`, snapped to whole shadow texels so edges don't shimmer as the camera moves.
pub fn shadow_frustum(focus: Vec3, sun: Vec3) -> Mat4 {
    let view = Mat4::look_at_rh(-sun * 90.0, Vec3::ZERO, Vec3::Y);
    let texel = 2.0 * SHADOW_HALF / SHADOW_SIZE as f32;
    let c = view.transform_point3(if focus.is_finite() { focus } else { Vec3::ZERO });
    let (x, y) = ((c.x / texel).round() * texel, (c.y / texel).round() * texel);
    Mat4::orthographic_rh(x - SHADOW_HALF, x + SHADOW_HALF, y - SHADOW_HALF, y + SHADOW_HALF, -c.z - 120.0, -c.z + 120.0) * view
}

pub const CASCADES: usize = 3;
/// Lamps and fires that cast shadows at once, and the size of each of their six pictures.
pub const LAMP_SLOTS: usize = 4; const LAMP_SIZE: u32 = 512; const LAMP_ZOOM: f32 = 0.94896;
/// What a lamp at `at` sees in its six directions: +X, -X, +Y, -Y, +Z, -Z (mirrors `lamp_shadow` in shader.wgsl).
pub fn lamp_faces(at: Vec3, near: f32, reach: f32) -> [Mat4; 6] { let p = Mat4::perspective_rh(2.0 * (1.0 / LAMP_ZOOM).atan(), 1.0, near, reach); [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z].map(|f| p * Mat4::look_to_rh(at, f, if f.y != 0.0 { Vec3::Z } else { Vec3::Y })) }
/// Its own housing (lantern glass, logs) must not put the light out.
pub fn lamp_near(reach: f32) -> f32 { (reach * 0.022).clamp(0.07, 0.42) }
/// World-space GI probe grid: dimensions and spacing in metres (centred on the camera, y from GI_Y0).
pub const GI_DIMS: (u32, u32, u32) = (32, 8, 32); pub const GI_SPACING: f32 = 6.0; pub const GI_Y0: f32 = -4.0;
pub fn gi_enabled() -> bool { crate::envx::var("SAILOR_GI").as_deref() != Ok("0") }
/// Far edge (metres from the eye) of each shadow cascade; the last one fades out.
pub fn cascade_splits(z_far: f32) -> [f32; 3] { [12.0f32.min(z_far), 40.0f32.min(z_far), 140.0f32.min(z_far)] }
/// Tight, texel-snapped sun projection around the camera-frustum slice [near, far]. Returns (matrix, world size of one texel, depth range in metres).
pub fn cascade_frustum(cam: &Camera, sun: Vec3, near: f32, far: f32) -> (Mat4, f32, f32) {
    let fwd = (cam.target - cam.eye).normalize_or_zero(); let fwd = if fwd == Vec3::ZERO { Vec3::NEG_Z } else { fwd };
    let right = fwd.cross(cam.up).normalize_or_zero(); let right = if right == Vec3::ZERO { Vec3::X } else { right }; let upv = right.cross(fwd);
    let th = (cam.fov_y * 0.5).tan(); let tw = th * cam.aspect;
    let mut corners = [Vec3::ZERO; 8]; let mut k = 0;
    for d in [near, far] { for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] { corners[k] = cam.eye + fwd * d + right * (sx * tw * d) + upv * (sy * th * d); k += 1; } }
    let centre = corners.iter().fold(Vec3::ZERO, |a, c| a + *c) / 8.0;
    let radius = (corners.iter().map(|c| c.distance(centre)).fold(0.0f32, f32::max) * 16.0).ceil() / 16.0;
    let view = Mat4::look_at_rh(-sun * 90.0, Vec3::ZERO, Vec3::Y);
    let texel = 2.0 * radius / SHADOW_SIZE as f32;
    let c = view.transform_point3(centre);
    let (x, y) = ((c.x / texel).round() * texel, (c.y / texel).round() * texel);
    let (zn, zf) = (-c.z - radius - 250.0, -c.z + radius);
    (Mat4::orthographic_rh(x - radius, x + radius, y - radius, y + radius, zn, zf) * view, texel, zf - zn)
}

fn texture_view(device: &wgpu::Device, label: &str, w: u32, h: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::TextureView {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label), size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[],
    }).create_view(&Default::default())
}
fn inst_buffer(device: &wgpu::Device, cap: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("instances"), size: (cap * std::mem::size_of::<InstanceRaw>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}
fn skin_buffer(device: &wgpu::Device, cap: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("joint palettes"), size: (cap * 64) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}
fn global_bg(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, globals: &wgpu::Buffer, skin: &wgpu::Buffer) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("camera + palettes"), layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: skin.as_entire_binding() }] })
}
fn particle_bg(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, buf: &wgpu::Buffer, u: &wgpu::Buffer, depth: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("particles"), layout, entries: &[
        wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: u.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(depth) }] })
}
fn texture_entry(binding: u32, dimension: wgpu::TextureViewDimension, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type, view_dimension: dimension, multisampled: false }, count: None }
}
fn sampler_entry(binding: u32, kind: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(kind), count: None }
}
/// Cube-face texel direction (wgpu/Vulkan face order +X,-X,+Y,-Y,+Z,-Z).
pub fn cube_dir(face: u32, x: u32, y: u32, size: u32) -> Vec3 {
    let u = 2.0 * (x as f32 + 0.5) / size as f32 - 1.0; let v = 2.0 * (y as f32 + 0.5) / size as f32 - 1.0;
    match face { 0 => Vec3::new(1.0, -v, -u), 1 => Vec3::new(-1.0, -v, u), 2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v), 4 => Vec3::new(u, -v, 1.0), _ => Vec3::new(-u, -v, -1.0) }.normalize()
}
/// Reflection-map radiance: mip 0 is exactly the procedural sky; higher mips are cosine-weighted cone averages of it
/// (wider cones for rougher surfaces), so reflections and the visible sky come from one source.
pub fn env_texel(dir: Vec3, mip: u32, sun_dir: Vec3) -> Vec3 {
    if mip == 0 { return sky_radiance(dir, sun_dir).min(Vec3::splat(64.0)); }
    let n = dir.normalize(); let cone = (mip as f32 / (ENV_MIPS - 1) as f32 * 1.45).min(1.45);
    let t = if n.y.abs() < 0.99 { Vec3::Y.cross(n).normalize() } else { Vec3::X }; let b = n.cross(t);
    let (mut sum, mut wsum) = (Vec3::ZERO, 0.0);
    const N: u32 = 64;
    for i in 0..N { // Fibonacci spiral over the cone cap
        let f = (i as f32 + 0.5) / N as f32; let theta = (1.0 - f * (1.0 - cone.cos())).acos();
        let phi = i as f32 * 2.399_963; let d = (t * phi.cos() * theta.sin() + b * phi.sin() * theta.sin() + n * theta.cos()).normalize();
        let w = theta.cos(); sum += sky_radiance(d, sun_dir).min(Vec3::splat(4.0)) * w; wsum += w; // drop the point-like disc, keep its glow lobe
    }
    sum / wsum
}
fn f16_bits(v: f32) -> u16 {
    let b = v.to_bits(); let sign = ((b >> 16) & 0x8000) as u16; let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    if v.is_nan() { return 0x7e00; } if exp >= 31 { return sign | 0x7bff; } if exp <= 0 { return sign; }
    sign | ((exp as u16) << 10) | ((b >> 13) & 0x3ff) as u16
}
fn environment(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let sun_dir = crate::lighting::TimeOfDay::from_env().mood().sun_dir;
    let tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("sky-generated HDR environment"),
        size: wgpu::Extent3d { width: ENV_SIZE, height: ENV_SIZE, depth_or_array_layers: 6 }, mip_level_count: ENV_MIPS, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
    for mip in 0..ENV_MIPS { let size = ENV_SIZE >> mip;
        for face in 0..6 {
            let mut px: Vec<u16> = Vec::with_capacity((size * size * 4) as usize);
            for y in 0..size { for x in 0..size {
                let c = env_texel(cube_dir(face, x, y, size), mip, sun_dir);
                px.extend([f16_bits(c.x), f16_bits(c.y), f16_bits(c.z), f16_bits(1.0)]);
            } }
            queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: mip, origin: wgpu::Origin3d { x: 0, y: 0, z: face }, aspect: wgpu::TextureAspect::All },
                bytemuck::cast_slice(&px), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size * 8), rows_per_image: Some(size) }, wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 });
        }
    }
    tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::Cube), ..Default::default() })
}
fn tone_bg(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, hdr: &wgpu::TextureView, post: &wgpu::Buffer, ao: &wgpu::TextureView, depth: &wgpu::TextureView, cov: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("HDR frame"), layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr) },
            wgpu::BindGroupEntry { binding: 1, resource: post.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(ao) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(depth) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(cov) }] })
}
/// Two HDR history textures (ping-pong) with the bind groups that read each of them as history / as the tone-mapper source.
fn taa_targets(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, tone_layout: &wgpu::BindGroupLayout, hdr: &wgpu::TextureView, depth: &wgpu::TextureView,
    buf: &wgpu::Buffer, post: &wgpu::Buffer, ao: &wgpu::TextureView, cov: &wgpu::TextureView, w: u32, h: u32) -> ([wgpu::TextureView; 2], [wgpu::BindGroup; 2], [wgpu::BindGroup; 2]) {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    let tex = [texture_view(device, "TAA A", w, h, HDR, usage), texture_view(device, "TAA B", w, h, HDR, usage)];
    let bg = |hist: &wgpu::TextureView| device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("TAA"), layout, entries: &[
        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(hist) },
        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(depth) }, wgpu::BindGroupEntry { binding: 3, resource: buf.as_entire_binding() }] });
    let bgs = [bg(&tex[0]), bg(&tex[1])];
    let tone = [tone_bg(device, tone_layout, &tex[0], post, ao, depth, cov), tone_bg(device, tone_layout, &tex[1], post, ao, depth, cov)];
    (tex, bgs, tone)
}
fn halton(mut i: u32, base: u32) -> f32 { let (mut f, mut r) = (1.0, 0.0); while i > 0 { f /= base as f32; r += f * (i % base) as f32; i /= base; } r }
/// Sub-pixel camera jitter in NDC for frame `n` (8-sample Halton(2,3) pattern, centred on the pixel).
pub fn taa_jitter(n: u32, w: u32, h: u32) -> (f32, f32) { let i = n % 8 + 1; ((halton(i, 2) - 0.5) * 2.0 / w.max(1) as f32, (halton(i, 3) - 0.5) * 2.0 / h.max(1) as f32) }
/// Depth of field and camera motion blur are a choice, not a default: both start at 0 (a sharp image) except in portrait/backdrop shots, which
/// are defocused on purpose. A game sets them with `player.camera.dof` / `motion_blur` (0..1); `SAILOR_DOF` / `SAILOR_MOTION_BLUR` (a number) override.
static BLUR_BITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn set_blur(dof: f32, motion: f32) { BLUR_BITS.store(((dof.clamp(0.0, 1.0).to_bits() as u64) << 32) | motion.clamp(0.0, 1.0).to_bits() as u64, std::sync::atomic::Ordering::Relaxed); }
pub fn blur_strength() -> (f32, f32) {
    let b = BLUR_BITS.load(std::sync::atomic::Ordering::Relaxed); let (d, m) = (f32::from_bits((b >> 32) as u32), f32::from_bits(b as u32));
    let env = |k: &str, base: f32| crate::envx::var(k).ok().and_then(|v| v.parse::<f32>().ok()).map(|v| v.clamp(0.0, 1.0)).unwrap_or(base);
    (env("SAILOR_DOF", if portrait_set() { 1.0 } else { d }), env("SAILOR_MOTION_BLUR", m))
}
/// Thickness of the air (haze, height fog, distance fog): 1 = the engine's clear look. A game sets it with `environment.air`; `SAILOR_AIR` overrides.
static AIR_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);
static BOLT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Lightning, 0 to about 2: for that instant the sky is the brightest thing there is and everything throws a hard shadow.
pub fn set_lightning(k: f32) { BOLT.store(k.clamp(0.0, 3.0).to_bits(), std::sync::atomic::Ordering::Relaxed); }
fn bolt() -> f32 { f32::from_bits(BOLT.load(std::sync::atomic::Ordering::Relaxed)) }
pub fn set_air(a: f32) { AIR_BITS.store(a.clamp(0.0, 4.0).to_bits(), std::sync::atomic::Ordering::Relaxed); }
pub fn air() -> f32 { crate::envx::var("SAILOR_AIR").ok().and_then(|v| v.parse::<f32>().ok()).map(|v| v.clamp(0.0, 4.0)).unwrap_or_else(|| f32::from_bits(AIR_BITS.load(std::sync::atomic::Ordering::Relaxed))) }
/// How much the ground reads as forest floor (0 = open grass, 1 = deep forest): a game's biome sets it, `SAILOR_FOREST_FLOOR` overrides.
static WILD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Whether the distant landscape grows its own trees and rocks (`environment.plants`).
pub fn set_wild(on: bool) { WILD.store(on, std::sync::atomic::Ordering::Relaxed); }
static GROUND: std::sync::Mutex<([f32; 4], [f32; 4])> = std::sync::Mutex::new(([0.0; 4], [0.0; 4]));
/// The game's own ground (snow, asphalt, sand...): base colour + roughness, patch colour + on/off. Colours are sRGB here, linear on the GPU.
pub fn set_ground(g: Option<&crate::environment::Ground>) {
    let lin = |c: [f32; 3]| [c[0].powf(2.2), c[1].powf(2.2), c[2].powf(2.2)];
    *GROUND.lock().unwrap() = match g { Some(g) => { let (a, b) = (lin(g.color), lin(g.patch)); ([a[0], a[1], a[2], g.rough], [b[0], b[1], b[2], 1.0 + g.scan.map(|s| { let l = material::MATERIALS[s.material() as usize].layer; if l >= material::SCAN_LAYER { (l - material::SCAN_LAYER) as f32 } else { 0.0 } }).unwrap_or(0.0)]) } None => ([0.0; 4], [0.0; 4]) };
}
pub const MAX_PAVED: usize = 32;
static PAVED: std::sync::Mutex<Vec<[f32; 4]>> = std::sync::Mutex::new(Vec::new());
static FOAM: std::sync::Mutex<Vec<[f32; 4]>> = std::sync::Mutex::new(Vec::new());
/// At sea: the foam patches ships leave behind (x, z, radius, strength).
pub fn set_foam(f: Vec<[f32; 4]>) { *FOAM.lock().unwrap() = f; }
pub fn set_paved(r: Vec<[f32; 4]>) { *PAVED.lock().unwrap() = r; }
/// True on roads, squares and floors the game laid.
pub fn on_pavement(p: Vec3) -> bool { PAVED.lock().unwrap().iter().any(|r| (p.x - r[0]).abs() < r[2] + 0.1 && (p.z - r[1]).abs() < r[3] + 0.1) }
/// The paved rectangles nearest the camera, and how many.
fn paved_near(eye: Vec3) -> ([[f32; 4]; MAX_PAVED], usize) {
    if crate::terrain::is_sea() { let v = FOAM.lock().unwrap(); let mut o = [[0.0; 4]; MAX_PAVED]; let mut near: Vec<[f32; 4]> = v.iter().filter(|f| (f[0] - eye.x).hypot(f[1] - eye.z) < 400.0).copied().collect(); near.sort_by(|a, b| b[3].total_cmp(&a[3])); near.truncate(MAX_PAVED); for (a, b) in o.iter_mut().zip(&near) { *a = *b; } return (o, near.len()); }
    let mut v = PAVED.lock().unwrap().clone(); let d = |r: &[f32; 4]| ((eye.x - r[0]).abs() - r[2]).max(0.0) + ((eye.z - r[1]).abs() - r[3]).max(0.0); if v.len() > MAX_PAVED { v.sort_by(|a, b| d(a).total_cmp(&d(b))); v.truncate(MAX_PAVED); }
    let mut o = [[0.0; 4]; MAX_PAVED]; for (a, b) in o.iter_mut().zip(&v) { *a = *b; } (o, v.len())
}
fn ground_look() -> ([f32; 4], [f32; 4]) { *GROUND.lock().unwrap() }
static FLOOR_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn set_forest_floor(f: f32) { FLOOR_BITS.store(f.clamp(0.0, 1.0).to_bits(), std::sync::atomic::Ordering::Relaxed); }
pub fn forest_floor() -> f32 { crate::envx::var("SAILOR_FOREST_FLOOR").ok().and_then(|v| v.parse::<f32>().ok()).map(|v| v.clamp(0.0, 1.0)).unwrap_or_else(|| f32::from_bits(FLOOR_BITS.load(std::sync::atomic::Ordering::Relaxed))) }
pub fn taa_enabled() -> bool { quality_tier() >= 2 && crate::envx::var("SAILOR_TAA").as_deref() != Ok("0") }
fn ssao_bg(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, depth: &wgpu::TextureView, post: &wgpu::Buffer) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("SSAO inputs"), layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth) },
            wgpu::BindGroupEntry { binding: 1, resource: post.as_entire_binding() }] })
}
const AO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
impl Scene {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, w: u32, h: u32) -> Self {
        #[cfg(not(target_arch = "wasm32"))] let t_start = std::time::Instant::now();
        let out_size = (w, h); let (w, h) = scaled_size(w, h);
        device.set_device_lost_callback(|reason,message|eprintln!("Sailor graphics device lost ({reason:?}): {message}"));
        let globals = device.create_buffer(&wgpu::BufferDescriptor { label: Some("globals"), size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let global_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("camera and skin"), entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
        ] });
        let skin = skin_buffer(&device, 256); let bg = global_bg(&device, &global_layout, &globals, &skin);
        let float = wgpu::TextureSampleType::Float { filterable: true };
        let resource_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("PBR + shadows + sky"), entries: &[
            texture_entry(0, wgpu::TextureViewDimension::D2Array, float), texture_entry(1, wgpu::TextureViewDimension::D2Array, float),
            texture_entry(2, wgpu::TextureViewDimension::D2Array, float), sampler_entry(3, wgpu::SamplerBindingType::Filtering),
            texture_entry(4, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Depth), sampler_entry(5, wgpu::SamplerBindingType::Comparison),
            texture_entry(6, wgpu::TextureViewDimension::Cube, float), sampler_entry(7, wgpu::SamplerBindingType::Filtering),
            wgpu::BindGroupLayoutEntry { binding: 8, visibility: wgpu::ShaderStages::FRAGMENT, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
            texture_entry(9, wgpu::TextureViewDimension::D3, float), texture_entry(10, wgpu::TextureViewDimension::D3, float), texture_entry(11, wgpu::TextureViewDimension::D3, float),
            wgpu::BindGroupLayoutEntry { binding: 12, visibility: wgpu::ShaderStages::FRAGMENT, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
            texture_entry(13, wgpu::TextureViewDimension::D2Array, float), texture_entry(14, wgpu::TextureViewDimension::D2Array, float),
            texture_entry(15, wgpu::TextureViewDimension::D2Array, float), texture_entry(16, wgpu::TextureViewDimension::D2Array, float), texture_entry(17, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Depth),
        ] });
        let tex_size = |var: &str, high: u32, low: u32| crate::envx::var(var).ok().and_then(|v| v.parse().ok()).filter(|v| [256u32, 512, 1024, 2048].contains(v)).unwrap_or(if quality_tier() >= 2 { high } else { low });
        let plain = crate::texpress::plain(&device); // no packed pictures: half the size again, so a phone stays under about 400 MB
        let (at, pt) = (tex_size("SAILOR_ACTOR_TEX", 2048, if plain { 512 } else { 1024 }), tex_size("SAILOR_PROP_TEX", 1024, if plain { 256 } else { 512 }));
        let (al, pl) = (crate::actor::layers(), crate::prop::layers());
        let actor_tex = crate::texpress::arrays(&device, &queue, "actor pictures", at, al.len(), |i| crate::actor::picture(&al[i].0, al[i].1, at)); let prop_tex = crate::texpress::arrays(&device, &queue, "prop pictures", pt, pl.len(), |i| pl[i].0.picture(pl[i].1, pt));
        let glb = std::env::var_os("SAILOR_GLB").map(std::path::PathBuf::from);
        let loaded = crate::asset_loader::load_asset(glb.as_deref(), material::SIZE);
        if let Some(e) = &loaded.error { eprintln!("SAILOR_GLB: {e}; using fallback mesh"); }
        let mut t = material::generate();
        // Each imported material slot becomes its own array layer (IMPORTED_LAYER + slot).
        for layer in &loaded.layers { t.albedo.extend(&layer.albedo); t.normal.extend(&layer.normal); t.orm.extend(&layer.orm); }
        // The diffusion lookup follows imported slots; existing asset layer IDs never move.
        t.albedo.extend(crate::character_shading::diffusion_map(material::SIZE));
        for _ in 0..material::SIZE * material::SIZE { t.normal.extend([128,128,255,255]); t.orm.extend([255,255,0,255]); }
        for l in crate::scans::all() { t.albedo.extend(&l.albedo); t.normal.extend(&l.normal); t.orm.extend(&l.orm); }
        assert_eq!(t.albedo.len(), (material::SIZE * material::SIZE * 4 * material::TOTAL_LAYERS) as usize);
        // A GPU that can't read packed pictures (a phone) gets the ground and wall materials at half size: 130 MB instead of 540.
        let press = crate::texpress::Press::new(&device, if quality_tier() == 0 && crate::texpress::plain(&device) { material::SIZE / 2 } else { material::SIZE }); use crate::texpress::{layers, Kind};
        let albedo = layers(&device, &queue, &press, "materials colour", material::SIZE, &t.albedo, Kind::Colour);
        let normal = layers(&device, &queue, &press, "materials normal", material::SIZE, &t.normal, Kind::Data);
        let orm = layers(&device, &queue, &press, "materials surface", material::SIZE, &t.orm, Kind::Data);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("repeat trilinear"), anisotropy_clamp: if quality_tier() >= 1 { 8 } else { 1 }, address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat, mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("sun shadow cascades"), size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: CASCADES as u32 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: DEPTH, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
        let shadow_array = shadow_tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let shadow: Vec<wgpu::TextureView> = (0..CASCADES as u32).map(|i| shadow_tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: i, array_layer_count: Some(1), ..Default::default() })).collect();
        let lamp_tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("lamp shadows"), size: wgpu::Extent3d { width: LAMP_SIZE, height: LAMP_SIZE, depth_or_array_layers: (LAMP_SLOTS * 6) as u32 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: DEPTH, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
        let lamp_array = lamp_tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let lamp_depth: Vec<wgpu::TextureView> = (0..(LAMP_SLOTS * 6) as u32).map(|i| lamp_tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: i, array_layer_count: Some(1), ..Default::default() })).collect();
        let lamp_globals: Vec<wgpu::Buffer> = (0..LAMP_SLOTS * 6).map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("lamp globals"), size: std::mem::size_of::<Globals>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })).collect(); let lamp_inst = inst_buffer(&device, 64);
        let cascade_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("cascades"), size: 256, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let shadow_globals: Vec<wgpu::Buffer> = (0..CASCADES).map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("cascade globals"), size: std::mem::size_of::<Globals>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })).collect();
        let comparison = device.create_sampler(&wgpu::SamplerDescriptor { compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let env = environment(&device, &queue);
        let env_sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let gi_tex: Vec<wgpu::TextureView> = (0..3).map(|_| device.create_texture(&wgpu::TextureDescriptor { label: Some("GI probes (L1 SH)"), size: wgpu::Extent3d { width: GI_DIMS.0, height: GI_DIMS.1, depth_or_array_layers: GI_DIMS.2 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D3, format: wgpu::TextureFormat::Rgba16Float, usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] })
            .create_view(&Default::default())).collect();
        let gi_grid = device.create_buffer(&wgpu::BufferDescriptor { label: Some("GI grid"), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let gi_u = device.create_buffer(&wgpu::BufferDescriptor { label: Some("GI update"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let gi_src = { let sh = crate::terrain::shader_text(); let a = sh.find("// --- Mirrors of terrain.rs").unwrap(); let b = sh.find("fn wave_grad").unwrap(); format!("{}\n{}", &sh[a..b], include_str!("gi.wgsl")) };
        let gi_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("GI probes"), source: wgpu::ShaderSource::Wgsl(gi_src.into()) });
        let wo = |binding| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: wgpu::TextureFormat::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D3 } };
        let gi_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("GI probes"), entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Texture { sample_type: float, view_dimension: wgpu::TextureViewDimension::Cube, multisampled: false } },
            wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering) }, wo(3), wo(4), wo(5)] });
        let gi_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&gi_layout], push_constant_ranges: &[] });
        let gi_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("GI probes"), layout: Some(&gi_pl), module: &gi_module, entry_point: Some("main"), compilation_options: Default::default(), cache: None });
        let gi_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("GI probes"), layout: &gi_layout, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: gi_u.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&env) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&env_sampler) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&gi_tex[0]) }, wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&gi_tex[1]) }, wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&gi_tex[2]) }] });
        let resources = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("materials"), layout: &resource_layout, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&albedo) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&normal) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&orm) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&shadow_array) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&comparison) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&env) },
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&env_sampler) },
            wgpu::BindGroupEntry { binding: 8, resource: cascade_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&gi_tex[0]) }, wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&gi_tex[1]) }, wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&gi_tex[2]) },
            wgpu::BindGroupEntry { binding: 12, resource: gi_grid.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(&actor_tex[0]) }, wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(&actor_tex[1]) },
            wgpu::BindGroupEntry { binding: 15, resource: wgpu::BindingResource::TextureView(&prop_tex[0]) }, wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::TextureView(&prop_tex[1]) }, wgpu::BindGroupEntry { binding: 17, resource: wgpu::BindingResource::TextureView(&lamp_array) },
        ] });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("PBR skinning"), source: wgpu::ShaderSource::Wgsl(crate::water::shader_source().into()) });
        let hdr = texture_view(&device, "HDR scene", w, h, HDR, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let depth = texture_view(&device, "depth", w, h, DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let post = device.create_buffer(&wgpu::BufferDescriptor { label: Some("post globals"), size: std::mem::size_of::<PostGlobals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let transport=crate::subsurface::Transport::new(&device,w,h,&hdr,&depth,&post);
        let glass_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {label:Some("refractive glass"),bind_group_layouts:&[&global_layout,&resource_layout,&transport.optical_layout],push_constant_ranges:&[]});
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&global_layout, &resource_layout], push_constant_ranges: &[] });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&global_layout], push_constant_ranges: &[] });
        let vattrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Uint32x4, 5 => Float32x4];
        let iattrs = wgpu::vertex_attr_array![6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Float32x4, 12 => Float32x4, 13 => Float32x4, 14 => Float32x4, 15 => Uint32x2];
        let buffers = [wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &vattrs },
            wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<InstanceRaw>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &iattrs }];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("HDR PBR"), layout: Some(&layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &buffers },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[const { Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL }) };3] }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() }, depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), multiview: None, cache: None });
        // Translucent pass (color alpha below 1): blended over the opaque scene, depth-tested but not depth-written.
        let glass_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("HDR glass"), layout: Some(&glass_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &buffers },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_glass"), compilation_options: Default::default(),
                // Coverage accumulates (src + dst·(1-src)) so glass over geometry stays opaque to the backdrop pass: the
                // forest behind the subject must never show through an eye or a windscreen.
                targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: Some(wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add } }), write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() }, depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH, depth_write_enabled: false, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), multiview: None, cache: None });
        let grass_layout_bg = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("grass tiles"), entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, count: None,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } }] });
        let grass_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("grass tile table"), size: (GRASS_MAX_TILES * 16) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let grass_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("grass tiles"), layout: &grass_layout_bg, entries: &[wgpu::BindGroupEntry { binding: 0, resource: grass_buf.as_entire_binding() }] });
        let grass_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("grass"), bind_group_layouts: &[&global_layout, &resource_layout, &grass_layout_bg], push_constant_ranges: &[] });
        let grass_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("GPU grass"), layout: Some(&grass_pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_grass"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[const { Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL }) };3] }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() }, depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), multiview: None, cache: None });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("skinned sun shadows"), layout: Some(&shadow_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_shadow"), compilation_options: Default::default(), buffers: &buffers },
            fragment: None, primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() }, depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 } }), multisample: Default::default(), multiview: None, cache: None });
        // Leaves cast leaf-shaped shadows: same pass, but the fragment stage reads the cut-out mask. The shadow map itself is not bound here.
        let cut_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("leaf shadows"), entries: &[sampler_entry(3, wgpu::SamplerBindingType::Filtering), texture_entry(15, wgpu::TextureViewDimension::D2Array, float)] });
        let shadow_cut_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("leaf shadows"), layout: &cut_layout, entries: &[wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) }, wgpu::BindGroupEntry { binding: 15, resource: wgpu::BindingResource::TextureView(&prop_tex[0]) }] });
        let cut_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&global_layout, &cut_layout], push_constant_ranges: &[] });
        let shadow_cut = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("leaf shadows"), layout: Some(&cut_pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_shadow_cut"), compilation_options: Default::default(), buffers: &buffers },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_shadow_cut"), compilation_options: Default::default(), targets: &[] }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() }, depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 } }), multisample: Default::default(), multiview: None, cache: None });
        let tone_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("HDR source"), entries: &[
            texture_entry(0, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: false }),
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
            texture_entry(2, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: false }),
            texture_entry(3, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
            texture_entry(4, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: false })] });
        let ssao_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("SSAO"), entries: &[
            texture_entry(0, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } }] });
        let ssao_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("SSAO"), source: wgpu::ShaderSource::Wgsl(include_str!("ssao.wgsl").into()) });
        let ssao_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&ssao_layout], push_constant_ranges: &[] });
        let ssao_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("SSAO"), layout: Some(&ssao_pl),
            vertex: wgpu::VertexState { module: &ssao_shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &ssao_shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: AO_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None });
        let tone_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("ACES"), source: wgpu::ShaderSource::Wgsl(crate::environment::weathered(include_str!("tonemap.wgsl")).into()) });
        let tone_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&tone_layout], push_constant_ranges: &[] });
        let tone_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("ACES to sRGB"), layout: Some(&tone_pl),
            vertex: wgpu::VertexState { module: &tone_shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &tone_shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None });
        let hud_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("HUD"), source: wgpu::ShaderSource::Wgsl(include_str!("hud.wgsl").into()) });
        let hud_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[], push_constant_ranges: &[] });
        let hud_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("HUD overlay"), layout: Some(&hud_pl),
            vertex: wgpu::VertexState { module: &hud_shader, entry_point: Some("vs"), compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<HudVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &hud_attrs }] },
            fragment: Some(wgpu::FragmentState { module: &hud_shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None });
        #[cfg(not(target_arch = "wasm32"))] if std::env::var_os("SAILOR_PROFILE").is_some() { eprintln!("PROFILE textures+pipelines ready after {:.2}s", t_start.elapsed().as_secs_f32()); }
        let hud_buf = hud_buffer(&device, 4096);
        let wide = |(v, i): (Vec<Vertex>, Vec<u16>)| (v, i.into_iter().map(u32::from).collect::<Vec<u32>>());
        let asset_subs: Vec<_> = loaded.submeshes.iter().map(|s| (s.start..s.start + s.count, Some(material::IMPORTED_LAYER + s.slot))).collect();
        let mut sources: Vec<((Vec<Vertex>, Vec<u32>), Option<Vec<_>>)> = [wide(crate::mesh_gen::bevel_box(0.03)), wide(mesh::crossing_quads()), wide(mesh::sphere(32, 24)), ]
            
            .into_iter().map(|m| (m, None)).collect();
        let params=crate::character::CharacterParams::selected();
        let (character,cornea)=if plain_people() { lite_character() } else { crate::character::generate_controlled(&params,crate::character::Expression::selected(),&crate::facial_channels::Controls::default()) };
        #[cfg(not(target_arch = "wasm32"))] if std::env::var_os("SAILOR_PROFILE").is_some() { eprintln!("PROFILE character ready {:.2}s", t_start.elapsed().as_secs_f32()); }
        let facial_mesh=crate::character_face_rig::MeshRig::bake(&character,&params);
        let facial_glass=crate::character_face_rig::MeshRig::bake(&cornea,&params);
        #[cfg(not(target_arch = "wasm32"))] if std::env::var_os("SAILOR_PROFILE").is_some() { eprintln!("PROFILE face rigs baked {:.2}s", t_start.elapsed().as_secs_f32()); }
        sources.push(((character.vertices,character.indices), None));
        sources.push(((loaded.vertices, loaded.indices), Some(asset_subs)));
        // Ids 5.. are world dressing (terrain::TERRAIN_MESH etc.).
        #[cfg(not(target_arch = "wasm32"))] if std::env::var_os("SAILOR_PROFILE").is_some() { eprintln!("PROFILE world meshes next {:.2}s", t_start.elapsed().as_secs_f32()); }
        let stand_in = || wide(crate::mesh_gen::bevel_box(0.03));
        let heavy = |f: &dyn Fn() -> (Vec<Vertex>, Vec<u32>)| if plain_people() { stand_in() } else { f() };
        for m in [crate::terrain::terrain_mesh(), crate::terrain::trunk_mesh(), crate::terrain::canopy_mesh(), crate::terrain::water_mesh(), crate::terrain::rock_mesh(),
            heavy(&|| crate::mesh_gen::creature(INSPECT_CREATURE_SEED)), heavy(&|| crate::mesh_gen::vehicle_body()), heavy(&|| crate::mesh_gen::wheel()), heavy(&|| crate::mesh_gen::arch()),
            heavy(&|| crate::mesh_gen::vehicle_glass()), heavy(&|| crate::mesh_gen::creature(crate::mesh_gen::mythic_seed())), heavy(&|| crate::mesh_gen::vehicle_interior())] { sources.push((m, None)); }
        sources.push(((cornea.vertices, cornea.indices), None));
        // Ids 18.. are understory plants (terrain::FERN_MESH, LOG_MESH).
        for m in [crate::mesh_gen::fern(), crate::mesh_gen::log()] { sources.push((m, None)); }
        // Ids 20.. are the game's own shape recipes (sdfmodel::FIRST_MODEL_MESH), in name order; terrain tiles take the slots after them.
        for m in std::mem::take(&mut *MODELS.lock().unwrap()) { sources.push((m, None)); }
        let meshes = sources.into_iter().enumerate().map(|(k, ((v, i), subs))| { let subs = subs.unwrap_or_else(|| vec![(0..i.len() as u32, None)]); let bound = crate::cull::Bound::of(v.iter().map(|x| x.pos)); let lods = match crate::actor::lods_of(k as u32) { Some(l) => l.into_iter().map(|x| { let n = x.len() as u32; (device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("actor level"), contents: bytemuck::cast_slice(&x), usage: wgpu::BufferUsages::INDEX }), vec![0..n]) }).collect(), None if crate::roof::is_roof(k as u32) => vec![], None => build_lods(&device, &v, &i, &subs, &bound) }; Mesh {
            person: crate::actor::is_actor_mesh(k as u32), cut: false, bound, lods, vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("verts"), contents: bytemuck::cast_slice(&v), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST }),
            ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("indices"), contents: bytemuck::cast_slice(&i), usage: wgpu::BufferUsages::INDEX }),
            subs,
        } }).collect::<Vec<Mesh>>();
        // Scanned props bring their own levels of detail and picture layers (prop.rs); their slots follow the game's own models.
        let mut meshes = meshes; for (p, layer) in crate::prop::meshes() {
            let ib = |i: &[u32]| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("prop indices"), contents: bytemuck::cast_slice(i), usage: wgpu::BufferUsages::INDEX });
            meshes.push(Mesh { person: false, cut: p.cut, bound: crate::cull::Bound::of(p.vertices.iter().map(|x| x.pos)), lods: p.lods[1..].iter().map(|l| (ib(l), vec![0..l.len() as u32])).collect(),
                vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("prop"), contents: bytemuck::cast_slice(&p.vertices), usage: wgpu::BufferUsages::VERTEX }), ibuf: ib(&p.lods[0]), subs: vec![(0..p.lods[0].len() as u32, Some(crate::prop::MODE + layer))] }); }
        #[cfg(not(target_arch = "wasm32"))] if std::env::var_os("SAILOR_PROFILE").is_some() { eprintln!("PROFILE meshes ready after {:.2}s", t_start.elapsed().as_secs_f32()); }
        let (tile_req, tile_done) = spawn_tile_workers();
        let inst = inst_buffer(&device, 256);
        let ao = texture_view(&device, "SSAO", w, h, AO_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let cov = texture_view(&device, "particle coverage", w, h, wgpu::TextureFormat::R16Float, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let tone_bg = tone_bg(&device, &tone_layout, &hdr, &post, &ao, &depth, &cov);
        let ssao_bg = ssao_bg(&device, &ssao_layout, &depth, &post);
        let taa_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("TAA"), entries: &[
            texture_entry(0, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: false }), texture_entry(1, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: false }),
            texture_entry(2, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
            wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } }] });
        let taa_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("TAA uniforms"), size: 144, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let taa_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("TAA"), source: wgpu::ShaderSource::Wgsl(include_str!("taa.wgsl").into()) });
        let taa_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&taa_layout], push_constant_ranges: &[] });
        let taa_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("TAA resolve"), layout: Some(&taa_pl),
            vertex: wgpu::VertexState { module: &taa_shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &taa_shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None });
        let (taa_tex, taa_bg, taa_tone_bg) = taa_targets(&device, &taa_layout, &tone_layout, &hdr, &depth, &taa_buf, &post, &ao, &cov, w, h);
        let pt_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("particles"), size: (crate::particles::MAX_PARTICLES * std::mem::size_of::<crate::particles::GpuP>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        { let zero = vec![0u8; crate::particles::MAX_PARTICLES * std::mem::size_of::<crate::particles::GpuP>()]; queue.write_buffer(&pt_buf, 0, &zero); }
        let pt_sim_u = device.create_buffer(&wgpu::BufferDescriptor { label: Some("particle sim"), size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let pt_u = device.create_buffer(&wgpu::BufferDescriptor { label: Some("particle draw"), size: 48, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let pt_sim_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("particle sim"), source: wgpu::ShaderSource::Wgsl(crate::particles::sim_source().into()) });
        let pt_sim = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("particle sim"), layout: None, module: &pt_sim_module, entry_point: Some("update"), compilation_options: Default::default(), cache: None });
        let pt_sim_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("particle sim"), layout: &pt_sim.get_bind_group_layout(0), entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: pt_buf.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: pt_sim_u.as_entire_binding() }] });
        let pt_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("particles"), entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None } },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
            texture_entry(2, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth)] });
        let pt_bg = particle_bg(&device, &pt_layout, &pt_buf, &pt_u, &depth);
        let pt_draw_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("particle draw"), source: wgpu::ShaderSource::Wgsl(crate::particles::draw_source().into()) });
        let pt_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&global_layout, &pt_layout], push_constant_ranges: &[] });
        let premult = wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add } };
        let pt_draw = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("particle draw"), layout: Some(&pt_pl),
            vertex: wgpu::VertexState { module: &pt_draw_module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &pt_draw_module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[
                // RGB only: HDR alpha keeps meaning "geometry here"; coverage over the sky goes to the second target.
                Some(wgpu::ColorTargetState { format: HDR, blend: Some(premult), write_mask: wgpu::ColorWrites::COLOR }),
                Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::R16Float, blend: Some(premult), write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: false, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), multiview: None, cache: None });
        let up_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("upscale"), entries: &[
            texture_entry(0, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: false }),
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } }] });
        let up_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("upscale uniforms"), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let up_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("upscale"), source: wgpu::ShaderSource::Wgsl(include_str!("upscale.wgsl").into()) });
        let up_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&up_layout], push_constant_ranges: &[] });
        let up_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("upscale"), layout: Some(&up_pl),
            vertex: wgpu::VertexState { module: &up_shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &up_shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview: None, cache: None });
        let low = texture_view(&device, "internal-resolution colour", w, h, format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let up_bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("upscale"), layout: &up_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&low) }, wgpu::BindGroupEntry { binding: 1, resource: up_buf.as_entire_binding() }] });
        Self { shadow_cut, shadow_cut_bg, stats: (0, 0, 0), vfx: crate::particles::ParticleSystem::new(0x5a11), vfx_time: 0.0, vfx_clock: 0.0, pt_buf, pt_sim, pt_sim_bg, pt_sim_u, pt_draw, pt_layout, pt_bg, pt_u, cov, gi_pipeline, gi_bg, gi_u, gi_grid, gi_origin: None, out_size, format, low, up_pipeline, up_layout, up_buf, up_bg, taa_pipeline, taa_layout, taa_buf, taa_tex, taa_bg, taa_tone_bg, vp_size: (w, h), post_prev_vp: Mat4::IDENTITY, taa_flip: 0, taa_prev_vp: Mat4::IDENTITY, taa_frame: 0, taa_reset: true, device, queue, pipeline, glass_pipeline, grass_pipeline, grass_buf, grass_bg, grass_tiles: vec![], shadow_pipeline, tone_pipeline, meshes, tiles: crate::terrain_lod::TileCache::new(700), tile_slots: Default::default(), grass_slots: Default::default(), tile_plants: Default::default(), pending: Default::default(), tile_req, tile_done, free_slots: vec![], globals, bg, resources, skin, skin_cap: 256, global_layout,
            lamp_depth, lamp_globals, lamp_inst, lamp_cap: 64, lamp_slots: [None; LAMP_SLOTS], lamp_turn: 0, inst, inst_cap: 256, depth, shadow, cascade_buf, shadow_globals, hdr, tone_bg, tone_layout, post, hud_pipeline, hud_buf, hud_cap: 4096, time: 0.0,
            ssao_pipeline, ssao_layout, ssao_bg, ao, lights: vec![],facial_mesh,facial_glass,transport,
            facial_controls:crate::facial_channels::Controls::selected(),facial_clip:crate::character_face_rig::FacialClip::selected() }
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        self.out_size = (w, h); let (w, h) = scaled_size(w, h);
        self.low = texture_view(&self.device, "internal-resolution colour", w, h, self.format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        self.up_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("upscale"), layout: &self.up_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.low) }, wgpu::BindGroupEntry { binding: 1, resource: self.up_buf.as_entire_binding() }] });
        let sampled = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        self.depth = texture_view(&self.device, "depth", w, h, DEPTH, sampled);
        self.hdr = texture_view(&self.device, "HDR scene", w, h, HDR, sampled);
        self.ao = texture_view(&self.device, "SSAO", w, h, AO_FORMAT, sampled);
        self.cov = texture_view(&self.device, "particle coverage", w, h, wgpu::TextureFormat::R16Float, sampled);
        self.pt_bg = particle_bg(&self.device, &self.pt_layout, &self.pt_buf, &self.pt_u, &self.depth);
        self.tone_bg = tone_bg(&self.device, &self.tone_layout, &self.hdr, &self.post, &self.ao, &self.depth, &self.cov);
        self.ssao_bg = ssao_bg(&self.device, &self.ssao_layout, &self.depth, &self.post);
        let (t, b, tb) = taa_targets(&self.device, &self.taa_layout, &self.tone_layout, &self.hdr, &self.depth, &self.taa_buf, &self.post, &self.ao, &self.cov, w, h); self.vp_size = (w, h); self.taa_tex = t; self.taa_bg = b; self.taa_tone_bg = tb; self.taa_reset = true;
        self.transport.resize(&self.device,w,h,&self.hdr,&self.depth,&self.post);
    }
    /// Advances the GPU particle simulation by `dt` seconds (uploads spawned particles, then one compute step over the whole pool).
    pub fn simulate_vfx(&mut self, dt: f32) {
        if self.vfx.spawned == 0 || dt <= 0.0 { return; }
        self.vfx.flush(&self.queue, &self.pt_buf);
        let w = self.vfx.wind; self.vfx_time += dt;
        self.queue.write_buffer(&self.pt_sim_u, 0, bytemuck::cast_slice(&[dt, self.vfx_time, crate::particles::MAX_PARTICLES as f32, 0.0, w.x, w.y, w.z, 0.0]));
        let mut enc = self.device.create_command_encoder(&Default::default());
        { let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("particles"), timestamp_writes: None });
          pass.set_pipeline(&self.pt_sim); pass.set_bind_group(0, &self.pt_sim_bg, &[]); pass.dispatch_workgroups((crate::particles::MAX_PARTICLES / 64) as u32, 1, 1); }
        self.queue.submit(Some(enc.finish()));
    }
    /// Uploads one finished tile (terrain, grass, plants) into GPU meshes, reusing freed slots.
    fn upload_tile(&mut self, b: BuiltTile) {
        let mut put = |this: &mut Self, v: &[Vertex], i: &[u32], label: &'static str| -> usize {
            let mesh = Mesh { person: false, cut: false,
                vbuf: this.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(v), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST }),
                ibuf: this.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(i), usage: wgpu::BufferUsages::INDEX }),
                subs: vec![(0..i.len() as u32, None)], bound: crate::cull::Bound::of(v.iter().map(|x| x.pos)), lods: vec![] };
            if let Some(s) = this.free_slots.pop() { this.meshes[s] = mesh; s } else { this.meshes.push(mesh); this.meshes.len() - 1 }
        };
        let slot = put(self, &b.tile.0, &b.tile.1, "tile"); self.tile_slots.insert(b.key, slot);
        if let Some((gv, gi)) = &b.grass { let gs = put(self, gv, gi, "grass"); self.grass_slots.insert(b.key, gs); }
        self.tile_plants.insert(b.key, b.plants);
    }
    /// Streams LOD terrain for this camera. New tiles are built on worker threads and uploaded a few per frame; until a tile is ready
    /// its coarser parent (or finer children) stays on screen, so the ground never has holes. The very first call builds everything inline.
    fn terrain_tiles(&mut self, cam: &Camera) -> Vec<DrawItem> {
        use crate::terrain_lod::TileKey;
        let f = crate::lod::Frustum::from_view_proj(Camera { eye: cam.eye, target: cam.target, up: cam.up, fov_y: cam.fov_y, aspect: cam.aspect, z_near: 0.3, z_far: 9000.0, ortho_h: cam.ortho_h }.view_proj());
        let wanted = crate::terrain_lod::select(cam.eye, Some(&f));
        let (build, drop) = self.tiles.update(&wanted);
        for k in drop { for map in [&mut self.tile_slots, &mut self.grass_slots] { if let Some(slot) = map.remove(&k) { self.free_slots.push(slot); } } self.tile_plants.remove(&k); }
        let inline = cfg!(target_arch = "wasm32") || self.tile_slots.is_empty() || crate::envx::var("SAILOR_SYNC_TILES").is_ok();
        for k in build {
            if inline { let b = build_tile(k); self.upload_tile(b); }
            else if self.pending.insert(k) { let _ = self.tile_req.send(k); }
        }
        for _ in 0..4 { match self.tile_done.try_recv() { Ok(b) => { self.pending.remove(&b.key);
            if self.tiles.resident.contains_key(&b.key) && !self.tile_slots.contains_key(&b.key) { self.upload_tile(b); } } Err(_) => break } }
        // Fallback for tiles still loading: the nearest ready ancestor, else ready descendants.
        let mut show: Vec<TileKey> = vec![]; let mut seen = std::collections::HashSet::new();
        for k in &wanted {
            if self.tile_slots.contains_key(k) { if seen.insert(*k) { show.push(*k); } continue; }
            let mut a = *k; let mut found = false;
            while a.level < crate::terrain_lod::MAX_LEVEL { a = TileKey { x: a.x.div_euclid(2), z: a.z.div_euclid(2), level: a.level + 1 }; if self.tile_slots.contains_key(&a) { if seen.insert(a) { show.push(a); } found = true; break; } }
            if !found { for d in self.tile_slots.keys() { if d.level < k.level { let s = 1i32 << (k.level - d.level); if d.x.div_euclid(s) == k.x && d.z.div_euclid(s) == k.z && seen.insert(*d) { show.push(*d); } } } }
        }
        let item = |mesh_id: usize, material_id: u32| DrawItem { mesh_id: mesh_id as u32, material_id, model: glam::Mat4::IDENTITY, color: [1.0; 4], skin: vec![] };
        let mut out: Vec<DrawItem> = show.iter().filter_map(|k| self.tile_slots.get(k).map(|&s| item(s, crate::terrain::TERRAIN_MATERIAL))).collect();
        if grass_enabled() { out.extend(show.iter().filter_map(|k| self.grass_slots.get(k).map(|&s| item(s, material::GRASS_MATERIAL)))); }
        self.grass_tiles.clear();
        if grass_enabled() && grass_gpu_enabled() {
            let cap = crate::envx::var("SAILOR_GRASS_MAX_TILES").ok().and_then(|s| s.parse().ok()).unwrap_or(GRASS_MAX_TILES).min(GRASS_MAX_TILES);
            let mut near: Vec<(f32, &crate::terrain_lod::TileKey)> = show.iter().filter(|k| k.level <= crate::vegetation::MAX_GRASS_LEVEL).map(|k| (k.dist(cam.eye), k)).collect();
            near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap()); near.truncate(cap);
            for (_, k) in near { let (x0, z0) = k.origin(); self.grass_tiles.push([x0, z0, k.size(), gpu_blades(k.level, quality_tier())]); }
        }
        let open = crate::terrain::is_open(); let reach = [620.0f32, 150.0, 260.0, 48.0, 110.0, 40.0]; // tree, bush, rock, fern, log, ground cover: past this they are a pixel or less
        let seen = |p: &crate::terrain::Plant| !open || { let d = (p.pos.x - cam.eye.x).hypot(p.pos.z - cam.eye.z); d < reach[(p.kind as usize).min(5)] * (0.8 + 0.4 * p.tint) };
        let plants: Vec<crate::terrain::Plant> = show.iter().filter_map(|k| self.tile_plants.get(k)).flat_map(|p| p.iter().filter(|p| seen(p)).cloned()).collect();
        let mut scenery = crate::terrain::scenery(&plants, self.time); scenery.drain(..2); // drop the fixed terrain + lake items
        out.extend(scenery);
        out
    }
    pub fn draw(&mut self, target: &wgpu::TextureView, cam: &Camera, items: &[DrawItem], hud: &[HudVertex]) {
        let controls=self.facial_clip.as_ref().map_or_else(||self.facial_controls.clone(),|clip|clip.sample(self.time));
        for (id,rig) in [(HUMANOID_MESH,&mut self.facial_mesh),(crate::character::CORNEA_MESH,&mut self.facial_glass)] {
            if rig.evaluate(&controls) {if let Some(mesh)=self.meshes.get(id as usize) {for part in &rig.parts {
                self.queue.write_buffer(&mesh.vbuf,(part.range.start*std::mem::size_of::<Vertex>()) as u64,bytemuck::cast_slice(&rig.vertices[part.range.clone()]));
            }}}
        }
        for (id, v) in crate::gamecloth::take_frames() { if let Some(m) = self.meshes.get_mut(id as usize) { self.queue.write_buffer(&m.vbuf, 0, bytemuck::cast_slice(&v)); m.bound = crate::cull::Bound::of(v.iter().map(|x| x.pos)); } }
        // Optical shells inherit the exact body model and skin palette in every live/capture path.
        let copy_item = |d: &DrawItem| DrawItem { mesh_id: d.mesh_id, material_id: d.material_id, model: d.model, color: d.color, skin: d.skin.clone() };
        let mut optical_items: Vec<_> = items.iter().map(copy_item).collect();
        optical_items.extend(items.iter().filter(|d| d.mesh_id == HUMANOID_MESH).map(|d| {
            let mut eye = copy_item(d); eye.mesh_id = crate::character::CORNEA_MESH; eye.color = [1.0, 1.0, 1.0, 0.16]; eye
        }));
        if crate::terrain::is_sea() { for d in optical_items.iter_mut().filter(|d| d.mesh_id == crate::terrain::WATER_MESH) { d.model = Mat4::from_translation(Vec3::new((cam.eye.x / 0.6).round() * 0.6, 0.0, (cam.eye.z / 0.6).round() * 0.6)); } } // the sea's rings travel with the camera
        let lod_cam; let mut cam = cam;
        if terrain_lod_enabled() {
            optical_items.retain(|d| d.mesh_id != crate::terrain::TERRAIN_MESH);
            optical_items.extend(self.terrain_tiles(cam));
            lod_cam = Camera { eye: cam.eye, target: cam.target, up: cam.up, fov_y: cam.fov_y, aspect: cam.aspect, z_near: cam.z_near.max(0.3), z_far: cam.z_far.max(9000.0), ortho_h: cam.ortho_h }; cam = &lod_cam;
        }
        let items = optical_items.as_slice();
        { let dt = (self.time - self.vfx_clock).clamp(0.0, 0.1); self.vfx_clock = self.time; if dt > 0.0 { self.simulate_vfx(dt); } else { self.vfx.flush(&self.queue, &self.pt_buf); } }
        let mut mood = crate::lighting::TimeOfDay::from_env().mood(); { let b = bolt(); if b > 0.001 { mood.sun_dir = Vec3::new(0.45, -0.62, 0.64); for (c, k) in mood.sun_color.iter_mut().zip([4.6, 5.2, 6.4]) { *c += k * b; } mood.sky += 0.55 * b; mood.ambient += 0.16 * b; } }
        // Portrait set: a sunlit forest backdrop, with the sun behind the subject from the upper left (hair and shoulder rim).
        let portrait = portrait_set();
        let sun = if portrait { portrait_sun(cam.eye, cam.target) } else { mood.sun_dir.normalize() };
        let sun_color = if portrait { PORTRAIT_SUN } else { mood.sun_color };
        let light_proj = shadow_frustum(cam.target, sun);
        let (mut light_count, mut lights) = gpu_lights(&self.lights);
        // The nearest lamps and fires cast shadows. A lamp keeps its slot while it stays among them; a new one gets its pictures at once, the others are refreshed in turn.
        let mut due: Vec<usize> = vec![];
        if !portrait && quality_tier() >= 1 { let most = if quality_tier() >= 2 { LAMP_SLOTS } else { 2 };
            let mut want: Vec<(f32, usize)> = self.lights.iter().take(crate::lighting::MAX_LIGHTS).enumerate().filter(|(_, l)| l.cone_cos < -1.5 && l.intensity > 1.0).map(|(k, l)| (l.pos.distance(cam.target) - l.radius * 0.3, k)).collect(); want.sort_by(|a, b| a.0.total_cmp(&b.0)); want.truncate(most);
            let held = |s: &Option<(Vec3, f32)>, l: &LocalLight| s.is_some_and(|(p, _)| p.distance(l.pos) < 0.35); let ls = self.lights.clone(); for s in self.lamp_slots.iter_mut() { if !want.iter().any(|w| held(s, &ls[w.1])) { *s = None; } }
            self.lamp_turn += 1; for (rank, (_, k)) in want.iter().enumerate() { let l = ls[*k]; let (slot, fresh) = match self.lamp_slots.iter().position(|s| held(s, &l)) { Some(s) => (s, false), None => match self.lamp_slots.iter().position(|s| s.is_none()) { Some(s) => (s, true), None => continue } };
                if fresh || rank == 0 || (self.lamp_turn + rank) % 3 == 0 { self.lamp_slots[slot] = Some((l.pos, l.radius)); due.push(slot); }
                if let Some((p, _)) = self.lamp_slots[slot] { lights[*k].pos_radius[..3].copy_from_slice(&p.to_array()); } lights[*k].dir_cone = [slot as f32 + 1.0, lamp_near(l.radius), 0.0, l.cone_cos]; } }
        if portrait { light_count[1] = 1.0; }
        let transport_settings=crate::subsurface::settings();light_count[2]=transport_settings[2];light_count[3]=transport_settings[3];
        let ep = crate::character::eye_parameters_for(&crate::character::CharacterParams::selected());
        let fog_rgb = { let f = cam.target - cam.eye; let h = Vec3::new(f.x, 0.0, f.z); let h = if h.length() > 1e-3 { h.normalize() } else { Vec3::Z };
            let (_, add) = crate::atmosphere::aerial(2500.0, h, -sun, 1.0); let c = add.max(Vec3::splat(0.002)) * mood.sky; [c.x.powf(1.0 / 2.2).min(1.2), c.y.powf(1.0 / 2.2).min(1.2), c.z.powf(1.0 / 2.2).min(1.2)] };
        let (tw, th) = self.vp_size;
        let taa_on = taa_enabled() && !portrait; let (jx, jy) = if taa_on { taa_jitter(self.taa_frame, tw, th) } else { (0.0, 0.0) };
        let g = Globals { view_proj: (Mat4::from_translation(Vec3::new(jx, jy, 0.0)) * cam.view_proj()).to_cols_array_2d(), light_proj: light_proj.to_cols_array_2d(), sun_dir: sun.extend(0.0).into(),
            sun_color: [sun_color[0], sun_color[1], sun_color[2], 1.0], ambient: [mood.ambient, ep[0], ep[1], ep[2]], sky: [fog_rgb[0], fog_rgb[1], fog_rgb[2], self.time], eye: cam.eye.extend(air()).into(), light_count, lights, look: [forest_floor(), crate::prop::ground_layer() as f32, paved_near(cam.eye).1 as f32, if taa_on { (self.taa_frame % 8 + 1) as f32 } else { 0.0 }], ground: ground_look().0, ground2: ground_look().1, paved: paved_near(cam.eye).0 };
        let pg = PostGlobals { inv_view_proj: cam.view_proj().inverse().to_cols_array_2d(), view_proj: cam.view_proj().to_cols_array_2d(),
            sun_dir: sun.extend(mood.sky).into(), eye: cam.eye.extend(self.time).into(), ao: { let mut a = ao_settings(); a[3] = (if portrait { 1.0 } else { 0.0 }) + 10.0 * quality_tier() as f32 + if taa_on { 100.0 } else { 0.0 } + if gi_enabled() && !portrait { 1000.0 } else { 0.0 }; a }, transport:transport_settings, prev_view_proj: self.post_prev_vp.to_cols_array_2d(), lens: [(cam.target - cam.eye).length().max(1.0), blur_strength().0, blur_strength().1, air()] };
        self.post_prev_vp = cam.view_proj();
        self.queue.write_buffer(&self.post, 0, bytemuck::bytes_of(&pg));
        if taa_on { let mut u = [0f32; 36]; u[..16].copy_from_slice(&self.taa_prev_vp.to_cols_array()); u[16..32].copy_from_slice(&cam.view_proj().inverse().to_cols_array());
            u[32] = if self.taa_reset { 1.0 } else { 0.0 }; u[33] = 0.1; self.queue.write_buffer(&self.taa_buf, 0, bytemuck::cast_slice(&u)); }
        if !self.grass_tiles.is_empty() { self.queue.write_buffer(&self.grass_buf, 0, bytemuck::cast_slice(&self.grass_tiles)); }
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        let splits = cascade_splits(cam.z_far); let mut cu = [0f32; 64]; let mut cascade_mats = [Mat4::IDENTITY; CASCADES];
        for i in 0..CASCADES {
            let n = if i == 0 { cam.z_near } else { splits[i - 1] * 0.85 };
            let (m, texel, range) = cascade_frustum(cam, sun, n.min(splits[i] * 0.5), splits[i]); cascade_mats[i] = m;
            cu[i * 16..i * 16 + 16].copy_from_slice(&m.to_cols_array()); cu[48 + i * 4] = texel; cu[48 + i * 4 + 1] = range;
        }
        cu[60] = splits[0]; cu[61] = splits[1]; cu[62] = splits[2];
        self.queue.write_buffer(&self.cascade_buf, 0, bytemuck::cast_slice(&cu));
        for i in 0..CASCADES { let mut gi = g; gi.light_proj = cascade_mats[i].to_cols_array_2d(); self.queue.write_buffer(&self.shadow_globals[i], 0, bytemuck::bytes_of(&gi)); }
        let mut raws = vec![]; let mut ranges = vec![]; let mut glass_ranges = vec![]; let mut palette = vec![Mat4::IDENTITY.to_cols_array_2d()];
        // Visibility: an item is kept when its sphere touches the camera frustum or any shadow cascade (shadow casters can lie off screen); static items pick a LOD by size on screen.
        let main_fr = crate::cull::Frustum::from_view_proj(&cam.view_proj()); let cascade_fr: Vec<_> = cascade_mats.iter().map(crate::cull::Frustum::from_view_proj).collect();
        let state: Vec<Option<usize>> = items.iter().map(|d| {
            let Some(m) = self.meshes.get(d.mesh_id as usize) else { return None };
            if !d.skin.is_empty() { // skinned bodies animate outside their bind-pose bound: always drawn, simpler with distance
                if m.lods.is_empty() { return Some(0); } let at = (d.model * d.skin[0]).transform_point3(Vec3::Y); let far = at.distance(cam.eye) * (cam.fov_y * 0.5).tan() / 0.41; return Some((if far < 5.5 { 0 } else if far < 15.0 { 1 } else { 2 }).min(m.lods.len())); }
            let wb = m.bound.transformed(&d.model);
            if !(main_fr.sphere_visible(&wb) || cascade_fr.iter().any(|f| f.sphere_visible(&wb)) || self.lamp_slots.iter().flatten().any(|(p, r)| p.distance(wb.centre) < r + wb.radius)) { return None; }
            if m.cut { let r = wb.radius / wb.centre.distance(cam.eye).max(0.01); return Some((if r > 0.17 { 0 } else if r > 0.05 { 1 } else { 2 }).min(m.lods.len())); } // leaves thin out visibly, so plants change level on their own schedule
            Some(crate::cull::lod_for(wb.radius, wb.centre.distance(cam.eye), m.lods.len()))
        }).collect();
        self.stats = (items.len(), state.iter().filter(|s| s.is_some()).count(), state.iter().filter(|s| matches!(s, Some(l) if *l > 0)).count());
        // One instance run per (mesh, lod, submesh) so each imported material slot samples its own layer; translucent items get their own runs.
        let mut of_mesh: Vec<Vec<usize>> = vec![vec![]; self.meshes.len()]; for (k, d) in items.iter().enumerate() { if state[k].is_some() { of_mesh[d.mesh_id as usize].push(k); } }
        let mut bones_at = vec![0u32; items.len()];
        for pass_glass in [false, true] { for (mi, mesh) in self.meshes.iter().enumerate() {
            let mut per_lod = vec![];
            for lod in 0..=mesh.lods.len() {
                let mut per_sub = vec![];
                for (_, layer) in &mesh.subs {
                    let start = raws.len() as u32;
                    for d in of_mesh[mi].iter().filter(|k| is_translucent(&items[**k]) == pass_glass && state[**k] == Some(lod)).copied() { let (k, d) = (d, &items[d]);
                        let n = Mat4::from_mat3(glam::Mat3::from_mat4(d.model).inverse().transpose()).to_cols_array_2d();
                        let dqs = !d.skin.is_empty() && dqs_enabled();
                        let offset = if d.skin.is_empty() { 0 } else { let offset = palette.len() as u32;
                            if dqs { palette.extend(d.skin.iter().map(|m| crate::rigging::DualQuat::from_mat4(*m).encode())); }
                            else { palette.extend(d.skin.iter().map(|m| m.to_cols_array_2d())); }
                            bones_at[k] = offset; offset };
                        let mut params = MATERIALS.get(d.material_id as usize).unwrap_or(&MATERIALS[1]).params();
                        // Imported glTF layers carry baked factors and atlas UVs: no tiling, no extra roughness/metal scaling.
                        if let Some(l) = layer { params = [1.0, 1.0, 1.0, *l as f32]; }
                        raws.push(InstanceRaw { model: d.model.to_cols_array_2d(), normal: [n[0], n[1], n[2]], color: d.color, params, skin_info: [offset, surface_flags(d.mesh_id, d.material_id) | if dqs { DQS_FLAG } else { 0 }] });
                    }
                    per_sub.push(start..raws.len() as u32);
                }
                per_lod.push(per_sub);
            }
            if pass_glass { glass_ranges.push(per_lod); } else { ranges.push(per_lod); }
        } }
        // Each picture a lamp takes gets its own short list of things that it can see.
        let mut lraws: Vec<InstanceRaw> = vec![]; let mut lamp_runs: Vec<(usize, Vec<Vec<Vec<std::ops::Range<u32>>>>)> = vec![];
        let sphere = |k: usize| { let d = &items[k]; let b = self.meshes[d.mesh_id as usize].bound; if d.skin.is_empty() { b.transformed(&d.model) } else { let mut b = b; b.centre = d.model.transform_point3(d.skin[0].transform_point3(b.centre)); b.radius = b.radius.max(1.3); b } };
        let list = |lraws: &mut Vec<InstanceRaw>, seen: &[bool]| { let mut runs = vec![]; for (mi, mesh) in self.meshes.iter().enumerate() { let mut per_lod = vec![]; for lod in 0..=mesh.lods.len() { let mut per_sub = vec![]; for (_, layer) in &mesh.subs { let start = lraws.len() as u32;
                for k in of_mesh[mi].iter().copied().filter(|k| seen[*k] && state[*k] == Some(lod)) { let d = &items[k]; let mut params = [0.0; 4]; if let Some(l) = layer { params[3] = *l as f32; }
                    lraws.push(InstanceRaw { model: d.model.to_cols_array_2d(), normal: [[0.0; 4]; 3], color: d.color, params, skin_info: [bones_at[k], if !d.skin.is_empty() && dqs_enabled() { DQS_FLAG } else { 0 }] }); }
                per_sub.push(start..lraws.len() as u32); } per_lod.push(per_sub); } runs.push(per_lod); } runs };
        // Each step of the sun's shadow draws only what can fall into it.
        let sun_runs: Vec<_> = cascade_fr.iter().map(|f| { let seen: Vec<bool> = (0..items.len()).map(|k| state[k].is_some() && !is_translucent(&items[k]) && f.sphere_visible(&sphere(k))).collect(); list(&mut lraws, &seen) }).collect();
        for slot in due { let Some((at, reach)) = self.lamp_slots[slot] else { continue }; for (f, m) in lamp_faces(at, lamp_near(reach), reach).into_iter().enumerate() {
            let fr = crate::cull::Frustum::from_view_proj(&m); let mut gi = g; gi.light_proj = m.to_cols_array_2d(); self.queue.write_buffer(&self.lamp_globals[slot * 6 + f], 0, bytemuck::bytes_of(&gi));
            let seen: Vec<bool> = items.iter().enumerate().map(|(k, d)| { let Some(Some(_)) = state.get(k) else { return false }; if is_translucent(d) || d.material_id == material::GLOW_MATERIAL { return false; } let wb = sphere(k); wb.radius < 60.0 && wb.centre.distance(at) < reach + wb.radius && fr.sphere_visible(&wb) }).collect();
            let runs = list(&mut lraws, &seen);
            lamp_runs.push((slot * 6 + f, runs)); } }
        if lraws.len() > self.lamp_cap { self.lamp_cap = lraws.len().next_power_of_two(); self.lamp_inst = inst_buffer(&self.device, self.lamp_cap); } if !lraws.is_empty() { self.queue.write_buffer(&self.lamp_inst, 0, bytemuck::cast_slice(&lraws)); }
        if palette.len() > self.skin_cap {
            self.skin_cap = palette.len().next_power_of_two(); self.skin = skin_buffer(&self.device, self.skin_cap);
            self.bg = global_bg(&self.device, &self.global_layout, &self.globals, &self.skin);
        }
        self.queue.write_buffer(&self.skin, 0, bytemuck::cast_slice(&palette));
        if raws.len() > self.inst_cap { self.inst_cap = raws.len().next_power_of_two(); self.inst = inst_buffer(&self.device, self.inst_cap); }
        if !raws.is_empty() { self.queue.write_buffer(&self.inst, 0, bytemuck::cast_slice(&raws)); }
        if hud.len() > self.hud_cap { self.hud_cap = hud.len().next_power_of_two(); self.hud_buf = hud_buffer(&self.device, self.hud_cap); }
        if !hud.is_empty() { self.queue.write_buffer(&self.hud_buf, 0, bytemuck::cast_slice(hud)); }
        let mut enc = self.device.create_command_encoder(&Default::default());
        if gi_enabled() && !portrait {
            let cell = ((cam.eye.x - GI_DIMS.0 as f32 * 0.5 * GI_SPACING) / GI_SPACING).floor() as i32; let cellz = ((cam.eye.z - GI_DIMS.2 as f32 * 0.5 * GI_SPACING) / GI_SPACING).floor() as i32;
            let moved = self.gi_origin != Some((cell, cellz)); self.gi_origin = Some((cell, cellz));
            let origin = [cell as f32 * GI_SPACING, GI_Y0, cellz as f32 * GI_SPACING, GI_SPACING];
            let to_sun = -sun; let mut u = [0f32; 16]; u[..4].copy_from_slice(&origin); u[4..7].copy_from_slice(&[to_sun.x, to_sun.y, to_sun.z]); u[7] = mood.ambient;
            u[8..11].copy_from_slice(&sun_color); { let (a, b) = ground_look(); for i in 0..3 { u[13 + i] = if b[3] > 0.5 { (a[i] + b[i]) * 0.5 } else { -1.0 }; } } u[12] = if moved || self.taa_frame < 4 { 99.0 } else { (self.taa_frame % 4) as f32 };
            self.queue.write_buffer(&self.gi_u, 0, bytemuck::cast_slice(&u)); self.queue.write_buffer(&self.gi_grid, 0, bytemuck::cast_slice(&origin));
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("GI probes"), timestamp_writes: None });
            pass.set_pipeline(&self.gi_pipeline); pass.set_bind_group(0, &self.gi_bg, &[]); pass.dispatch_workgroups(GI_DIMS.0 / 4, GI_DIMS.1 / 4, GI_DIMS.2 / 4);
        } else { self.queue.write_buffer(&self.gi_grid, 0, bytemuck::cast_slice(&[0f32, 0.0, 0.0, 0.0])); }
        for (face, runs) in &lamp_runs {
            let bg = global_bg(&self.device, &self.global_layout, &self.lamp_globals[*face], &self.skin);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("lamp shadow"), color_attachments: &[], depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.lamp_depth[*face], depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }), ..Default::default() });
            pass.set_pipeline(&self.shadow_pipeline); pass.set_bind_group(0, &bg, &[]); pass.set_vertex_buffer(1, self.lamp_inst.slice(..)); draw_runs(&mut pass, &self.meshes, runs, Some(false));
            if self.meshes.iter().any(|m| m.cut) { pass.set_pipeline(&self.shadow_cut); pass.set_bind_group(1, &self.shadow_cut_bg, &[]); draw_runs(&mut pass, &self.meshes, runs, Some(true)); }
        }
        for ci in 0..CASCADES {
            let shadow_bg = global_bg(&self.device, &self.global_layout, &self.shadow_globals[ci], &self.skin);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("shadow cascade"), color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.shadow[ci],
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }), ..Default::default() });
            pass.set_pipeline(&self.shadow_pipeline); pass.set_bind_group(0, &shadow_bg, &[]); pass.set_vertex_buffer(1, self.lamp_inst.slice(..));
            draw_runs(&mut pass, &self.meshes, &sun_runs[ci], Some(false));
            if self.meshes.iter().any(|m| m.cut) { pass.set_pipeline(&self.shadow_cut); pass.set_bind_group(1, &self.shadow_cut_bg, &[]); draw_runs(&mut pass, &self.meshes, &sun_runs[ci], Some(true)); }
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("HDR main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.hdr, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }), store: wgpu::StoreOp::Store } }),
                    Some(wgpu::RenderPassColorAttachment {view:&self.transport.irradiance,resolve_target:None,ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),store:wgpu::StoreOp::Store}}),
                    Some(wgpu::RenderPassColorAttachment {view:&self.transport.albedo,resolve_target:None,ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),store:wgpu::StoreOp::Store}})],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }), ..Default::default() });
            pass.set_pipeline(&self.pipeline); pass.set_bind_group(0, &self.bg, &[]); pass.set_bind_group(1, &self.resources, &[]); pass.set_vertex_buffer(1, self.inst.slice(..));
            draw_runs(&mut pass, &self.meshes, &ranges, None);
            if !self.grass_tiles.is_empty() {
                pass.set_pipeline(&self.grass_pipeline); pass.set_bind_group(0, &self.bg, &[]); pass.set_bind_group(1, &self.resources, &[]); pass.set_bind_group(2, &self.grass_bg, &[]);
                pass.draw(0..3, 0..self.grass_tiles.len() as u32 * GRASS_STRIDE);
            }
        }
        self.transport.encode(&mut enc,&self.hdr);
        {
            let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor {label:Some("refracted eyes and glass"),
                color_attachments:&[Some(wgpu::RenderPassColorAttachment {view:&self.hdr,resolve_target:None,ops:wgpu::Operations {load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],
                depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment {view:&self.depth,depth_ops:None,stencil_ops:None}),..Default::default()});
            pass.set_bind_group(0,&self.bg,&[]);pass.set_bind_group(1,&self.resources,&[]);pass.set_bind_group(2,&self.transport.optical_bg,&[]);pass.set_vertex_buffer(1,self.inst.slice(..));
            pass.set_pipeline(&self.glass_pipeline);
            draw_runs(&mut pass, &self.meshes, &glass_ranges, None);
        }
        if self.vfx.spawned > 0 {
            let fwd = (cam.target - cam.eye).normalize_or_zero(); let right = fwd.cross(cam.up).normalize_or_zero(); let upv = right.cross(fwd);
            self.queue.write_buffer(&self.pt_u, 0, bytemuck::cast_slice(&[right.x, right.y, right.z, 0.0, upv.x, upv.y, upv.z, 0.0, cam.z_near, cam.z_far, 0.6, self.time]));
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("particles"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.hdr, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } }),
                    Some(wgpu::RenderPassColorAttachment { view: &self.cov, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.depth, depth_ops: None, stencil_ops: None }), ..Default::default() });
            pass.set_pipeline(&self.pt_draw); pass.set_bind_group(0, &self.bg, &[]); pass.set_bind_group(1, &self.pt_bg, &[]); pass.draw(0..6, 0..crate::particles::MAX_PARTICLES as u32);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("SSAO"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.ao, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store } })], ..Default::default() });
            pass.set_pipeline(&self.ssao_pipeline); pass.set_bind_group(0, &self.ssao_bg, &[]); pass.draw(0..3, 0..1);
        }
        let tone_source = if taa_on {
            let f = self.taa_flip; let out = 1 - f;
            { let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("TAA resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.taa_tex[out], resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })], ..Default::default() });
              pass.set_pipeline(&self.taa_pipeline); pass.set_bind_group(0, &self.taa_bg[f], &[]); pass.draw(0..3, 0..1); }
            self.taa_flip = out; self.taa_reset = false; self.taa_prev_vp = cam.view_proj(); &self.taa_tone_bg[out]
        } else { self.taa_reset = true; &self.tone_bg };
        self.taa_frame = self.taa_frame.wrapping_add(1);
        let scaled = self.out_size != self.vp_size;
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("tone mapping"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: if scaled { &self.low } else { target }, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() });
            pass.set_pipeline(&self.tone_pipeline); pass.set_bind_group(0, tone_source, &[]); pass.draw(0..3, 0..1);
            if !scaled && !hud.is_empty() { pass.set_pipeline(&self.hud_pipeline); pass.set_vertex_buffer(0, self.hud_buf.slice(..)); pass.draw(0..hud.len() as u32, 0..1); }
        }
        if scaled {
            self.queue.write_buffer(&self.up_buf, 0, bytemuck::cast_slice(&[self.out_size.0 as f32, self.out_size.1 as f32, 0.35f32, 0.0]));
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("upscale"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() });
            pass.set_pipeline(&self.up_pipeline); pass.set_bind_group(0, &self.up_bg, &[]); pass.draw(0..3, 0..1);
            if !hud.is_empty() { pass.set_pipeline(&self.hud_pipeline); pass.set_vertex_buffer(0, self.hud_buf.slice(..)); pass.draw(0..hud.len() as u32, 0..1); }
        }
        self.queue.submit(Some(enc.finish()));
    }
}
/// Light mode for browsers and phones: the studio character (1.4 M vertices, minutes to build) and the showcase meshes are replaced by small stand-ins.
/// Always on in the wasm build; `SAILOR_LITE=1` turns it on natively so it can be tested here.
/// True when every person in the running game is an actor: then the old studio character (minutes of mesh work) is never on screen and a stand-in fills its slot.
static ACTORS_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_actors_only(y: bool) { ACTORS_ONLY.store(y, std::sync::atomic::Ordering::Relaxed); }
fn plain_people() -> bool { lite() || ACTORS_ONLY.load(std::sync::atomic::Ordering::Relaxed) }
pub fn lite() -> bool { cfg!(target_arch = "wasm32") || crate::envx::var("SAILOR_LITE").as_deref() == Ok("1") }
fn lite_character() -> (crate::character::Assembly, crate::character::Assembly) {
    let (vertices, indices) = crate::mesh_gen::extract_humanoid_at(false, 0.045);
    let mut body = crate::character::Assembly::default();
    body.parts.push(crate::character::Part { name: "body".into(), joint: 0, pivot: [0.0; 3], first_vertex: 0, vertex_count: vertices.len() as u32, first_index: 0, index_count: indices.len() as u32 });
    // The cornea slot must not be empty (zero-size GPU buffers are invalid): one degenerate triangle.
    let mut eye = crate::character::Assembly::default(); let v0 = vertices[0];
    eye.vertices = vec![v0; 3]; eye.indices = vec![0, 1, 2];
    body.vertices = vertices; body.indices = indices;
    (body, eye)
}
pub struct Renderer { surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration, pub scene: Scene, pub camera: Camera }

impl Renderer {
    pub fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window).expect("surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })).expect("no GPU adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: crate::texpress::features(&adapter), ..Default::default() }, None)).expect("device");
        let (w, h) = (size.width.max(1), size.height.max(1));
        let mut config = surface.get_default_config(&adapter, w, h).expect("config");
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.view_formats = vec![config.format.add_srgb_suffix()];
        surface.configure(&device, &config);
        let scene = Scene::new(device, queue, config.format.add_srgb_suffix(), w, h);
        Self { surface, config, scene, camera: Camera::new(w as f32 / h as f32) }
    }
    /// Browser constructor: draws into a canvas; async because the web has no blocking GPU setup.
    #[cfg(target_arch = "wasm32")]
    pub async fn from_canvas(canvas: web_sys::HtmlCanvasElement) -> Result<Self, String> {
        let (w, h) = (canvas.width().max(1), canvas.height().max(1));
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(|e| format!("surface: {e}"))?;
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() }).await
            .ok_or("This browser has no WebGPU. Try Chrome or Safari 26 or newer.")?;
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), required_features: crate::texpress::features(&adapter), ..Default::default() }, None).await.map_err(|e| format!("device: {e}"))?;
        device.on_uncaptured_error(Box::new(|e| crate::web::report(&format!("GPU error: {e}"))));
        { let i = adapter.get_info(); crate::web::report(&format!("gpu: {} / {:?} / {}", i.name, i.backend, i.driver)); }
        let mut config = surface.get_default_config(&adapter, w, h).ok_or("no surface config")?;
        crate::web::report(&format!("surface format {:?}, {w}x{h}", config.format));
        config.present_mode = wgpu::PresentMode::AutoVsync;
        // A browser canvas is never an sRGB format, so draw through an sRGB view of it: without this every picture comes out dark and harsh.
        config.view_formats = vec![config.format.add_srgb_suffix()];
        surface.configure(&device, &config);
        let scene = Scene::new(device, queue, config.format.add_srgb_suffix(), w, h);
        Ok(Self { surface, config, scene, camera: Camera::new(w as f32 / h as f32) })
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 { return; }
        self.config.width = w; self.config.height = h;
        self.surface.configure(&self.scene.device, &self.config);
        self.scene.resize(w, h);
        self.camera.aspect = w as f32 / h as f32;
    }
    pub fn render(&mut self, items: &[DrawItem], hud: &crate::hud::HudState) {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(e) => { #[cfg(target_arch = "wasm32")] crate::web::report(&format!("get_current_texture failed: {e:?}")); self.surface.configure(&self.scene.device, &self.config); return; }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.config.format.add_srgb_suffix()), ..Default::default() });
        let verts = hud.layout(self.config.width, self.config.height);
        self.scene.draw(&view, &self.camera, items, &verts);
        frame.present();
    }
}

/// Render one frame offscreen and save it as PNG. Works on software adapters (lavapipe/llvmpipe).
/// `SAILOR_SUPERSAMPLE=n` (1..4) renders captures at n× resolution and box-filters them down — anti-aliasing for
/// sub-pixel detail such as hair fibres and lashes.
pub fn supersample() -> u32 { crate::envx::var("SAILOR_SUPERSAMPLE").ok().and_then(|s| s.parse().ok()).unwrap_or(1).clamp(1, 4) }
fn to_linear(c: u8) -> f32 { let c = c as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn to_srgb(l: f32) -> u8 { let c = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }; (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8 }
/// Averages each s×s block of an sRGB RGBA image in linear light.
pub fn downsample(px: &[u8], w: u32, h: u32, s: u32) -> Vec<u8> {
    if s == 1 { return px.to_vec(); }
    let (ow, oh) = (w / s, h / s); let mut out = vec![0u8; (ow * oh * 4) as usize]; let n = (s * s) as f32;
    for y in 0..oh { for x in 0..ow { let mut acc = [0f32; 4];
        for dy in 0..s { for dx in 0..s { let i = (((y * s + dy) * w + x * s + dx) * 4) as usize;
            for c in 0..3 { acc[c] += to_linear(px[i + c]); } acc[3] += px[i + 3] as f32; } }
        let o = ((y * ow + x) * 4) as usize; for c in 0..3 { out[o + c] = to_srgb(acc[c] / n); } out[o + 3] = (acc[3] / n + 0.5) as u8; } }
    out
}
/// Off-screen renderer that stays alive between frames: stills, film strips and the judge all draw through it.
pub struct Offscreen { scene: Scene, tex: wgpu::Texture, buf: wgpu::Buffer, w: u32, h: u32, ss: u32, pub adapter: String, warm: bool }
impl Offscreen {
    pub fn new(ow: u32, oh: u32) -> Result<Self, String> {
        if ow == 0 || oh == 0 { return Err("screenshot dimensions must be positive".into()); }
        let ss = supersample(); let (w, h) = (ow * ss, oh * ss);
        let adapter = pollster::block_on(wgpu::Instance::default().request_adapter(&Default::default())).ok_or("no adapter (install a Vulkan/GL driver, e.g. Mesa lavapipe)")?;
        let info = adapter.get_info();
        if std::env::args().any(|a| a == "--require-hardware") { verify_hardware(info.device_type)?; }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: crate::texpress::features(&adapter), ..Default::default() }, None)).map_err(|e| e.to_string())?;
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("shot"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
        let row = (w * 4).div_ceil(256) * 256;
        let buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        Ok(Self { scene: Scene::new(device, queue, format, w, h), tex, buf, w, h, ss, adapter: format!("{} ({:?})", info.name, info.backend), warm: false })
    }
    /// The live particle system, for game effects.
    pub fn vfx(&mut self) -> &mut crate::particles::ParticleSystem { &mut self.scene.vfx }
    /// Draws one frame and returns it as RGBA.
    pub fn frame(&mut self, cam: &Camera, items: &[DrawItem], hud: &[HudVertex], time: f32, lights: &[LocalLight]) -> Result<Vec<u8>, String> {
        let (w, h) = (self.w, self.h); let scene = &mut self.scene; scene.time = time; scene.lights = lights.to_vec(); let view = self.tex.create_view(&Default::default());
        if !self.warm { self.warm = true; if let Ok(v) = crate::envx::var("SAILOR_VFX_DEMO") { let n: Vec<f32> = v.split(',').filter_map(|p| p.trim().parse().ok()).collect(); // "x,z[,scale]": a campfire, simulated for a few seconds first
            if n.len() >= 2 { let pos = Vec3::new(n[0], crate::terrain::height(n[0], n[1]), n[1]); let sc = n.get(2).copied().unwrap_or(1.0); for _ in 0..150 { scene.vfx.campfire(pos, sc, 1.0 / 30.0); scene.simulate_vfx(1.0 / 30.0); } } } }
        // SAILOR_TAA_FRAMES=N renders N frames of the same view so temporal anti-aliasing can converge before the capture.
        for _ in 0..crate::envx::var("SAILOR_TAA_FRAMES").ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1).clamp(1, 32) { scene.draw(&view, cam, items, hud); }
        if std::env::var_os("SAILOR_STATS").is_some() { eprintln!("STATS items submitted {} drawn {} coarser-LOD {}", scene.stats.0, scene.stats.1, scene.stats.2); }
        let row = (w * 4).div_ceil(256) * 256; let mut enc = scene.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo { texture: &self.tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &self.buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        scene.queue.submit(Some(enc.finish()));
        let slice = self.buf.slice(..); let (sender, receiver) = std::sync::mpsc::channel(); slice.map_async(wgpu::MapMode::Read, move |result| { let _ = sender.send(result); });
        scene.device.poll(wgpu::Maintain::Wait); receiver.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        { let data = slice.get_mapped_range(); for y in 0..h as usize { px.extend_from_slice(&data[y * row as usize..y * row as usize + (w * 4) as usize]); } }
        self.buf.unmap(); Ok(downsample(&px, w, h, self.ss))
    }
}
pub fn write_png(path: &str, w: u32, h: u32, px: &[u8]) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?; let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h); enc.set_color(png::ColorType::Rgba); enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(px)).map_err(|e| e.to_string())
}
pub fn screenshot(path: &str, ow: u32, oh: u32, cam: &Camera, items: &[DrawItem], hud: &[HudVertex], time: f32, lights: &[LocalLight]) -> Result<String, String> {
    let mut o = Offscreen::new(ow, oh)?; let px = o.frame(cam, items, hud, time, lights)?; write_png(path, ow, oh, &px)?; Ok(o.adapter)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supersampled_captures_average_in_linear_light() {
        // A black/white 2×2 checker averages to mid-grey in linear light (sRGB 188), not 128.
        let px = [0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255];
        let o = downsample(&px, 2, 2, 2); assert_eq!(o.len(), 4); assert!((o[0] as i32 - 188).abs() <= 1 && o[3] == 255, "{o:?}");
        assert_eq!(downsample(&px, 2, 2, 1), px.to_vec());
    }
    #[test]
    fn shader_modules_parse_and_validate() {
        for source in [include_str!("shader.wgsl"), include_str!("tonemap.wgsl"), include_str!("hud.wgsl"), include_str!("ssao.wgsl"), include_str!("subsurface.wgsl"), include_str!("taa.wgsl"), include_str!("upscale.wgsl")] {
            let module = naga::front::wgsl::parse_str(source).expect("WGSL parses");
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                .validate(&module).expect("WGSL is valid");
        }
    }
    #[test]
    fn gpu_layout_matches_shader_offsets() {
        assert_eq!(std::mem::size_of::<Globals>(), 656 + 8 * 48 + MAX_PAVED * 16);
        assert_eq!(std::mem::offset_of!(Globals, light_count), 208);
        assert_eq!(std::mem::offset_of!(Globals, lights), 224);
        assert_eq!(std::mem::size_of::<GpuLight>(), 48);
        assert_eq!(std::mem::offset_of!(Globals, light_proj), 64);
        // Shadows reach the hills around wherever the camera looks, not just the arena.
        let sun = SUN_DIR.normalize();
        for focus in [Vec3::ZERO, Vec3::new(40.0, 2.0, -30.0)] {
            let m = shadow_frustum(focus, sun);
            for d in [Vec3::new(45.0, 0.0, 0.0), Vec3::new(-45.0, 8.0, 0.0), Vec3::new(0.0, 12.0, 45.0), Vec3::new(30.0, -3.0, -30.0)] {
                let p = m.project_point3(focus + d);
                assert!(p.x.abs() <= 1.0 && p.y.abs() <= 1.0 && (0.0..=1.0).contains(&p.z), "{focus} {d} {p}");
            }
        }
        assert_eq!(std::mem::offset_of!(Globals, eye), 192);
        assert_eq!(std::mem::size_of::<Vertex>(), 80);
        assert_eq!(std::mem::offset_of!(Vertex, joints), 48);
        assert_eq!(std::mem::offset_of!(Vertex, weights), 64);
        assert_eq!(std::mem::size_of::<InstanceRaw>(), 152);
        assert_eq!(std::mem::offset_of!(InstanceRaw, normal), 64);
        assert_eq!(std::mem::offset_of!(InstanceRaw, color), 112);
        assert_eq!(std::mem::offset_of!(InstanceRaw, params), 128);
        assert_eq!(std::mem::offset_of!(InstanceRaw, skin_info), 144);
    }
    #[test]
    fn zero_sized_capture_fails_before_requesting_gpu() {
        assert!(screenshot("unused.png", 0, 720, &Camera::new(1.0), &[], &[], 0.0, &[]).is_err());
    }
    #[test]
    fn character_optical_pass_draws_after_portrait_and_landscape_resizes() {
        let instance=wgpu::Instance::default();
        let adapter=pollster::block_on(instance.request_adapter(&Default::default())).expect("Vulkan adapter for render validation");
        let (device,queue)=pollster::block_on(adapter.request_device(&Default::default(),None)).expect("test device");
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut scene=Scene::new(device,queue,wgpu::TextureFormat::Rgba8UnormSrgb,64,64);
        let rig=crate::animation::Rig::humanoid_for(&crate::character::CharacterParams::selected());
        let item=DrawItem {mesh_id:HUMANOID_MESH,material_id:1,model:Mat4::IDENTITY,color:[1.0;4],skin:rig.skin_matrices.clone()};
        for (w,h) in [(64,64),(32,64),(96,32)] {
            scene.resize(w,h);
            let dest=texture_view(&scene.device,"resized character",w,h,wgpu::TextureFormat::Rgba8UnormSrgb,wgpu::TextureUsages::RENDER_ATTACHMENT);
            let mut camera=Camera::new(w as f32/h as f32);camera.eye=Vec3::new(0.2,1.65,-1.0);camera.target=Vec3::new(0.0,1.65,0.0);
            scene.draw(&dest,&camera,std::slice::from_ref(&item),&[]);
            scene.device.poll(wgpu::Maintain::Wait);
        }
        assert!(pollster::block_on(scene.device.pop_error_scope()).is_none(),"resized diffusion and eye attachments stay compatible");
    }
}
#[cfg(test)]
mod post_tests {
    use super::*;
    #[test] fn cascades_contain_their_camera_frustum_slice_and_get_coarser() {
        let cam = Camera { eye: Vec3::new(3.0, 2.0, -4.0), target: Vec3::new(30.0, 0.0, 20.0), up: Vec3::Y, fov_y: 60f32.to_radians(), aspect: 16.0 / 9.0, z_near: 0.1, z_far: 400.0, ortho_h: None };
        let sun = SUN_DIR.normalize(); let splits = cascade_splits(cam.z_far); let mut last = 0.0;
        for i in 0..CASCADES {
            let n = if i == 0 { cam.z_near } else { splits[i - 1] * 0.85 };
            let (m, texel, _) = cascade_frustum(&cam, sun, n.min(splits[i] * 0.5), splits[i]);
            assert!(texel > last, "cascade {i} must cover more world per texel"); last = texel;
            let fwd = (cam.target - cam.eye).normalize(); let right = fwd.cross(Vec3::Y).normalize(); let up = right.cross(fwd);
            let (th, tw) = ((cam.fov_y * 0.5).tan(), (cam.fov_y * 0.5).tan() * cam.aspect);
            for d in [n.min(splits[i] * 0.5) + 0.01, splits[i] - 0.01] { for (sx, sy) in [(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (0.0, 0.0)] {
                let q = m.project_point3(cam.eye + fwd * d + right * (sx * tw * d) + up * (sy * th * d));
                assert!(q.x.abs() <= 1.001 && q.y.abs() <= 1.001 && (0.0..=1.0).contains(&q.z), "cascade {i} d {d} corner {sx},{sy} -> {q}");
            } }
        }
    }
    #[test] fn render_scale_shrinks_the_internal_target_but_never_to_zero() {
        let (w, h) = scaled_size(1280, 720); let s = render_scale(); assert!((0.4..=1.0).contains(&s));
        assert!(w <= 1280 && h <= 720 && w >= 1 && h >= 1); assert_eq!(scaled_size(1, 1).0, 1);
    }
    #[test] fn gi_sh_convention_gives_unit_irradiance_for_a_uniform_sky() {
        // Mirrors gi.wgsl (projection) and shader.wgsl gi_irradiance (evaluation): constant radiance 1 must come back as 1 for any normal.
        let n_rays = 32; let w = 4.0 * std::f32::consts::PI / n_rays as f32; let (y0, y1) = (0.282095 * w, 0.488603 * w);
        let (mut c0, mut c) = (0.0f32, Vec3::ZERO);
        for k in 0..n_rays { let z = 1.0 - (k as f32 * 2.0 + 1.0) / n_rays as f32; let r = (1.0 - z * z).sqrt(); let ph = k as f32 * 2.399963; let d = Vec3::new(r * ph.cos(), z, r * ph.sin()); c0 += y0; c += d * y1; }
        for n in [Vec3::Y, Vec3::X, Vec3::new(0.3, -0.5, 0.8).normalize()] { let e = 0.282095 * c0 + 0.666667 * c.dot(n); assert!((e - 1.0).abs() < 0.03, "{n}: {e}"); }
        // A sky-only-from-above radiance field lights up-facing normals more than down-facing ones.
        let (mut c0, mut c) = (0.0f32, Vec3::ZERO);
        for k in 0..n_rays { let z = 1.0 - (k as f32 * 2.0 + 1.0) / n_rays as f32; let r = (1.0 - z * z).sqrt(); let ph = k as f32 * 2.399963; let d = Vec3::new(r * ph.cos(), z, r * ph.sin()); let l = if d.y > 0.0 { 1.0 } else { 0.0 }; c0 += y0 * l; c += d * y1 * l; }
        assert!(0.282095 * c0 + 0.666667 * c.y > 0.282095 * c0 - 0.666667 * c.y + 0.5);
    }
    #[test] fn taa_jitter_is_a_centred_subpixel_pattern_that_repeats_every_eight_frames() {
        let (w, h) = (1280u32, 720u32); let pts: Vec<_> = (0..8).map(|n| taa_jitter(n, w, h)).collect();
        for (x, y) in &pts { assert!(x.abs() <= 1.0 / w as f32 + 1e-6 && y.abs() <= 1.0 / h as f32 + 1e-6, "within half a pixel: {x} {y}"); }
        let (mx, my) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1)); assert!((mx / 8.0).abs() < 2e-4 && (my / 8.0).abs() < 2e-4, "unbiased: {mx} {my}");
        for i in 0..8 { for j in i + 1..8 { assert!(pts[i] != pts[j], "samples {i} and {j} differ"); } } assert_eq!(taa_jitter(3, w, h), taa_jitter(11, w, h));
    }
    #[test] fn post_globals_match_wgsl_layout() { assert_eq!(std::mem::size_of::<PostGlobals>(), 272); assert_eq!(std::mem::offset_of!(PostGlobals, ao), 160); assert_eq!(std::mem::offset_of!(PostGlobals, prev_view_proj), 192); assert_eq!(std::mem::offset_of!(PostGlobals, lens), 256); }
    #[test] fn surfaces_get_clearcoat_and_foliage_flags() {
        assert_eq!(surface_flags(4, 4) & 255, 255); assert!(surface_flags(2, 2) & 255 > 0);
        assert_eq!(surface_flags(0, 0), 0); assert_eq!(surface_flags(crate::terrain::CANOPY_MESH, 0), 256);
        let (n, l) = gpu_lights(&[LocalLight::point(Vec3::ONE, Vec3::X, 2.0, 3.0); MAX_LIGHTS + 4]); assert_eq!(n[0], MAX_LIGHTS as f32); assert_eq!(l[MAX_LIGHTS - 1].pos_radius, [1.0, 1.0, 1.0, 3.0]);
    }
    #[test] fn sky_is_finite_and_brighter_at_sun() {
        let sun = Vec3::new(-0.4, -1.0, -0.3);
        for y in -10..=10 { for x in -10..=10 { let c = sky_radiance(Vec3::new(x as f32, y as f32 * 0.5, 1.0), sun); assert!(c.is_finite() && c.min_element() >= 0.0); } }
        let at_sun = sky_radiance(-sun, sun); let away = sky_radiance(Vec3::new(0.4, 0.3, 0.3), sun);
        assert!(at_sun.length() > 10.0 * away.length());
        assert!(sky_radiance(Vec3::Y, sun).z > sky_radiance(Vec3::Y, sun).x, "zenith is blue");
        assert!(sky_radiance(-Vec3::Y, sun).length() < sky_radiance(Vec3::new(0.0, 0.05, 1.0), sun).length(), "ground darker than horizon");
    }
    #[test] fn reflection_map_is_generated_from_the_sky() {
        let sun = SUN_DIR;
        for face in 0..6 { for y in (0..ENV_SIZE).step_by(5) { for x in (0..ENV_SIZE).step_by(5) {
            let d = cube_dir(face, x, y, ENV_SIZE);
            assert_eq!(env_texel(d, 0, sun), sky_radiance(d, sun).min(Vec3::splat(64.0)), "mip 0 is the sky itself");
            for m in 1..ENV_MIPS { let c = env_texel(d, m, sun); assert!(c.is_finite() && c.min_element() >= 0.0); }
        } } }
        // Blurred mips keep the sky's character: blue zenith, darker ground, a sun lobe that widens with roughness.
        let up = env_texel(Vec3::Y, 3, sun); assert!(up.z > up.x);
        assert!(env_texel(-Vec3::Y, 3, sun).length() < env_texel(Vec3::new(0.0, 0.3, 1.0), 3, sun).length());
        let near_sun = (-sun).normalize().lerp(Vec3::Y, 0.25).normalize();
        let away = Vec3::new(-near_sun.x, near_sun.y, -near_sun.z);
        assert!(env_texel(near_sun, 2, sun).length() > 1.2 * env_texel(away, 2, sun).length(), "rough mips keep the sun glow lobe");
        assert!(env_texel(Vec3::X, 5, sun).distance(env_texel(Vec3::X, 4, sun)) < 1.0, "top mips are smooth");
        assert_eq!(f16_bits(1.0), 0x3c00); assert_eq!(f16_bits(0.5), 0x3800); assert_eq!(f16_bits(-2.0), 0xc000);
    }
    #[test] fn tonemap_shader_validates() {
        let m = naga::front::wgsl::parse_str(include_str!("tonemap.wgsl")).expect("parse");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&m).expect("valid");
    }
}

/// Items whose colour alpha is below 1 render in the blended glass pass and cast no sun shadow.
pub fn is_translucent(d: &DrawItem) -> bool { d.color[3] < 0.99 }

/// A strict hardware validation may never silently use a software or unidentified adapter.
fn verify_hardware(device_type: wgpu::DeviceType) -> Result<(), String> {
    match device_type {
        wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu => Ok(()),
        _ => Err("Real GPU verification unavailable: selected adapter is not a physical discrete/integrated GPU".into()),
    }
}
#[cfg(test)]
mod hardware_tests {
    use super::*;
    #[test] fn portrait_sun_back_lights_the_subject_from_above_left() {
        let (eye, target) = (Vec3::new(0.0, 1.6, 2.0), Vec3::new(0.0, 1.6, 0.0)); let d = portrait_sun(eye, target);
        assert!(d.z > 0.2 && d.y < -0.5 && d.x > 0.2, "travels toward the camera, downward, left to right: {d}");
    }
    #[test] fn hardware_verification_rejects_software_and_unidentified_adapters() {
        for t in [wgpu::DeviceType::Cpu,wgpu::DeviceType::Other,wgpu::DeviceType::VirtualGpu] { assert!(verify_hardware(t).is_err()); }
    }
    #[test] fn hardware_verification_accepts_physical_gpu_adapters() {
        for t in [wgpu::DeviceType::DiscreteGpu,wgpu::DeviceType::IntegratedGpu] { assert!(verify_hardware(t).is_ok()); }
    }
}

#[cfg(test)]
mod lamp_tests {
    use super::*;
    /// The shader works out face and place by hand; this is the same sum, checked against the pictures' own matrices.
    #[test] fn the_shader_looks_up_lamp_shadows_where_the_pictures_drew_them() {
        let (at, near, reach) = (Vec3::new(3.0, 2.5, -7.0), lamp_near(14.0), 14.0f32); let m = lamp_faces(at, near, reach); let src = include_str!("shader.wgsl"); assert!(src.contains(&format!("const LAMP_ZOOM: f32 = {LAMP_ZOOM:?}")));
        for k in 0..500 { let (a, b) = (k as f32 * 2.39996, 1.0 - 2.0 * (k as f32 + 0.5) / 500.0); let r = (1.0 - b * b).sqrt(); let v = Vec3::new(r * a.cos(), b, r * a.sin()) * (1.0 + (k % 9) as f32); let w = v.abs();
            let (face, ma, q) = if w.x >= w.y && w.x >= w.z { (if v.x > 0.0 { 0 } else { 1 }, w.x, (if v.x > 0.0 { v.z } else { -v.z }, v.y)) } else if w.y >= w.z { (if v.y > 0.0 { 2 } else { 3 }, w.y, (if v.y > 0.0 { v.x } else { -v.x }, v.z)) } else { (if v.z > 0.0 { 4 } else { 5 }, w.z, (if v.z > 0.0 { -v.x } else { v.x }, v.y)) };
            let c = m[face] * (at + v).extend(1.0); let p = c.truncate() / c.w; assert!((p.x - q.0 / ma * LAMP_ZOOM).abs() < 1e-3 && (p.y - q.1 / ma * LAMP_ZOOM).abs() < 1e-3, "face {face} {v}: {p} {q:?}"); assert!((p.z - reach / (reach - near) * (1.0 - near / ma)).abs() < 1e-3); }
    }
}
