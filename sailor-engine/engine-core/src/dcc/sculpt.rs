//! Digital sculpting: spatially-indexed brush dabs (draw, clay, inflate, smooth, flatten, pinch, crease, grab),
//! X-symmetry, strokes with spacing, and dynamic topology (adaptive split/collapse/flip around the brush).
use super::mesh::PolyMesh;
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// Uniform spatial hash for radius queries (rebuilt per stroke; O(k) per dab).
pub struct SpatialHash { cell: f32, map: HashMap<(i32, i32, i32), Vec<u32>> }
impl SpatialHash {
    pub fn new(pos: &[Vec3], cell: f32) -> Self { let mut map: HashMap<_, Vec<u32>> = HashMap::new(); for (i, p) in pos.iter().enumerate() { map.entry(Self::k(*p, cell)).or_default().push(i as u32); } SpatialHash { cell, map } }
    fn k(p: Vec3, c: f32) -> (i32, i32, i32) { ((p.x / c).floor() as i32, (p.y / c).floor() as i32, (p.z / c).floor() as i32) }
    pub fn query(&self, pos: &[Vec3], c: Vec3, r: f32) -> Vec<u32> { let lo = Self::k(c - Vec3::splat(r), self.cell); let hi = Self::k(c + Vec3::splat(r), self.cell); let mut out = vec![];
        for x in lo.0..=hi.0 { for y in lo.1..=hi.1 { for z in lo.2..=hi.2 { if let Some(v) = self.map.get(&(x, y, z)) { out.extend(v.iter().filter(|&&i| pos[i as usize].distance(c) <= r)); } } } } out }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush { Draw, Clay, Inflate, Smooth, Flatten, Pinch, Crease, Grab(Vec3) }

#[derive(Clone, Copy, Debug)]
pub struct Dab { pub center: Vec3, pub radius: f32, pub strength: f32, pub brush: Brush }

/// Smooth falloff (Blender "smooth" curve): 1 at centre, 0 at radius, zero slope at both ends.
pub fn falloff(d: f32, r: f32) -> f32 { let x = (1.0 - d / r).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) }

pub struct Sculptor { pub symmetry_x: bool, pub neighbours: Vec<Vec<u32>>, pub normals: Vec<Vec3> }
impl Sculptor {
    pub fn new(m: &PolyMesh) -> Self { let mut s = Sculptor { symmetry_x: false, neighbours: vec![], normals: vec![] }; s.refresh(m); s }
    pub fn refresh(&mut self, m: &PolyMesh) { self.neighbours = (0..m.pos.len() as u32).map(|v| m.one_ring(v)).collect(); self.normals = m.vertex_normals(); }
    pub fn dab(&mut self, m: &mut PolyMesh, d: Dab) {
        self.dab_once(m, d);
        if self.symmetry_x { let mut e = d; e.center.x = -e.center.x; if let Brush::Grab(g) = d.brush { e.brush = Brush::Grab(Vec3::new(-g.x, g.y, g.z)); } self.dab_once(m, e); }
        self.normals = m.vertex_normals();
    }
    fn dab_once(&self, m: &mut PolyMesh, d: Dab) {
        let hash = SpatialHash::new(&m.pos, d.radius); let hit = hash.query(&m.pos, d.center, d.radius); if hit.is_empty() { return; }
        let w: Vec<f32> = hit.iter().map(|&v| falloff(m.pos[v as usize].distance(d.center), d.radius)).collect();
        let wsum: f32 = w.iter().sum::<f32>().max(1e-6);
        let area_n = hit.iter().zip(&w).map(|(&v, &k)| self.normals[v as usize] * k).sum::<Vec3>().normalize_or_zero();
        let area_c = hit.iter().zip(&w).map(|(&v, &k)| m.pos[v as usize] * k).sum::<Vec3>() / wsum;
        let old = m.pos.clone(); let s = d.strength * d.radius;
        for (&v, &k) in hit.iter().zip(&w) { let p = old[v as usize]; let n = self.normals[v as usize]; let i = v as usize;
            let lap = || { let nb = &self.neighbours[i]; if nb.is_empty() { p } else { nb.iter().map(|&u| old[u as usize]).sum::<Vec3>() / nb.len() as f32 } };
            m.pos[i] = match d.brush {
                Brush::Draw => p + area_n * s * k,
                Brush::Inflate => p + n * s * k,
                Brush::Smooth => p.lerp(lap(), (d.strength * k).clamp(0.0, 1.0)),
                Brush::Flatten => { let h = (p - area_c).dot(area_n); p - area_n * h * (d.strength * k).clamp(0.0, 1.0) }
                Brush::Clay => { // push toward a plane lifted above the area centre; only moves points below it (builds up mass)
                    let plane = area_c + area_n * s; let h = (p - plane).dot(area_n); if h < 0.0 { p - area_n * h * (d.strength * k).clamp(0.0, 1.0) } else { p } }
                Brush::Pinch => p + (d.center - p - area_n * (d.center - p).dot(area_n)) * (d.strength * k).clamp(0.0, 1.0),
                Brush::Crease => { let toward = d.center - p - area_n * (d.center - p).dot(area_n); p + toward * (d.strength * k * 0.5).clamp(0.0, 1.0) - area_n * s * k }
                Brush::Grab(delta) => p + delta * k,
            }; }
    }
    /// A stroke along a polyline, placing dabs every `spacing * radius` (Blender's stroke spacing).
    pub fn stroke(&mut self, m: &mut PolyMesh, path: &[Vec3], radius: f32, strength: f32, brush: Brush, spacing: f32) -> usize {
        let step = (radius * spacing).max(1e-4); let mut n = 0; let mut carry = 0.0;
        for w in path.windows(2) { let len = w[0].distance(w[1]); let mut t = carry; while t <= len { self.dab(m, Dab { center: w[0].lerp(w[1], t / len.max(1e-6)), radius, strength, brush }); n += 1; t += step; } carry = t - len; }
        n
    }
}

