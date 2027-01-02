//! Procedural terrain (heightfield + splat weights), scattered foliage with wind sway and an animated lake surface.
//! Every function here that the GPU also evaluates (noise, splat weights, waves) is mirrored 1:1 in shader.wgsl.
use crate::{mesh::Vertex, sim::DrawItem};
use glam::{Mat4, Quat, Vec3};

/// Top of the flat floor a game arena stands on.
pub const FLOOR: f32 = 0.0;
pub const TERRAIN_MESH: u32 = 5;
pub const TRUNK_MESH: u32 = 6;
pub const CANOPY_MESH: u32 = 7;
pub const WATER_MESH: u32 = 8;
pub const ROCK_MESH: u32 = 9;
/// Understory meshes, appended after the cornea mesh (id 17) so existing ids stay stable.
pub const FERN_MESH: u32 = 18; pub const LOG_MESH: u32 = 19;
pub const TERRAIN_MATERIAL: u32 = 5;
pub const WATER_MATERIAL: u32 = 6;
pub const WATER_LEVEL: f32 = -0.8;
pub const EXTENT: f32 = 90.0;
pub const LAKE: (f32, f32, f32) = (34.0, 6.0, 15.0); // centre x, z, radius

pub fn hash(xi: i32, zi: i32, seed: u32) -> f32 {
    let mut h = (xi as u32).wrapping_mul(374761393) ^ (zi as u32).wrapping_mul(668265263) ^ seed;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h & 65535) as f32 / 65535.0
}
/// Smooth value noise in [0, 1].
pub fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let (xi, zi) = (x.floor(), z.floor()); let (fx, fz) = (x - xi, z - zi);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let (xi, zi) = (xi as i32, zi as i32);
    let (xn, zn) = (xi.wrapping_add(1), zi.wrapping_add(1)); // saturated hostile coordinates must not overflow
    let a = hash(xi, zi, seed) + (hash(xn, zi, seed) - hash(xi, zi, seed)) * u;
    let b = hash(xi, zn, seed) + (hash(xn, zn, seed) - hash(xi, zn, seed)) * u;
    a + (b - a) * v
}
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Moisture drives dirt/path patches; the shader evaluates the same function per pixel.
pub fn moisture(x: f32, z: f32) -> f32 { noise(x * 0.07, z * 0.07, 7) * 0.65 + noise(x * 0.31, z * 0.31, 11) * 0.35 }

