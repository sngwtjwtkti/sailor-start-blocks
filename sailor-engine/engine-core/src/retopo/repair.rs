//! Localized topology repair and seam stitching. A damaged joint, seam or socket area is healed in
//! place: defects are found per face, only vertices strictly inside the region move (relaxed and
//! re-projected on the source), and everything outside is left bit-for-bit untouched.
use super::index::SurfaceIndex;
use crate::dcc::mesh::PolyMesh;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Defect { Degenerate, Inverted, Folded }

pub fn face_defect(m: &PolyMesh, f: usize, src: &SurfaceIndex) -> Option<Defect> {
    let q = &m.faces[f]; let n = q.len(); let c = m.face_center(f);
    let mut area = Vec3::ZERO; for k in 0..n { area += m.pos[q[k] as usize].cross(m.pos[q[(k + 1) % n] as usize]); }
    let edge = (0..n).map(|k| m.pos[q[k] as usize].distance(m.pos[q[(k + 1) % n] as usize])).fold(0.0, f32::max);
    if area.length() * 0.5 < edge * edge * 1e-3 { return Some(Defect::Degenerate); }
    let sn = src.closest(c).n; if area.dot(sn) <= 0.0 { return Some(Defect::Inverted); }
    let an = area.normalize();
    for k in 0..n { let (p, v, w) = (m.pos[q[(k + n - 1) % n] as usize], m.pos[q[k] as usize], m.pos[q[(k + 1) % n] as usize]); if (v - p).cross(w - v).dot(an) <= 0.0 { return Some(Defect::Folded); } }
    None
}

pub fn defects(m: &PolyMesh, src: &SurfaceIndex, region: Option<(Vec3, f32)>) -> Vec<(usize, Defect)> {
    (0..m.faces.len()).filter(|&f| region.map_or(true, |(c, r)| m.face_center(f).distance(c) <= r)).filter_map(|f| face_defect(m, f, src).map(|d| (f, d))).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepairReport { pub region_faces: usize, pub defects_before: usize, pub defects_after: usize, pub moved_vertices: usize, pub iterations: usize }

/// Heal the faces within `radius` of `center`. Vertices on faces that leave the region stay pinned.
pub fn repair_region(m: &mut PolyMesh, src: &SurfaceIndex, center: Vec3, radius: f32, max_iters: usize) -> RepairReport {
    let region_faces: Vec<usize> = (0..m.faces.len()).filter(|&f| m.face_center(f).distance(center) <= radius).collect();
    let before = defects(m, src, Some((center, radius))).len();
    let mut free = vec![false; m.pos.len()]; for &f in &region_faces { for &v in &m.faces[f] { free[v as usize] = true; } }
    for f in 0..m.faces.len() { if m.face_center(f).distance(center) > radius { for &v in &m.faces[f] { free[v as usize] = false; } } }
    let moved = free.iter().filter(|&&b| b).count();
    let nb: Vec<Vec<u32>> = (0..m.pos.len() as u32).map(|v| m.one_ring(v)).collect();
    let mut it = 0;
    while it < max_iters { it += 1;
        let old = m.pos.clone();
        for v in 0..m.pos.len() { if !free[v] || nb[v].is_empty() { continue; } let c = nb[v].iter().map(|&u| old[u as usize]).sum::<Vec3>() / nb[v].len() as f32; m.pos[v] = src.closest(old[v].lerp(c, 0.7)).p; }
        if it >= 3 && defects(m, src, Some((center, radius))).is_empty() { break; }
    }
    RepairReport { region_faces: region_faces.len(), defects_before: before, defects_after: defects(m, src, Some((center, radius))).len(), moved_vertices: moved, iterations: it }
}

/// Weld boundary vertices closer than `eps` (seams between separately generated pieces).
pub fn stitch_seams(m: &PolyMesh, eps: f32) -> Result<(PolyMesh, usize), String> {
    let bverts: Vec<u32> = { let mut v: Vec<u32> = m.boundary_loops().into_iter().flatten().collect(); v.sort(); v.dedup(); v };
    let mut map: Vec<u32> = (0..m.pos.len() as u32).collect(); let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new(); let mut welded = 0;
    let cell = |p: Vec3| { let q = (p / eps.max(1e-9)).floor(); (q.x as i32, q.y as i32, q.z as i32) };
    for &v in &bverts { let p = m.pos[v as usize]; let c = cell(p); let mut hit = None;
        'o: for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 { if let Some(l) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) { for &u in l { if m.pos[u as usize].distance(p) <= eps { hit = Some(u); break 'o; } } } } } }
        match hit { Some(u) => { map[v as usize] = u; welded += 1; } None => grid.entry(c).or_default().push(v) } }
    let faces: Vec<Vec<u32>> = m.faces.iter().map(|f| { let mut g: Vec<u32> = f.iter().map(|&v| map[v as usize]).collect(); g.dedup(); if g.len() > 1 && g[0] == *g.last().unwrap() { g.pop(); } g }).filter(|f| f.len() >= 3).collect();
    let mut out = PolyMesh::new(m.pos.clone(), faces).map_err(|e| format!("stitch produced non-manifold seam: {e:?}"))?; out.compact(); out.rebuild().map_err(|e| format!("{e:?}"))?;
    Ok((out, welded))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifoldCheck { pub closed: bool, pub euler: i64, pub signed_volume: f32, pub outward: bool }
pub fn verify(m: &PolyMesh) -> ManifoldCheck { let v = m.signed_volume(); ManifoldCheck { closed: m.is_closed(), euler: m.euler_characteristic(), signed_volume: v, outward: v > 0.0 } }
