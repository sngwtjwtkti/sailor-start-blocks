//! Streamed level-of-detail terrain for effectively unbounded worlds.
//! A quadtree is refined around the camera: every tile is the same 32x32 grid (so cost per tile is constant), tile size doubles per level,
//! so ground detail halves with distance. Tiles are crack-free thanks to skirts, culled against the view frustum, and cached by key so
//! moving the camera only builds the handful of tiles that newly appear. Heights come from `terrain::height`, which is defined everywhere.
use crate::{lod::Frustum, mesh::Vertex, terrain};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

pub const GRID: u32 = 32;            // quads per tile edge
pub const BASE_SIZE: f32 = 32.0;     // level 0 tile edge in metres (1 m vertex spacing)
pub const MAX_LEVEL: u8 = 7;         // 4096 m tiles at the top: the world reaches ~12 km each way
pub const SPLIT: f32 = 1.5;          // a tile splits while the camera is closer than SPLIT * its size
const H_MIN: f32 = -6.0; const H_MAX: f32 = 40.0; // conservative terrain height bounds for culling

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey { pub x: i32, pub z: i32, pub level: u8 }
impl TileKey {
    pub fn size(&self) -> f32 { BASE_SIZE * (1u32 << self.level) as f32 }
    pub fn origin(&self) -> (f32, f32) { (self.x as f32 * self.size(), self.z as f32 * self.size()) }
    pub fn spacing(&self) -> f32 { self.size() / GRID as f32 }
    pub fn center(&self) -> Vec3 { let (x, z) = self.origin(); let h = self.size() * 0.5; Vec3::new(x + h, (H_MIN + H_MAX) * 0.5, z + h) }
    /// Horizontal distance from `p` to the tile's rectangle (0 inside).
    pub fn dist(&self, p: Vec3) -> f32 {
        let (x0, z0) = self.origin(); let s = self.size();
        let dx = (x0 - p.x).max(0.0).max(p.x - (x0 + s)); let dz = (z0 - p.z).max(0.0).max(p.z - (z0 + s));
        (dx * dx + dz * dz).sqrt()
    }
    fn children(&self) -> [TileKey; 4] { let l = self.level - 1; let (x, z) = (self.x * 2, self.z * 2);
        [TileKey { x, z, level: l }, TileKey { x: x + 1, z, level: l }, TileKey { x, z: z + 1, level: l }, TileKey { x: x + 1, z: z + 1, level: l }] }
    fn visible(&self, f: &Frustum) -> bool { let h = self.size() * 0.5; f.aabb_visible(self.center(), Vec3::new(h, (H_MAX - H_MIN) * 0.5, h)) }
}

/// The leaf tiles to draw for a camera at `cam`. Without a frustum everything around the camera is returned (used for coverage checks).
pub fn select(cam: Vec3, frustum: Option<&Frustum>) -> Vec<TileKey> {
    let top = TileKey { x: 0, z: 0, level: MAX_LEVEL }.size();
    let (cx, cz) = ((cam.x / top).floor() as i32, (cam.z / top).floor() as i32);
    let mut out = vec![];
    for dz in -1..=1 { for dx in -1..=1 { refine(TileKey { x: cx + dx, z: cz + dz, level: MAX_LEVEL }, cam, frustum, &mut out); } }
    out
}
fn refine(t: TileKey, cam: Vec3, f: Option<&Frustum>, out: &mut Vec<TileKey>) {
    if let Some(f) = f { if !t.visible(f) && t.dist(cam) > t.size() * 0.0 + 1.0 { return; } }
    if t.level > 0 && t.dist(cam) < t.size() * SPLIT { for c in t.children() { refine(c, cam, f, out); } } else { out.push(t); }
}