/// Open worlds have no slab: people, things and physics stand on the terrain itself, wherever they are.
static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_open(o: bool) { OPEN.store(o, std::sync::atomic::Ordering::Relaxed); }
pub fn is_open() -> bool { OPEN.load(std::sync::atomic::Ordering::Relaxed) }
/// A sea with islands instead of hills and a lake.
static SEA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); static WAVES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn set_sea(waves: Option<f32>) { SEA.store(waves.is_some(), std::sync::atomic::Ordering::Relaxed); WAVES.store(waves.unwrap_or(0.0).to_bits(), std::sync::atomic::Ordering::Relaxed); }
pub fn is_sea() -> bool { SEA.load(std::sync::atomic::Ordering::Relaxed) }
pub fn waves() -> f32 { f32::from_bits(WAVES.load(std::sync::atomic::Ordering::Relaxed)) }
/// The shader text for the world being played: the sea's seabed and islands are switched on inside it.
pub fn shader_text() -> String { let s = land_text(crate::environment::weathered(include_str!("shader.wgsl"))); if is_sea() { s.replace("const SEA: bool = false;", "const SEA: bool = true;") } else { s } }
/// Seabed and islands: open water where the journey starts, then islands a few hundred metres apart with beaches, hills and rocky tops.
pub fn sea_height(x: f32, z: f32) -> f32 {
    let mut fbm = 0.0; let mut amp = 1.0; let mut f = 0.035; for o in 0..5 { fbm += (noise(x * f, z * f, 3 + o) - 0.5) * amp; amp *= 0.5; f *= 2.03; }
    let (wx, wz) = (x + 150.0 * (noise(x * 0.0083, z * 0.0083, 41) - 0.5) + 44.0 * (noise(x * 0.027, z * 0.027, 43) - 0.5), z + 150.0 * (noise(x * 0.0083, z * 0.0083, 47) - 0.5) + 44.0 * (noise(x * 0.027, z * 0.027, 53) - 0.5)); // bends the coast into bays and headlands
    let m = smoothstep(0.60, 0.78, noise((wx * 0.8 + wz * 0.6) * 0.0052 + 3.7, (wz * 0.8 - wx * 0.6) * 0.0052 + 1.3, 31)) * smoothstep(80.0, 170.0, (x * x + z * z).sqrt());
    let land = fbm * 7.0 + 3.0 + 21.0 * noise(x * 0.012, z * 0.012, 19) * m; let bed = -8.0 + fbm * 2.0; bed + (land - bed) * m
}
/// What a game did to the land: level ground (x, z, radius, height) under buildings and camps, and worn paths (x0, z0, x1, z1, half width).
static LAND: std::sync::RwLock<(Vec<[f32; 4]>, Vec<[f32; 5]>)> = std::sync::RwLock::new((Vec::new(), Vec::new()));
static SHAPED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const PAD_EDGE: f32 = 11.0;
/// Levels the land at these places (x, z, radius) and wears these paths into it. Call before anything asks for a height.
pub fn set_land(pads: &[[f32; 3]], paths: Vec<[f32; 5]>) {
    { let mut l = LAND.write().unwrap_or_else(|e| e.into_inner()); *l = (vec![], vec![]); } SHAPED.store(0, std::sync::atomic::Ordering::Relaxed);
    let p: Vec<[f32; 4]> = pads.iter().map(|p| [p[0], p[1], p[2], wild_height(p[0], p[1]).max(WATER_LEVEL + 0.7)]).collect(); let n = (!p.is_empty()) as u32 | ((!paths.is_empty()) as u32) << 1; *LAND.write().unwrap_or_else(|e| e.into_inner()) = (p, paths); SHAPED.store(n, std::sync::atomic::Ordering::Relaxed);
}
fn level(h: f32, x: f32, z: f32, pads: &[[f32; 4]]) -> f32 { let mut h = h; for p in pads { let k = 1.0 - smoothstep(p[2], p[2] + PAD_EDGE, ((x - p[0]).powi(2) + (z - p[1]).powi(2)).sqrt()); h += (p[3] - h) * k; } h }
/// 0 off the path, 1 where feet have worn the grass away.
pub fn wear(x: f32, z: f32) -> f32 {
    if SHAPED.load(std::sync::atomic::Ordering::Relaxed) & 2 == 0 { return 0.0; } let l = LAND.read().unwrap_or_else(|e| e.into_inner()); let wob = (noise(x * 0.9, z * 0.9, 173) - 0.5) * 0.8 + (noise(x * 0.17, z * 0.17, 179) - 0.5) * 0.9;
    l.1.iter().map(|s| { let (ax, az, bx, bz) = (s[0], s[1], s[2] - s[0], s[3] - s[1]); let t = (((x - ax) * bx + (z - az) * bz) / (bx * bx + bz * bz).max(1e-4)).clamp(0.0, 1.0); let d = ((x - ax - bx * t).powi(2) + (z - az - bz * t).powi(2)).sqrt(); 1.0 - smoothstep(s[4] - 0.45, s[4] + 0.45, d + wob) }).fold(0.0, f32::max)
}
/// On or beside a path, or on levelled ground: nobody lets a tree grow there.
pub fn tended(x: f32, z: f32) -> bool { if SHAPED.load(std::sync::atomic::Ordering::Relaxed) == 0 { return false; } wear(x, z) > 0.0 || [(1.3, 0.0), (-1.3, 0.0), (0.0, 1.3), (0.0, -1.3)].iter().any(|(a, b)| wear(x + a, z + b) > 0.3) || LAND.read().unwrap_or_else(|e| e.into_inner()).0.iter().any(|p| (x - p[0]).hypot(z - p[1]) < p[2]) }
fn land_text(s: String) -> String {
    let l = LAND.read().unwrap_or_else(|e| e.into_inner()); let mut s = s;
    if !l.0.is_empty() { let list = l.0.iter().map(|p| format!("vec4<f32>({:?}, {:?}, {:?}, {:?})", p[0], p[1], p[2], p[3])).collect::<Vec<_>>().join(", ");
        s = s.replacen("fn own_land(h: f32, x: f32, z: f32) -> f32 { return h; }", &format!("fn own_land(h0: f32, x: f32, z: f32) -> f32 {{ var h = h0; var pads = array<vec4<f32>, {n}>({list}); for (var i = 0; i < {n}; i++) {{ let p = pads[i]; h += (p.w - h) * (1.0 - smoothstep(p.z, p.z + {PAD_EDGE:?}, distance(vec2<f32>(x, z), p.xy))); }} return h; }}", n = l.0.len()), 1); }
    if !l.1.is_empty() {
        // One block per eight pieces, each behind its own bounding box: a pixel far from every path costs a few comparisons.
        let blocks: String = l.1.chunks(8).map(|c| { let n = c.len(); let a = c.iter().map(|p| format!("vec4<f32>({:?}, {:?}, {:?}, {:?})", p[0], p[1], p[2] - p[0], p[3] - p[1])).collect::<Vec<_>>().join(", "); let m = |f: &dyn Fn(&[f32; 5]) -> f32, lo: bool| c.iter().map(f).fold(if lo { f32::MAX } else { f32::MIN }, if lo { f32::min } else { f32::max }); let w = c[0][4];
            format!(" if (p.x > {:?} && p.x < {:?} && p.y > {:?} && p.y < {:?}) {{ var segs = array<vec4<f32>, {n}>({a}); for (var i = 0; i < {n}; i++) {{ let s = segs[i]; let t = clamp(dot(p - s.xy, s.zw) / max(dot(s.zw, s.zw), 1e-4), 0.0, 1.0); k = max(k, 1.0 - smoothstep({:?}, {:?}, distance(p, s.xy + s.zw * t) + wob)); }} }}",
                m(&|p| p[0].min(p[2]), true) - w - 1.6, m(&|p| p[0].max(p[2]), false) + w + 1.6, m(&|p| p[1].min(p[3]), true) - w - 1.6, m(&|p| p[1].max(p[3]), false) + w + 1.6, w - 0.45, w + 0.45) }).collect();
        s = s.replacen("fn path_wear(p: vec2<f32>) -> f32 { return 0.0; }", &format!("fn path_wear(p: vec2<f32>) -> f32 {{ let wob = (t_noise(p.x * 0.9, p.y * 0.9, 173u) - 0.5) * 0.8 + (t_noise(p.x * 0.17, p.y * 0.17, 179u) - 0.5) * 0.9; var k = 0.0;{blocks} return k; }}"), 1); } s
}
/// Ground height, with whatever the game levelled.
pub fn height(x: f32, z: f32) -> f32 { let h = wild_height(x, z); if SHAPED.load(std::sync::atomic::Ordering::Relaxed) & 1 == 0 { return h; } level(h, x, z, &LAND.read().unwrap_or_else(|e| e.into_inner()).0) }
/// Ground height: flat under the play floor, rolling hills and mountains outside, a lake basin to the east.
fn wild_height(x: f32, z: f32) -> f32 {
    if is_sea() { return sea_height(x, z); }
    let mut fbm = 0.0; let mut amp = 1.0; let mut f = 0.035;
    for o in 0..5 { fbm += (noise(x * f, z * f, 3 + o) - 0.5) * amp; amp *= 0.5; f *= 2.03; }
    let edge = x.abs().max(z.abs());
    let ramp = smoothstep(22.0, 40.0, edge);
    let mountains = smoothstep(55.0, 85.0, edge) * 9.0 * noise(x * 0.02, z * 0.02, 19);
    let ld = ((x - LAKE.0).powi(2) + (z - LAKE.1).powi(2)).sqrt() / LAKE.2;
    let basin = 3.2 * (1.0 - smoothstep(0.0, 1.0, ld));
    let hills = (fbm * 7.0 + 1.6) * ramp + mountains;
    -0.15 + hills * smoothstep(0.7, 1.3, ld) - basin
}
pub fn normal(x: f32, z: f32) -> Vec3 {
    let e = 0.25;
    Vec3::new(height(x - e, z) - height(x + e, z), 2.0 * e, height(x, z - e) - height(x, z + e)).normalize()
}