/// Dynamic topology around a brush: split edges longer than `detail`, collapse those shorter than 0.4×detail,
/// then flip toward valence 6. Mesh must be all triangles. Returns (splits, collapses).
pub fn dyntopo(m: &mut PolyMesh, center: Vec3, radius: f32, detail: f32) -> (usize, usize) {
    assert!(m.faces.iter().all(|f| f.len() == 3), "dyntopo runs on triangle meshes");
    let inside = |m: &PolyMesh, a: u32, b: u32| (m.pos[a as usize] + m.pos[b as usize]).distance(center * 2.0) * 0.5 <= radius;
    let mut splits = 0;
    for _ in 0..6 { // red-green refinement pass, one rebuild per pass
        let long: HashSet<(u32, u32)> = m.edges().into_iter().filter(|&(a, b)| inside(m, a, b) && m.pos[a as usize].distance(m.pos[b as usize]) > detail).map(|(a, b)| (a.min(b), a.max(b))).collect();
        if long.is_empty() { break; }
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new(); for &(a, b) in &long { m.pos.push((m.pos[a as usize] + m.pos[b as usize]) * 0.5); mid.insert((a, b), m.pos.len() as u32 - 1); }
        let g = |a: u32, b: u32| mid.get(&(a.min(b), a.max(b))).copied();
        let mut out = vec![];
        for f in &m.faces { let (a, b, c) = (f[0], f[1], f[2]);
            match (g(a, b), g(b, c), g(c, a)) {
                (None, None, None) => out.push(f.clone()),
                (Some(x), Some(y), Some(z)) => { out.extend([vec![a, x, z], vec![x, b, y], vec![z, y, c], vec![x, y, z]]); }
                (Some(x), None, None) => { out.extend([vec![a, x, c], vec![x, b, c]]); }
                (None, Some(y), None) => { out.extend([vec![b, y, a], vec![y, c, a]]); }
                (None, None, Some(z)) => { out.extend([vec![c, z, b], vec![z, a, b]]); }
                (Some(x), Some(y), None) => { out.extend([vec![x, b, y], vec![a, x, y], vec![a, y, c]]); }
                (None, Some(y), Some(z)) => { out.extend([vec![y, c, z], vec![b, y, z], vec![b, z, a]]); }
                (Some(x), None, Some(z)) => { out.extend([vec![z, a, x], vec![c, z, x], vec![c, x, b]]); }
            } }
        splits += long.len(); m.faces = out; m.rebuild().expect("refinement keeps manifold");
    }
    let mut collapses = 0;
    loop { let short = m.edges().into_iter().find(|&(a, b)| inside(m, a, b) && m.pos[a as usize].distance(m.pos[b as usize]) < detail * 0.4 && !is_boundary(m, a) && !is_boundary(m, b));
        let Some((a, b)) = short else { break }; if !m.collapse_edge(a, b) { break; } collapses += 1; if collapses > 10_000 { break; } }
    m.compact(); let _ = m.rebuild();
    // valence-improving flips in the region
    for (a, b) in m.edges() { if !inside(m, a, b) { continue; } let Some(h) = m.find_he(a, b) else { continue }; let Some(t) = m.he[h as usize].twin else { continue };
        let c = m.he[m.he[h as usize].prev as usize].origin; let d = m.he[m.he[t as usize].prev as usize].origin;
        let val = |v: u32| m.one_ring(v).len() as i32; let dev = |va: i32, vb: i32, vc: i32, vd: i32| (va - 6).abs() + (vb - 6).abs() + (vc - 6).abs() + (vd - 6).abs();
        let (va, vb, vc, vd) = (val(a), val(b), val(c), val(d)); if dev(va - 1, vb - 1, vc + 1, vd + 1) < dev(va, vb, vc, vd) { m.flip_edge(a, b); } }
    (splits, collapses)
}
fn is_boundary(m: &PolyMesh, v: u32) -> bool { m.vert_he[v as usize].map_or(true, |h| m.he[h as usize].twin.is_none()) }