fn normal_at(x: f32, z: f32, e: f32) -> Vec3 {
    Vec3::new(terrain::height(x - e, z) - terrain::height(x + e, z), 2.0 * e, terrain::height(x, z - e) - terrain::height(x, z + e)).normalize()
}
fn vert(p: Vec3, n: Vec3) -> Vertex {
    let t = if n.y.abs() < 0.99 { Vec3::Y.cross(n).normalize() } else { Vec3::X };
    Vertex { pos: p.into(), normal: n.into(), uv: [p.x, p.z], tangent: t.extend(1.0).into(), joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }
}
/// Mesh for one tile: (GRID+1)^2 surface vertices plus a skirt ring dropped below the border to hide seams between LODs.
pub fn tile_mesh(k: TileKey) -> (Vec<Vertex>, Vec<u32>) {
    let n = GRID; let (x0, z0) = k.origin(); let sp = k.spacing(); let e = sp.max(0.25) * 0.5;
    let skirt = sp * 2.5 + 0.5;
    let mut vs = Vec::with_capacity(((n + 1) * (n + 1) + 4 * (n + 1)) as usize); let mut is = vec![];
    for j in 0..=n { for i in 0..=n { let (x, z) = (x0 + i as f32 * sp, z0 + j as f32 * sp); vs.push(vert(Vec3::new(x, terrain::height(x, z), z), normal_at(x, z, e))); } }
    for j in 0..n { for i in 0..n { let a = j * (n + 1) + i; let b = a + n + 1; is.extend([a, b, a + 1, a + 1, b, b + 1]); } }
    // Skirts: duplicate each border vertex lower down and stitch a strip (wound to face outward).
    let border: [Vec<u32>; 4] = [(0..=n).map(|i| i).collect(), (0..=n).map(|i| n * (n + 1) + i).rev().collect(),
        (0..=n).map(|j| j * (n + 1)).rev().collect(), (0..=n).map(|j| j * (n + 1) + n).collect()];
    for edge in &border {
        let base = vs.len() as u32;
        for &vi in edge { let mut v = vs[vi as usize]; v.pos[1] -= skirt; vs.push(v); }
        for s in 0..(edge.len() as u32 - 1) { let (a, b) = (edge[s as usize], edge[s as usize + 1]); let (c, d) = (base + s, base + s + 1);
            is.extend([a, b, c, b, d, c, a, c, b, b, c, d]); } // both windings: the skirt is only a seam filler, visible from either side
    }
    (vs, is)
}