/// Splat weights [grass, dirt, rock, snow] from height, slope (1 - n.y) and moisture; always sums to 1.
pub fn splat_weights(h: f32, slope: f32, m: f32) -> [f32; 4] {
    let rock = smoothstep(0.22, 0.45, slope);
    let snow = if is_sea() { 0.0 } else { smoothstep(11.0, 14.0, h) * (1.0 - rock) };
    let shore = 1.0 - smoothstep(WATER_LEVEL + 0.1, WATER_LEVEL + 0.7, h);
    let dirt = smoothstep(0.58, 0.72, m).max(shore) * (1.0 - rock) * (1.0 - snow);
    let grass = (1.0 - rock - snow - dirt).max(0.0);
    let s = grass + dirt + rock + snow;
    [grass / s, dirt / s, rock / s, snow / s]
}

/// Lake surface height offset and normal at time t: the CPU side of the generated shader (see `water::lake_desc`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn water_wave(x: f32, z: f32, t: f32) -> (f32, Vec3) { let d = crate::water::lake_desc(); (d.visible_height(x, z, t) - d.level, d.normal(x, z, t)) }

/// Wind sway angles (about x, about z) for a plant at `pos`; bounded by `amp * 1.35`.
pub fn wind_sway(pos: Vec3, t: f32, amp: f32) -> (f32, f32) {
    let ph = pos.x * 0.21 + pos.z * 0.17;
    let gust = 0.75 + 0.25 * (t * 0.37 + ph * 0.3).sin();
    (amp * gust * ((t * 1.7 + ph).sin() + 0.35 * (t * 3.1 + ph * 1.3).sin()) * 0.5,
     amp * gust * ((t * 1.3 + ph * 0.8).cos() + 0.35 * (t * 2.7 + ph).sin()))
}

