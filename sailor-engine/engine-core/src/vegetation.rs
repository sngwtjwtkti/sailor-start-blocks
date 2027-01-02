//! Grass: every terrain tile near the camera is planted with hundreds to thousands of bent blades, scattered deterministically
//! (same tile -> same blades) only where the terrain splat says "grass". Blade count falls and blade size grows with tile level so
//! far meadows still read as green carpet. Wind and the tip-light gradient are done in the shader (material GRASS_MATERIAL).
//! Honest limit: blades are baked into per-tile meshes (3 vertices each); true GPU-instanced grass would reach several times more.
use crate::{mesh::Vertex, terrain, terrain_lod::TileKey};
use glam::Vec3;

pub const MAX_GRASS_LEVEL: u8 = 2;
/// Blades per square metre by tile level (0 = under the player).
pub fn density(level: u8) -> f32 { match level { 0 => 6.0, 1 => 2.0, 2 => 0.5, _ => 0.0 } }
pub fn blade_count(k: TileKey) -> usize { (density(k.level) * k.size() * k.size()) as usize }

fn hash(mut h: u32) -> u32 { h ^= h >> 16; h = h.wrapping_mul(0x7feb352d); h ^= h >> 15; h = h.wrapping_mul(0x846ca68b); h ^ (h >> 16) }
fn rnd(seed: u32, n: u32) -> f32 { (hash(seed ^ n.wrapping_mul(0x9e3779b9)) & 0xffffff) as f32 / 16_777_216.0 }
fn tile_seed(k: TileKey) -> u32 { hash((k.x as u32).wrapping_mul(73856093) ^ (k.z as u32).wrapping_mul(19349663) ^ (k.level as u32).wrapping_mul(83492791)) }

/// How strongly grass grows at (x, z): the terrain's grass weight, zero under water and on steep ground.
pub fn grass_weight(x: f32, z: f32) -> f32 {
    let h = terrain::height(x, z); if h < terrain::WATER_LEVEL + 0.35 { return 0.0; }
    let slope = 1.0 - terrain::normal(x, z).y; terrain::splat_weights(h, slope, terrain::moisture(x, z))[0] * (1.0 - terrain::wear(x, z))
}

pub fn grass_mesh(k: TileKey) -> Option<(Vec<Vertex>, Vec<u32>)> {
    let n = blade_count(k); if n == 0 { return None; }
    let (x0, z0) = k.origin(); let size = k.size(); let seed = tile_seed(k);
    let grow = 1.0 + 0.9 * k.level as f32; // coarse tiles use bigger blades so the carpet stays dense
    let mut vs: Vec<Vertex> = Vec::with_capacity(n * 3); let mut is: Vec<u32> = Vec::with_capacity(n * 3);
    for b in 0..n as u32 {
        let (x, z) = (x0 + rnd(seed, b * 8) * size, z0 + rnd(seed, b * 8 + 1) * size);
        if rnd(seed, b * 8 + 2) > grass_weight(x, z) { continue; }
        let y = terrain::height(x, z);
        let ang = rnd(seed, b * 8 + 3) * std::f32::consts::TAU; let (sa, ca) = ang.sin_cos(); let side = Vec3::new(ca, 0.0, sa); let front = Vec3::new(-sa, 0.0, ca);
        let height = (0.22 + 0.45 * rnd(seed, b * 8 + 4)) * grow; let width = 0.035 * grow * (0.7 + 0.6 * rnd(seed, b * 8 + 5));
        let bend = (0.25 + 0.5 * rnd(seed, b * 8 + 6)) * height; let tint = rnd(seed, b * 8 + 7) * 0.4;
        let base = Vec3::new(x, y - 0.03, z); let tip = base + Vec3::Y * height + front * bend;
        let n_up = (Vec3::Y * 0.8 + front * 0.2).normalize(); let i0 = vs.len() as u32;
        let mk = |p: Vec3, t: f32| Vertex { pos: p.into(), normal: n_up.into(), uv: [tint, t], tangent: [side.x, side.y, side.z, 1.0], joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] };
        vs.push(mk(base - side * width, 0.0)); vs.push(mk(base + side * width, 0.0)); vs.push(mk(tip, 1.0)); is.extend([i0, i0 + 1, i0 + 2]);
    }
    if vs.is_empty() { None } else { Some((vs, is)) }
}