pub fn triangulated(m: &PolyMesh) -> PolyMesh { PolyMesh::new(m.pos.clone(), m.triangulate().iter().map(|t| t.to_vec()).collect()).unwrap() }

#[cfg(test)]
mod tests {
    use super::*;
    fn sphere() -> PolyMesh { PolyMesh::uv_sphere(32, 16, 1.0) }
    #[test] fn draw_raises_only_inside_radius() { let mut m = sphere(); let mut s = Sculptor::new(&m); let top = m.pos[0];
        let far = m.pos.len() - 1; let before = m.pos[far]; s.dab(&mut m, Dab { center: top, radius: 0.4, strength: 0.5, brush: Brush::Draw });
        assert!(m.pos[0].y > 1.15); assert_eq!(m.pos[far], before); }
    #[test] fn inflate_grows_volume_smooth_reduces_noise() { let mut m = sphere(); let v0 = m.signed_volume(); let mut s = Sculptor::new(&m);
        s.dab(&mut m, Dab { center: Vec3::X, radius: 0.6, strength: 0.2, brush: Brush::Inflate }); assert!(m.signed_volume() > v0);
        let mut n = sphere(); for (i, p) in n.pos.iter_mut().enumerate() { *p *= 1.0 + if i % 2 == 0 { 0.05 } else { -0.05 }; }
        let rough = |m: &PolyMesh| m.pos.iter().map(|p| (p.length() - 1.0).abs()).sum::<f32>(); let r0 = rough(&n); let mut s = Sculptor::new(&n);
        for _ in 0..5 { s.dab(&mut n, Dab { center: Vec3::Y, radius: 3.0, strength: 0.5, brush: Brush::Smooth }); } assert!(rough(&n) < r0 * 0.7); }
    #[test] fn symmetry_mirrors_the_dab() { let mut m = sphere(); let mut s = Sculptor::new(&m); s.symmetry_x = true;
        s.dab(&mut m, Dab { center: Vec3::new(0.7, 0.7, 0.0).normalize(), radius: 0.3, strength: 0.4, brush: Brush::Draw });
        let maxx = m.pos.iter().map(|p| p.x).fold(f32::MIN, f32::max); let minx = m.pos.iter().map(|p| p.x).fold(f32::MAX, f32::min); assert!((maxx + minx).abs() < 0.02); }
    #[test] fn grab_moves_patch_and_flatten_flattens() { let mut g = PolyMesh::grid(20, 2.0); let mut s = Sculptor::new(&g);
        s.dab(&mut g, Dab { center: Vec3::ZERO, radius: 0.5, strength: 1.0, brush: Brush::Grab(Vec3::Y * 0.4) }); let c = g.pos[220]; assert!((c.y - 0.4).abs() < 1e-4);
        for _ in 0..20 { s.dab(&mut g, Dab { center: Vec3::ZERO, radius: 0.7, strength: 0.8, brush: Brush::Flatten }); } assert!(g.pos[220].y < 0.2); }
    #[test] fn crease_cuts_a_groove() { let mut g = PolyMesh::grid(30, 2.0); let mut s = Sculptor::new(&g); s.stroke(&mut g, &[Vec3::new(-0.6, 0.0, 0.0), Vec3::new(0.6, 0.0, 0.0)], 0.2, 0.3, Brush::Crease, 0.25);
        let mid = g.pos.iter().filter(|p| p.x.abs() < 0.3 && p.z.abs() < 0.05).map(|p| p.y).fold(0.0f32, f32::min); assert!(mid < -0.03); }
    #[test] fn dyntopo_adds_detail_locally_and_stays_closed() { let mut m = triangulated(&PolyMesh::uv_sphere(16, 8, 1.0)); let n0 = m.faces.len();
        let (s, _) = dyntopo(&mut m, Vec3::Y, 0.5, 0.08); assert!(s > 0); assert!(m.faces.len() > n0); assert!(m.is_closed()); assert_eq!(m.euler_characteristic(), 2);
        let bottom_edges = m.edges().iter().filter(|&&(a, b)| m.pos[a as usize].y < -0.5 && m.pos[b as usize].y < -0.5).map(|&(a, b)| m.pos[a as usize].distance(m.pos[b as usize])).fold(0.0f32, f32::max); assert!(bottom_edges > 0.15, "far region untouched"); }
}