fn v(p: Vec3, n: Vec3, uv: [f32; 2]) -> Vertex {
    let t = if n.y.abs() < 0.99 { Vec3::Y.cross(n).normalize() } else { Vec3::X };
    Vertex { pos: p.into(), normal: n.into(), uv, tangent: t.extend(1.0).into(), joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }
}
fn grid(n: u32, f: impl Fn(f32, f32) -> Vertex) -> (Vec<Vertex>, Vec<u32>) {
    let mut vs = vec![]; let mut is = vec![];
    for j in 0..=n { for i in 0..=n { vs.push(f(i as f32 / n as f32, j as f32 / n as f32)); } }
    for j in 0..n { for i in 0..n { let a = j * (n + 1) + i; let b = a + n + 1; is.extend([a, b, a + 1, a + 1, b, b + 1]); } }
    (vs, is)
}
pub fn terrain_mesh() -> (Vec<Vertex>, Vec<u32>) {
    grid(180, |u, w| { let (x, z) = (-EXTENT + u * 2.0 * EXTENT, -EXTENT + w * 2.0 * EXTENT); v(Vec3::new(x, height(x, z), z), normal(x, z), [x, z]) })
}
/// The sea around the camera: rings that grow with distance, half a metre apart near you and out to the horizon.
pub fn sea_mesh() -> (Vec<Vertex>, Vec<u32>) {
    const SECTORS: u32 = 192; let mut vs = vec![v(Vec3::new(0.0, WATER_LEVEL, 0.0), Vec3::Y, [8.0, 0.0])]; let mut is = vec![]; let (mut r, mut step, mut ring) = (0.0f32, 0.6f32, 0u32);
    while r < 6000.0 { r += step; step *= 1.036; for k in 0..SECTORS { let a = (k as f32 + 0.5 * (ring % 2) as f32) / SECTORS as f32 * std::f32::consts::TAU; vs.push(v(Vec3::new(r * a.cos(), WATER_LEVEL, r * a.sin()), Vec3::Y, [8.0, 0.0])); }
        for k in 0..SECTORS { let (a, b) = (1 + ring * SECTORS + k, 1 + ring * SECTORS + (k + 1) % SECTORS); if ring == 0 { is.extend([0, b, a]); } else { let (c, d) = (a - SECTORS, b - SECTORS); if ring % 2 == 1 { is.extend([c, d, a, d, b, a]); } else { is.extend([c, b, a, c, d, b]); } } } ring += 1; }
    (vs, is)
}
/// Lake surface; uv.x carries water depth above the lake bed for the depth tint.
pub fn water_mesh() -> (Vec<Vertex>, Vec<u32>) {
    if is_sea() { return sea_mesh(); }
    let r = LAKE.2 * 1.25;
    grid(64, |u, w| { let (x, z) = (LAKE.0 - r + u * 2.0 * r, LAKE.1 - r + w * 2.0 * r);
        v(Vec3::new(x, WATER_LEVEL, z), Vec3::Y, [(WATER_LEVEL - height(x, z)).max(0.0), 0.0]) })
}
/// Unit trunk (radius 1, height 1) or a two-tier canopy cone, base at the origin.
fn lathe(profile: &[(f32, f32)], seg: u32) -> (Vec<Vertex>, Vec<u32>) {
    let mut vs = vec![]; let mut is = vec![];
    for w in profile.windows(2) {
        let ((r0, y0), (r1, y1)) = (w[0], w[1]);
        let slope = (r0 - r1) / (y1 - y0).max(1e-4);
        let base = vs.len() as u32;
        for s in 0..=seg {
            let a = s as f32 / seg as f32 * std::f32::consts::TAU; let (sa, ca) = a.sin_cos();
            let n = Vec3::new(ca, slope, sa).normalize();
            vs.push(v(Vec3::new(ca * r0, y0, sa * r0), n, [s as f32 / seg as f32, y0]));
            vs.push(v(Vec3::new(ca * r1, y1, sa * r1), n, [s as f32 / seg as f32, y1]));
        }
        for s in 0..seg { let a = base + s * 2; is.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]); }
    }
    (vs, is)
}
pub fn trunk_mesh() -> (Vec<Vertex>, Vec<u32>) { crate::mesh_gen::tree_trunk() }
/// Lobed, watertight foliage crown (replaces the old two-tier cone).
pub fn canopy_mesh() -> (Vec<Vertex>, Vec<u32>) { crate::mesh_gen::tree_crown() }
pub fn rock_mesh() -> (Vec<Vertex>, Vec<u32>) { crate::mesh_gen::rock(5) }