/// Trees, bushes and rocks for one tile. Placement is a jittered grid in WORLD cells, so a plant never depends on which tile asks for it
/// and tiles of different levels agree. The old arena (inside |x|,|z| < 78) keeps its hand-scattered set from `terrain::scatter`.
pub fn plants(k: TileKey) -> Vec<terrain::Plant> {
    if k.level > MAX_GRASS_LEVEL { return vec![]; }
    let cell = [6.0f32, 9.0, 14.0][k.level as usize]; let grow = 1.0 + 0.25 * k.level as f32;
    let (x0, z0) = k.origin(); let size = k.size(); let mut out = vec![];
    let (ci0, ci1) = ((x0 / cell).floor() as i32, ((x0 + size) / cell).ceil() as i32); let (cj0, cj1) = ((z0 / cell).floor() as i32, ((z0 + size) / cell).ceil() as i32);
    for j in cj0..cj1 { for i in ci0..ci1 {
        let seed = hash((i as u32).wrapping_mul(2246822519) ^ (j as u32).wrapping_mul(3266489917) ^ 0x51ed270b);
        let (x, z) = ((i as f32 + rnd(seed, 1)) * cell, (j as f32 + rnd(seed, 2)) * cell);
        if x < x0 || x >= x0 + size || z < z0 || z >= z0 + size || x.abs().max(z.abs()) < 78.0 { continue; }
        let h = terrain::height(x, z); if h < terrain::WATER_LEVEL + 0.35 { continue; }
        let w = terrain::splat_weights(h, 1.0 - terrain::normal(x, z).y, terrain::moisture(x, z)); let roll = rnd(seed, 3);
        let kind = if w[2] > 0.5 { if roll < 0.35 { 2 } else { continue } }
            else if w[0] > 0.45 && w[3] < 0.2 { if roll < 0.55 { 0 } else if roll < 0.8 { 1 } else { continue } }
            else if roll < 0.15 { 2 } else { continue };
        out.push(terrain::Plant { pos: Vec3::new(x, h, z), scale: (0.75 + rnd(seed, 4) * 0.6) * grow, kind, tint: rnd(seed, 5) });
    } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn find_grassy(level: u8) -> TileKey { for x in 0..40 { for z in 0..40 { let k = TileKey { x: x - 20, z: z - 20, level }; let c = k.center(); if grass_weight(c.x, c.z) > 0.9 && terrain::height(c.x, c.z) > 0.5 { return k; } } } panic!("no grassy tile") }
    #[test] fn density_falls_with_level_and_a_scene_holds_hundreds_of_thousands_of_blades() {
        assert!(density(0) > density(1) && density(1) > density(2) && density(3) == 0.0);
        let cam = Vec3::new(10.0, 2.0, 10.0); let total: usize = crate::terrain_lod::select(cam, None).iter().map(|k| blade_count(*k)).sum();
        assert!(total > 300_000 && total < 1_500_000, "{total} blades planned (before the grass mask and view culling)");
    }
    #[test] fn blades_are_deterministic_inside_their_tile_and_on_the_ground() {
        let k = find_grassy(0); let (a, ia) = grass_mesh(k).unwrap(); let (b, _) = grass_mesh(k).unwrap(); assert_eq!(a.len(), b.len()); assert_eq!(a[5].pos, b[5].pos);
        let (x0, z0) = k.origin(); assert!(a.len() > 2000 * 3 && ia.len() == a.len(), "{} verts", a.len());
        for blade in a.chunks(3).step_by(97) {
            let base = (Vec3::from(blade[0].pos) + Vec3::from(blade[1].pos)) * 0.5; assert!(base.x >= x0 - 0.2 && base.x <= x0 + k.size() + 0.2 && base.z >= z0 - 0.2 && base.z <= z0 + k.size() + 0.2);
            assert!((base.y - (terrain::height(base.x, base.z) - 0.03)).abs() < 1e-4, "planted on the ground");
            let tip = Vec3::from(blade[2].pos); assert!(tip.y - base.y > 0.15 && tip.y - base.y < 0.9, "blade height {}", tip.y - base.y);
            assert_eq!((blade[0].uv[1], blade[2].uv[1]), (0.0, 1.0)); assert!(blade[0].uv[0] < 0.45, "tint must not round into a material region");
        }
    }
    #[test] fn grass_avoids_water_steep_rock_snow_and_far_tiles() {
        assert_eq!(grass_weight(terrain::LAKE.0, terrain::LAKE.1), 0.0, "no grass underwater");
        let high = (0..4000).map(|i| (i as f32 * 7.3 - 15000.0, i as f32 * 3.1)).filter(|&(x, z)| terrain::height(x, z) > 14.0).all(|(x, z)| grass_weight(x, z) < 0.2); assert!(high, "no grass on snow");
        assert!(grass_mesh(TileKey { x: 0, z: 0, level: 3 }).is_none());
        let k = find_grassy(0); let (v, _) = grass_mesh(k).unwrap(); let wet = v.iter().filter(|p| p.pos[1] < terrain::WATER_LEVEL).count(); assert_eq!(wet, 0);
    }
    #[test] fn coarser_tiles_get_bigger_blades() {
        let (a, _) = grass_mesh(find_grassy(0)).unwrap(); let (b, _) = grass_mesh(find_grassy(2)).unwrap();
        let h = |v: &[Vertex]| v.chunks(3).map(|t| t[2].pos[1] - t[0].pos[1]).sum::<f32>() / (v.len() / 3) as f32; assert!(h(&b) > h(&a) * 1.8, "{} vs {}", h(&b), h(&a));
    }
    #[test] fn plants_are_deterministic_inside_their_tile_outside_the_arena_and_dry() {
        let k = find_grassy(0); let a = plants(k); let b = plants(k); assert_eq!(a.len(), b.len()); assert!(a.iter().zip(&b).all(|(p, q)| p.pos == q.pos));
        let (x0, z0) = k.origin(); for p in &a { assert!(p.pos.x >= x0 && p.pos.x < x0 + k.size() && p.pos.z >= z0 && p.pos.z < z0 + k.size()); assert!(p.pos.y > terrain::WATER_LEVEL); assert!(p.pos.x.abs().max(p.pos.z.abs()) >= 78.0); }
        assert!(plants(TileKey { x: 0, z: 0, level: 0 }).is_empty(), "the arena keeps its own scatter"); assert!(plants(TileKey { x: 9, z: 9, level: 4 }).is_empty());
    }
    #[test] fn every_visible_neighbourhood_has_a_forest() {
        let total: usize = crate::terrain_lod::select(Vec3::new(300.0, 2.0, 300.0), None).iter().map(|k| plants(*k).len()).sum();
        assert!(total > 400, "{total} plants around a camera in open country");
        let kinds = |ps: Vec<terrain::Plant>| ps.iter().fold([0usize; 3], |mut a, p| { a[p.kind as usize] += 1; a });
        let all: Vec<_> = crate::terrain_lod::select(Vec3::new(300.0, 2.0, 300.0), None).iter().flat_map(|k| plants(*k)).collect(); let c = kinds(all); assert!(c[0] > c[1] && c[1] > 0 && c[2] > 0, "{c:?}");
    }

    /// The GPU grass generator re-implements terrain::height / moisture / grass_weight in WGSL; this runs the REAL shader text on a compute
    /// adapter and compares against the CPU, so the two can never silently drift apart. Skips (with a message) when no adapter exists.
    #[test] fn gpu_terrain_functions_match_the_cpu() {
        let src = include_str!("shader.wgsl"); let a = src.find("// --- Mirrors of terrain.rs").unwrap(); let b = src.find("fn wave_grad").unwrap();
        let wgsl = format!("{}\n@group(0) @binding(0) var<storage, read> pts: array<vec2<f32>>;\n@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;\n\
            @compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{ let i = id.x; if (i >= arrayLength(&pts)) {{ return; }} let p = pts[i]; out[i] = vec4<f32>(t_height(p.x, p.y), moisture(p), t_grass_weight(p.x, p.y), 0.0); }}", &src[a..b]);
        let instance = wgpu::Instance::default();
        let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else { eprintln!("no GPU adapter: parity test skipped"); return };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None)).unwrap();
        let mut pts: Vec<[f32; 2]> = vec![]; for i in 0..4096u32 { let t = i as f32; pts.push([((t * 37.7).sin() * 600.0) + 3.0, ((t * 91.3).cos() * 600.0) - 2.0]); }
        pts.extend([[0.0, 0.0], [34.0, 6.0], [-90.0, 90.0], [80.0, -80.0]]);
        use wgpu::util::DeviceExt;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("parity"), source: wgpu::ShaderSource::Wgsl(wgsl.into()) });
        let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&pts), usage: wgpu::BufferUsages::STORAGE });
        let size = (pts.len() * 16) as u64;
        let out = device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("main"), compilation_options: Default::default(), cache: None });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() }] });
        let mut enc = device.create_command_encoder(&Default::default());
        { let mut pass = enc.begin_compute_pass(&Default::default()); pass.set_pipeline(&pipe); pass.set_bind_group(0, &bg, &[]); pass.dispatch_workgroups((pts.len() as u32 + 63) / 64, 1, 1); }
        enc.copy_buffer_to_buffer(&out, 0, &read, 0, size); queue.submit([enc.finish()]);
        let slice = read.slice(..); slice.map_async(wgpu::MapMode::Read, |r| r.unwrap()); device.poll(wgpu::Maintain::Wait);
        let data: Vec<[f32; 4]> = bytemuck::cast_slice(&slice.get_mapped_range()).to_vec();
        let (mut worst_h, mut worst_m, mut bad_w) = (0.0f32, 0.0f32, 0);
        for (p, g) in pts.iter().zip(&data) {
            worst_h = worst_h.max((g[0] - terrain::height(p[0], p[1])).abs()); worst_m = worst_m.max((g[1] - terrain::moisture(p[0], p[1])).abs());
            if (g[2] - grass_weight(p[0], p[1])).abs() > 0.02 { bad_w += 1; }
        }
        assert!(worst_h < 2e-3, "height differs by {worst_h}"); assert!(worst_m < 1e-3, "moisture differs by {worst_m}"); assert!(bad_w < pts.len() / 100, "{bad_w} grass weights disagree");
    }
}