/// Tracks which tiles are resident. `update` returns what to build and what can be dropped; tiles used recently are kept to avoid thrash.
pub struct TileCache { pub resident: HashMap<TileKey, u64>, frame: u64, pub capacity: usize }
impl TileCache {
    pub fn new(capacity: usize) -> Self { Self { resident: HashMap::new(), frame: 0, capacity } }
    pub fn update(&mut self, wanted: &[TileKey]) -> (Vec<TileKey>, Vec<TileKey>) {
        self.frame += 1; let mut build = vec![];
        for k in wanted { if self.resident.insert(*k, self.frame).is_none() { build.push(*k); } }
        let mut drop = vec![];
        if self.resident.len() > self.capacity {
            let want: HashSet<_> = wanted.iter().collect(); let mut old: Vec<_> = self.resident.iter().filter(|(k, _)| !want.contains(k)).map(|(k, f)| (*f, *k)).collect();
            old.sort(); let excess = self.resident.len() - self.capacity;
            for (_, k) in old.into_iter().take(excess) { self.resident.remove(&k); drop.push(k); }
        }
        (build, drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area(ts: &[TileKey]) -> f64 { ts.iter().map(|t| (t.size() as f64).powi(2)).sum() }
    #[test] fn tiles_cover_the_world_exactly_without_overlap() {
        for cam in [Vec3::ZERO, Vec3::new(1234.5, 5.0, -777.0), Vec3::new(-50_000.0, 3.0, 20_000.0)] {
            let t = select(cam, None); let top = TileKey { x: 0, z: 0, level: MAX_LEVEL }.size() as f64;
            assert!((area(&t) - 9.0 * top * top).abs() < 1.0, "area {} at {cam}", area(&t));
            let leaves: HashSet<_> = t.iter().copied().collect(); for k in &t { let mut a = *k; while a.level < MAX_LEVEL { a = TileKey { x: a.x.div_euclid(2), z: a.z.div_euclid(2), level: a.level + 1 }; assert!(!leaves.contains(&a), "{k:?} overlaps {a:?}"); } }
        }
    }
    #[test] fn detail_falls_with_distance_and_the_count_stays_small() {
        let cam = Vec3::new(10.0, 2.0, 10.0); let t = select(cam, None);
        assert!(t.len() < 400, "{} tiles", t.len());
        let near = t.iter().filter(|k| k.dist(cam) < 20.0).map(|k| k.level).max().unwrap(); assert_eq!(near, 0, "ground under the player is full detail");
        let far = t.iter().filter(|k| k.dist(cam) > 3000.0).map(|k| k.level).min().unwrap(); assert!(far >= 4, "far ground is coarse: {far}");
        for k in &t { if k.level > 0 { assert!(k.dist(cam) >= k.size() * SPLIT - 1e-3, "{k:?} should have split"); } assert!(k.level == 0 || k.dist(cam) < 1e9); }
        let mut by = [0usize; 8]; for k in &t { by[k.level as usize] += 1; } assert!(by.iter().all(|&c| c < 80), "{by:?}");
    }
    #[test] fn a_huge_world_costs_the_same_as_a_small_one() {
        let a = select(Vec3::ZERO, None).len() as i64; let b = select(Vec3::new(9.0e6, 0.0, -4.0e6), None).len() as i64; assert!((a - b).abs() < 120, "{a} vs {b}");
    }
    #[test] fn frustum_culling_drops_tiles_behind_the_camera() {
        let cam = Vec3::new(0.0, 6.0, 0.0);
        let vp = glam::Mat4::perspective_rh(1.0, 1.6, 0.1, 6000.0) * glam::Mat4::look_at_rh(cam, cam + Vec3::Z * 100.0, Vec3::Y);
        let f = Frustum::from_view_proj(vp); let all = select(cam, None); let seen = select(cam, Some(&f));
        assert!(seen.len() < all.len() * 3 / 4, "{} of {}", seen.len(), all.len());
        assert!(seen.iter().all(|k| k.center().z + k.size() > -1.0), "nothing wholly behind the camera");
        assert!(seen.iter().any(|k| k.level == 0), "the ground at the player's feet is kept");
    }
    #[test] fn tile_meshes_follow_the_terrain_and_are_well_formed() {
        let k = TileKey { x: 3, z: -2, level: 1 }; let (vs, is) = tile_mesh(k);
        let (x0, z0) = k.origin(); let sp = k.spacing();
        for (i, j) in [(0u32, 0u32), (5, 9), (32, 32), (17, 0)] { let v = vs[(j * (GRID + 1) + i) as usize]; let (x, z) = (x0 + i as f32 * sp, z0 + j as f32 * sp);
            assert!((v.pos[1] - terrain::height(x, z)).abs() < 1e-4 && (v.pos[0] - x).abs() < 1e-4 && (v.pos[2] - z).abs() < 1e-4); }
        assert!(is.iter().all(|&i| (i as usize) < vs.len()) && is.len() % 3 == 0);
        assert!(vs.iter().all(|v| { let n = Vec3::from(v.normal); (n.length() - 1.0).abs() < 1e-3 && v.pos.iter().all(|c| c.is_finite()) }));
        assert!(vs.len() as u32 == (GRID + 1) * (GRID + 1) + 4 * (GRID + 1));
    }
    #[test] fn neighbours_of_the_same_level_share_their_border_exactly() {
        let (a, _) = tile_mesh(TileKey { x: 0, z: 0, level: 2 }); let (b, _) = tile_mesh(TileKey { x: 1, z: 0, level: 2 });
        for j in 0..=GRID { let va = a[(j * (GRID + 1) + GRID) as usize]; let vb = b[(j * (GRID + 1)) as usize]; assert_eq!(va.pos, vb.pos, "row {j}"); }
    }
    #[test] fn skirts_hide_the_gap_between_levels() {
        // A coarse tile next to a fine one: the coarse edge, linearly interpolated, never strays from the true ground by more than the skirt depth.
        let k = TileKey { x: 0, z: 0, level: 3 }; let (x0, z0) = k.origin(); let sp = k.spacing(); let skirt = sp * 2.5 + 0.5; let mut worst: f32 = 0.0;
        for i in 0..GRID { let (xa, xb) = (x0 + i as f32 * sp, x0 + (i + 1) as f32 * sp); let (ha, hb) = (terrain::height(xa, z0), terrain::height(xb, z0));
            for s in 1..8 { let t = s as f32 / 8.0; let truth = terrain::height(xa + (xb - xa) * t, z0); worst = worst.max((ha + (hb - ha) * t - truth).abs()); } }
        assert!(worst < skirt, "gap {worst} vs skirt {skirt}");
    }
    #[test] fn moving_a_little_builds_only_a_few_new_tiles() {
        let mut c = TileCache::new(600); let (first, _) = c.update(&select(Vec3::new(0.0, 2.0, 0.0), None)); assert!(first.len() > 50);
        let (next, _) = c.update(&select(Vec3::new(3.0, 2.0, 1.0), None)); assert!(next.len() <= first.len() / 4, "{} of {}", next.len(), first.len());
        let (same, drop) = c.update(&select(Vec3::new(3.0, 2.0, 1.0), None)); assert!(same.is_empty() && drop.is_empty());
        let mut small = TileCache::new(10); small.update(&select(Vec3::ZERO, None)); let (_, d) = small.update(&select(Vec3::new(5000.0, 0.0, 0.0), None)); assert!(!d.is_empty() && small.resident.len() <= 10 + select(Vec3::new(5000.0, 0.0, 0.0), None).len());
    }
}