#[derive(Clone, Copy, Debug)]
pub struct Plant { pub pos: Vec3, pub scale: f32, pub kind: u8, pub tint: f32 }
/// Deterministic scatter: trees and bushes on grassy ground, rocks on slopes, nothing on the play floor or in the lake.
pub fn scatter() -> Vec<Plant> {
    let mut out = vec![]; let cell = 4.5; let n = (EXTENT * 0.85 / cell) as i32;
    for j in -n..=n { for i in -n..=n {
        let (jx, jz) = (hash(i, j, 41), hash(i, j, 43));
        let (x, z) = ((i as f32 + jx) * cell, (j as f32 + jz) * cell);
        if x.abs().max(z.abs()) < 23.0 { continue; }
        let h = height(x, z); if h < WATER_LEVEL + 0.35 { continue; }
        let w = splat_weights(h, 1.0 - normal(x, z).y, moisture(x, z));
        let roll = hash(i, j, 47);
        let kind = if w[2] > 0.5 { if roll < 0.35 { 2 } else { continue } }
            else if w[0] > 0.45 && w[3] < 0.2 { if roll < 0.55 { 0 } else if roll < 0.8 { 1 } else { continue } }
            else if roll < 0.15 { 2 } else { continue };
        out.push(Plant { pos: Vec3::new(x, h, z), scale: 0.75 + hash(i, j, 53) * 0.6, kind, tint: hash(i, j, 59) });
    } }
    out
}
fn sway_model(base: Vec3, (ax, az): (f32, f32), scale: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(scale, Quat::from_rotation_x(ax) * Quat::from_rotation_z(az), base)
}
/// Static world dressing for one frame: terrain, lake and swaying foliage at simulation time `t`.
pub fn scenery(plants: &[Plant], t: f32) -> Vec<DrawItem> {
    let item = |mesh_id, material_id, model, color| DrawItem { mesh_id, material_id, model, color, skin: vec![] };
    let mut out = vec![item(TERRAIN_MESH, TERRAIN_MATERIAL, Mat4::IDENTITY, [1.0; 4]), item(WATER_MESH, WATER_MATERIAL, Mat4::IDENTITY, [1.0; 4])];
    for p in plants {
        let s = p.scale; let g = 0.75 + p.tint * 0.35;
        if let Some((id, k)) = crate::prop::plant(p.kind, hash((p.pos.x * 31.0) as i32, (p.pos.z * 17.0) as i32, 97)) { // scanned plants: wind is in the shader, and every one is turned and tinted a little differently
            let w = |a: f32| 0.86 + 0.28 * hash((p.pos.z * 23.0) as i32, (p.pos.x * 29.0) as i32, 101) * a; let turn = Quat::from_rotation_y(hash((p.pos.x * 13.0) as i32, (p.pos.z * 41.0) as i32, 103) * 6.283);
            out.push(item(id, 1, Mat4::from_scale_rotation_translation(Vec3::splat(s * k), turn, p.pos - Vec3::Y * 0.05 * s * k), [w(1.0), w(0.9), w(0.8), 1.0])); continue;
        }
        match p.kind {
            0 => { // tree: stiff trunk, swaying canopy hinged at its top
                let sway = wind_sway(p.pos, t, 0.05);
                let trunk = sway_model(p.pos, (sway.0 * 0.3, sway.1 * 0.3), Vec3::new(0.22 * s, 2.2 * s, 0.22 * s));
                out.push(item(TRUNK_MESH, crate::material::BARK_MATERIAL, trunk, [0.62, 0.42, 0.25, 1.0]));
                let top = trunk.transform_point3(Vec3::Y * 0.85);
                out.push(item(CANOPY_MESH, crate::material::LEAF_MATERIAL, sway_model(top, sway, Vec3::new(1.6 * s, 3.6 * s, 1.6 * s)), [0.42 * g, 0.68 * g, 0.30 * g, 1.0]));
            }
            5 => {} // ground cover exists only as scanned plants
            1 => { let sway = wind_sway(p.pos, t, 0.09); // bush
                out.push(item(2, crate::material::LEAF_MATERIAL, sway_model(p.pos + Vec3::Y * 0.3 * s, sway, Vec3::new(0.9, 0.6, 0.9) * s), [0.5 * g, 0.72 * g, 0.32 * g, 1.0])); }
            3 => { let sway = wind_sway(p.pos, t, 0.07); // fern
                out.push(item(FERN_MESH, crate::material::LEAF_MATERIAL, sway_model(p.pos, sway, Vec3::new(1.1, 1.0, 1.1) * s), [0.36 * g, 0.62 * g, 0.28 * g, 1.0])); }
            4 => out.push(item(LOG_MESH, crate::material::BARK_MATERIAL, Mat4::from_scale_rotation_translation(Vec3::splat(s),
                Quat::from_rotation_y(p.tint * 6.28), p.pos - Vec3::Y * 0.04 * s), [0.5, 0.36, 0.24, 1.0])),
            _ => out.push(item(ROCK_MESH, TERRAIN_MATERIAL, Mat4::from_scale_rotation_translation(Vec3::new(1.3, 0.8, 1.1) * s,
                Quat::from_rotation_y(p.tint * 6.0), p.pos - Vec3::Y * 0.1 * s), [1.0; 4])),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn splat_weights_always_sum_to_one_and_follow_terrain() {
        for hi in -10..=10 { for si in 0..=10 { for mi in 0..=10 {
            let w = splat_weights(hi as f32, si as f32 / 10.0, mi as f32 / 10.0);
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5 && w.iter().all(|x| x.is_finite() && *x >= 0.0));
        } } }
        assert!(splat_weights(1.0, 0.02, 0.2)[0] > 0.9, "flat dry lowland is grass");
        assert!(splat_weights(1.0, 0.02, 0.9)[1] > 0.9, "wet patches become dirt paths");
        assert!(splat_weights(1.0, 0.7, 0.2)[2] > 0.9, "steep slopes are rock");
        assert!(splat_weights(15.0, 0.02, 0.2)[3] > 0.9, "high flats are snow");
        assert!(splat_weights(WATER_LEVEL, 0.02, 0.2)[1] > 0.9, "shoreline is dirt/sand");
    }
    #[test] fn play_floor_is_flat_and_lake_is_below_water() {
        for (x, z) in [(0.0, 0.0), (15.0, -18.0), (-19.0, 19.0)] { assert!((height(x, z) + 0.15).abs() < 1e-4); }
        assert!(height(LAKE.0, LAKE.1) < WATER_LEVEL - 1.0);
        let (v, i) = water_mesh(); assert!(v.iter().any(|v| v.uv[0] > 1.0) && i.iter().all(|&i| (i as usize) < v.len()));
        let (v, i) = terrain_mesh(); assert!(v.iter().all(|v| v.pos.iter().all(|p| p.is_finite())) && i.len() % 3 == 0);
    }
    #[test] fn waves_are_bounded_finite_and_move_with_time() {
        let d = crate::water::lake_desc(); let bound: f32 = d.waves.iter().map(|w| w.amp * if w.detail { 1.0 + 0.5 * d.storm } else { 0.35 + 1.65 * d.storm }).sum(); let mut moved = false;
        for step in 0..600 { let t = step as f32 / 60.0;
            let (h, n) = water_wave(3.0, -2.0, t); let (h2, _) = water_wave(3.0, -2.0, t + 1.0 / 60.0);
            assert!(h.abs() <= bound + 1e-5 && n.is_finite() && n.y > 0.8 && (n.length() - 1.0).abs() < 1e-4);
            assert!((h2 - h).abs() < 0.02, "one 1/60 s step moves the surface smoothly"); moved |= (h2 - h).abs() > 1e-5;
        }
        assert!(moved);
    }
    #[test] fn wind_sway_is_bounded_smooth_deterministic_and_varied() {
        let p = Vec3::new(30.0, 0.0, -40.0); let mut prev = wind_sway(p, 0.0, 0.05);
        for step in 1..=600 { let s = wind_sway(p, step as f32 / 60.0, 0.05);
            assert!(s.0.abs() <= 0.05 * 1.35 && s.1.abs() <= 0.05 * 1.35);
            assert!((s.0 - prev.0).abs() < 0.01 && (s.1 - prev.1).abs() < 0.01); prev = s; }
        assert_eq!(wind_sway(p, 2.5, 0.05), wind_sway(p, 2.5, 0.05));
        assert_ne!(wind_sway(p, 2.5, 0.05), wind_sway(p + Vec3::X * 9.0, 2.5, 0.05), "neighbours sway out of phase");
    }
    #[test] fn scatter_is_deterministic_and_keeps_out_of_play_area_and_lake() {
        let a = scatter(); let b = scatter();
        assert!(a.len() > 100 && a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.pos == y.pos));
        assert!(a.iter().all(|p| p.pos.x.abs().max(p.pos.z.abs()) >= 23.0 && p.pos.y > WATER_LEVEL));
        assert!(a.iter().any(|p| p.kind == 0) && a.iter().any(|p| p.kind == 2));
        let items = scenery(&a, 1.0); assert!(items.iter().all(|d| d.model.is_finite()));
    }
    #[test]
    fn lathe_faces_point_outward() {
        for (vs, is) in [lathe(&[(1.0, 0.0), (0.7, 1.0)], 10)] {
            for t in is.chunks(3) {
                let p = |k: usize| Vec3::from(vs[t[k] as usize].pos);
                let face = (p(1) - p(0)).cross(p(2) - p(0));
                if face.length() < 1e-6 { continue; }
                let n: Vec3 = (0..3).map(|k| Vec3::from(vs[t[k] as usize].normal)).sum();
                assert!(face.dot(n) > 0.0, "inward-facing triangle {t:?}");
            }
        }
    }
    #[test] fn water_is_deep_not_milky() {
        let src = include_str!("shader.wgsl");
        let rgb = |name: &str| -> [f32; 3] {
            let l = src.lines().find(|l| l.starts_with(&format!("const {name}"))).expect(name);
            let inner = &l[l.find('(').unwrap() + 1..l.rfind(')').unwrap()];
            let v: Vec<f32> = inner.split(',').map(|x| x.trim().parse().unwrap()).collect(); [v[0], v[1], v[2]]
        };
        let (sh, dp) = (rgb("WATER_SHALLOW"), rgb("WATER_DEEP"));
        let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        assert!(lum(sh) < 0.08 && lum(dp) < lum(sh) * 0.3, "water body stays dark and darkens with depth");
        assert!(sh[2] > sh[0] && dp[2] > dp[0], "blue-dominant, never grey/milky");
        assert!(src.contains("roughness = 0.045"), "tight crest highlights");
    }
    #[test] fn water_reflects_little_looking_down_and_more_at_grazing_angles() {
        let src = include_str!("shader.wgsl");
        let c = |n: &str| -> f32 { let l = src.lines().find(|l| l.starts_with(&format!("const {n}"))).expect(n);
            l[l.find('=').unwrap() + 1..l.find(';').unwrap()].trim().parse().unwrap() };
        let (lo, hi) = (c("WATER_REFL_MIN"), c("WATER_REFL_MAX"));
        let w = |ndv: f32| lo + (hi - lo) * (1.0 - ndv).clamp(0.0, 1.0).powi(4);
        assert!(w(0.7) < 0.05 && w(1.0) < 0.03, "steep views show the water body");
        assert!((0.20..=0.35).contains(&w(0.1)) && w(0.0) <= 0.35, "grazing views get a restrained sheen");
        assert!(src.contains("vec3<f32>(water_reflect(ndv)), water)"), "water uses the grazing curve");
    }
}