// ---- open worlds ----
/// Places kept clear of plants: around what the game put down and around the start. (x, z, radius)
static CLEAR: std::sync::RwLock<Vec<[f32; 3]>> = std::sync::RwLock::new(Vec::new());
static WOODS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Prepares an open landscape: where nothing grows, and how wooded it is (`density` 1 = normal).
pub fn set_open(clear: Vec<[f32; 3]>, density: f32) { *CLEAR.write().unwrap() = clear; WOODS.store(density.to_bits(), std::sync::atomic::Ordering::Relaxed); }
const CELL: f32 = 4.0;
/// What grows in one world cell. The renderer and the physics both ask here, so a tree you see is a tree you bump into.
fn cell(i: i32, j: i32) -> Option<terrain::Plant> {
    let seed = hash((i as u32).wrapping_mul(2246822519) ^ (j as u32).wrapping_mul(3266489917) ^ 0x2b1d_9a77); let (x, z) = ((i as f32 + rnd(seed, 1)) * CELL, (j as f32 + rnd(seed, 2)) * CELL);
    let h = terrain::height(x, z); if h < terrain::WATER_LEVEL + 0.35 { return None; } let w = terrain::splat_weights(h, 1.0 - terrain::normal(x, z).y, terrain::moisture(x, z));
    if terrain::tended(x, z) { return None; }
    // Woods and clearings: two octaves of very broad noise decide where the forest stands.
    let d = f32::from_bits(WOODS.load(std::sync::atomic::Ordering::Relaxed)); let wood = terrain::noise(x * 0.013, z * 0.013, 301) * 0.7 + terrain::noise(x * 0.045, z * 0.045, 303) * 0.3; let forest = ((wood - 0.42) * 5.0).clamp(0.0, 1.0); let roll = rnd(seed, 3);
    let kind = if w[2] > 0.5 || w[3] > 0.5 { if roll < 0.14 { 2 } else { return None } } else { let tree = (0.02 + 0.34 * forest) * d * w[0].max(0.15); let bush = (0.03 + 0.10 * forest) * d; if roll < tree { 0 } else if roll < tree + bush { 1 } else if roll < tree + bush + 0.05 * forest { 4 } else if roll < tree + bush + 0.05 * forest + 0.012 { 2 } else if roll < tree + bush + 0.08 + 0.12 * forest { 3 } else { return None } };
    if CLEAR.read().unwrap().iter().any(|c| (x - c[0]).hypot(z - c[1]) < c[2] + if kind == 0 { 2.5 } else { 0.5 }) { return None; }
    Some(terrain::Plant { pos: Vec3::new(x, h, z), scale: 0.7 + rnd(seed, 4) * 0.65, kind, tint: rnd(seed, 5) })
}
pub fn open_plants(k: TileKey) -> Vec<terrain::Plant> {
    let (x0, z0) = k.origin(); let size = k.size(); let mut out = vec![]; let (a, b) = ((x0 / CELL).floor() as i32 - 1, ((x0 + size) / CELL).ceil() as i32); let (c, d) = ((z0 / CELL).floor() as i32 - 1, ((z0 + size) / CELL).ceil() as i32);
    for j in c..d { for i in a..b { if let Some(mut p) = cell(i, j) { if k.level > 0 && p.kind >= 3 { continue; } if k.level > 1 { if p.kind != 0 || p.tint > 0.34 { continue; } p.scale *= 1.25; } if p.pos.x >= x0 && p.pos.x < x0 + size && p.pos.z >= z0 && p.pos.z < z0 + size { out.push(p); } } } }
    if k.level == 0 { // tufts, flowers and pebbles only near the player
        let n = (size / 1.9) as i32; for j in 0..n { for i in 0..n { let s = hash(((k.x * n + i) as u32).wrapping_mul(668265263) ^ ((k.z * n + j) as u32).wrapping_mul(374761393)); let (x, z) = (x0 + (i as f32 + rnd(s, 1)) * 1.9, z0 + (j as f32 + rnd(s, 2)) * 1.9);
            let want = ((terrain::noise(x * 0.16, z * 0.16, 207) - 0.38) * 1.5).clamp(0.01, 0.6); if rnd(s, 3) > want { continue; } let h = terrain::height(x, z); if h < terrain::WATER_LEVEL + 0.3 || CLEAR.read().unwrap().iter().any(|c| (x - c[0]).hypot(z - c[1]) < c[2]) { continue; }
            out.push(terrain::Plant { pos: Vec3::new(x, h, z), scale: 0.7 + 0.7 * rnd(s, 4), kind: 5, tint: rnd(s, 5) }); } } }
    out
}
/// Trunks and boulders within `reach` of a point: (position, radius). Only open worlds have any.
pub fn trunks_near(p: Vec3, reach: f32) -> Vec<(Vec3, f32)> {
    let r = (reach / CELL).ceil() as i32 + 1; let (ci, cj) = ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32); let mut out = vec![];
    for j in cj - r..=cj + r { for i in ci - r..=ci + r { if let Some(q) = cell(i, j) { if let Some((name, k)) = crate::prop::plant_name(q.kind, q.pos) { let Ok(m) = crate::prop::load(name) else { continue }; let rad = match q.kind { 0 => m.stem.unwrap_or(0.2) * k * q.scale * 0.8, 2 => (m.size().x + m.size().z) * 0.2 * k * q.scale, _ => continue }; if (q.pos.x - p.x).hypot(q.pos.z - p.z) < reach + rad { out.push((q.pos, rad.clamp(0.1, 2.5))); } } } } }
    out
}
