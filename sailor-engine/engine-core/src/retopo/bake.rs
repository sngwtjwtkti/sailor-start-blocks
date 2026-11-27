//! Multi-resolution detail baker. The quad cage gets a per-quad tile atlas (Ptex-style: every quad
//! owns a T×T texel tile with a one-texel gutter, so there is no overlap and no unwrap distortion).
//! For each texel the bilinear cage point is matched to the dense source surface (closest point,
//! cage-less bake): tangent-space normal, signed displacement along the cage normal, and
//! distance-field ambient occlusion from the bundle's implicit field.
use super::index::SurfaceIndex;
use crate::canon::geometry_bundle::{DetailMaps, ImplicitField};
use crate::dcc::mesh::PolyMesh;
use crate::forge::mesher::Grid;
use crate::forge::routes::trilinear;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub const TILE: u32 = 8;
const STRIDE: u32 = TILE + 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BakeReport { pub width: u32, pub height: u32, pub tiles: usize, pub normal_error_low_deg: f32, pub normal_error_baked_deg: f32, pub detail_retention: f32,
    pub displacement_error_before: f32, pub displacement_error_after: f32, pub ao_mean: f32 }

struct Frame { p: Vec3, n: Vec3, t: Vec3, b: Vec3 }

fn frame(m: &PolyMesh, vn: &[Vec3], f: usize, uv: Vec2) -> Frame {
    let q = &m.faces[f]; let [a, b, c, d] = [0, 1, 2, 3].map(|k| q[k] as usize);
    let bl = |x: Vec3, y: Vec3, z: Vec3, w: Vec3| x * (1.0 - uv.x) * (1.0 - uv.y) + y * uv.x * (1.0 - uv.y) + z * uv.x * uv.y + w * (1.0 - uv.x) * uv.y;
    let p = bl(m.pos[a], m.pos[b], m.pos[c], m.pos[d]); let n = bl(vn[a], vn[b], vn[c], vn[d]).normalize_or(Vec3::Y);
    let du = (m.pos[b] - m.pos[a]) * (1.0 - uv.y) + (m.pos[c] - m.pos[d]) * uv.y;
    let t = (du - n * du.dot(n)).normalize_or(n.any_orthonormal_vector()); Frame { p, n, t, b: n.cross(t) }
}

fn grid_of(f: &ImplicitField) -> Grid { Grid { origin: f.origin.into(), h: f.voxel_size, dims: f.dims, values: f.values.clone() } }

fn ao_at(g: &Grid, p: Vec3, n: Vec3) -> f32 {
    let step = g.h * 1.5; let (mut occ, mut wsum) = (0.0, 0.0);
    for i in 1..=5 { let d = step * i as f32; let s = trilinear(g, p + n * d).max(0.0); let w = 0.5f32.powi(i - 1); occ += w * ((d - s) / d).clamp(0.0, 1.0); wsum += w; }
    1.0 - occ / wsum
}

pub fn atlas_dims(quads: usize) -> (u32, u32, u32) { let cols = (quads as f32).sqrt().ceil().max(1.0) as u32; let rows = (quads as u32 + cols - 1) / cols; (cols, cols * STRIDE, rows.max(1) * STRIDE) }

/// Per-face-corner UVs into the tile atlas (quads only).
pub fn tile_uvs(quads: usize) -> Vec<[[f32; 2]; 4]> {
    let (cols, w, h) = atlas_dims(quads);
    (0..quads as u32).map(|i| { let (x0, y0) = ((i % cols) * STRIDE + 1, (i / cols) * STRIDE + 1);
        let u = |x: u32, y: u32| [x as f32 / w as f32, y as f32 / h as f32];
        [u(x0, y0), u(x0 + TILE, y0), u(x0 + TILE, y0 + TILE), u(x0, y0 + TILE)] }).collect()
}

pub fn bake(m: &PolyMesh, src: &SurfaceIndex, field: Option<&ImplicitField>) -> (DetailMaps, BakeReport) {
    assert!(m.faces.iter().all(|f| f.len() == 4), "bake expects an all-quad cage");
    let vn = m.vertex_normals(); let nq = m.faces.len(); let (cols, w, h) = atlas_dims(nq);
    let g = field.map(grid_of);
    let mut normal = vec![128u8; (w * h * 3) as usize]; let mut ao = vec![255u8; (w * h) as usize]; let mut heights = vec![0f32; (w * h) as usize];
    let mut range = 1e-6f32;
    for f in 0..nq { let (x0, y0) = ((f as u32 % cols) * STRIDE, (f as u32 / cols) * STRIDE);
        for y in 0..STRIDE { for x in 0..STRIDE {
            let uv = Vec2::new(((x as f32 - 1.0 + 0.5) / TILE as f32).clamp(0.0, 1.0), ((y as f32 - 1.0 + 0.5) / TILE as f32).clamp(0.0, 1.0));
            let fr = frame(m, &vn, f, uv); let hit = src.closest(fr.p);
            let ts = Vec3::new(hit.n.dot(fr.t), hit.n.dot(fr.b), hit.n.dot(fr.n)).normalize_or(Vec3::Z);
            let i = ((y0 + y) * w + x0 + x) as usize;
            for k in 0..3 { normal[i * 3 + k] = ((ts[k] * 0.5 + 0.5) * 255.0).round() as u8; }
            let d = (hit.p - fr.p).dot(fr.n); heights[i] = d; range = range.max(d.abs());
            if let Some(g) = &g { ao[i] = (ao_at(g, hit.p, hit.n).clamp(0.0, 1.0) * 255.0).round() as u8; }
        } } }
    let height: Vec<u16> = heights.iter().map(|&d| ((d / range * 0.5 + 0.5).clamp(0.0, 1.0) * 65535.0).round() as u16).collect();
    let maps = DetailMaps { tile: TILE, width: w, height: h, face_uvs: tile_uvs(nq), normal_rgb: normal, ao, displacement: height, displacement_range_m: range };
    // Evaluate at off-texel sample points with bilinear map lookup.
    let (mut el, mut eb, mut db, mut da) = (0.0f64, 0.0f64, 0.0f64, 0.0f64); let mut cnt = 0usize;
    let samples = [Vec2::new(0.23, 0.31), Vec2::new(0.71, 0.58), Vec2::new(0.47, 0.86), Vec2::new(0.9, 0.12)];
    for f in (0..nq).step_by((nq / 3000).max(1)) { for s in samples {
        let fr = frame(m, &vn, f, s); let hit = src.closest(fr.p);
        let (nm, hh) = maps.sample(f, s); let nb = (fr.t * nm.x + fr.b * nm.y + fr.n * nm.z).normalize_or(fr.n);
        el += fr.n.dot(hit.n).clamp(-1.0, 1.0).acos().to_degrees() as f64; eb += nb.dot(hit.n).clamp(-1.0, 1.0).acos().to_degrees() as f64;
        db += fr.p.distance(hit.p) as f64; da += (fr.p + fr.n * hh).distance(hit.p) as f64; cnt += 1; } }
    let c = cnt.max(1) as f64; let (el, eb) = ((el / c) as f32, (eb / c) as f32);
    let rep = BakeReport { width: w, height: h, tiles: nq, normal_error_low_deg: el, normal_error_baked_deg: eb, detail_retention: if el > 1e-6 { 1.0 - eb / el } else { 1.0 },
        displacement_error_before: (db / c) as f32, displacement_error_after: (da / c) as f32, ao_mean: maps.ao.iter().map(|&a| a as f32 / 255.0).sum::<f32>() / maps.ao.len().max(1) as f32 };
    (maps, rep)
}
