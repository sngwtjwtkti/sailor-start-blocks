//! Modeling operators on PolyMesh: extrude, inset, bevel, loop cut, bridge, mirror.
use super::mesh::PolyMesh;
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// Region extrude: selected faces move along their averaged normal; side walls fill the region boundary.
pub fn extrude_region(m: &mut PolyMesh, sel: &[usize], dist: f32) {
    let set: HashSet<usize> = sel.iter().copied().collect();
    let n = sel.iter().map(|&f| m.face_normal(f)).sum::<Vec3>().normalize_or_zero();
    let mut dup: HashMap<u32, u32> = HashMap::new();
    let mut boundary = vec![];
    for &f in sel { let l = m.faces[f].clone(); for k in 0..l.len() { let (a, b) = (l[k], l[(k + 1) % l.len()]);
        let shared = m.find_he(b, a).and_then(|h| Some(m.he[h as usize].face as usize)).map_or(false, |o| set.contains(&o));
        if !shared { boundary.push((a, b)); } } }
    for &f in sel { for v in m.faces[f].clone() { dup.entry(v).or_insert_with(|| { m.pos.push(m.pos[v as usize] + n * dist); m.pos.len() as u32 - 1 }); } }
    for &f in sel { for v in m.faces[f].iter_mut() { *v = dup[v]; } }
    for (a, b) in boundary { m.faces.push(vec![a, b, dup[&b], dup[&a]]); }
    m.rebuild().expect("extrude keeps manifold");
}

/// Individual inset: each face gets an inner copy shrunk toward its centre by `amount` (0..1) plus a ring of quads.
pub fn inset_faces(m: &mut PolyMesh, sel: &[usize], amount: f32) -> Vec<usize> {
    let mut inner = vec![];
    for &f in sel { let l = m.faces[f].clone(); let c = m.face_center(f);
        let nl: Vec<u32> = l.iter().map(|&v| { m.pos.push(m.pos[v as usize].lerp(c, amount)); m.pos.len() as u32 - 1 }).collect();
        for k in 0..l.len() { let j = (k + 1) % l.len(); m.faces.push(vec![l[k], l[j], nl[j], nl[k]]); }
        m.faces[f] = nl; inner.push(f); }
    m.rebuild().expect("inset keeps manifold"); inner
}

/// Bevel (chamfer) selected edges: each endpoint slides `w` along its non-beveled edges; faces along the
/// edge get the slid corners, faces around the endpoint gain both corners, and a chamfer quad fills the gap.
/// `segments` > 1 adds loop cuts across each chamfer for a rounder profile once subdivided.
pub fn bevel_edges(m: &mut PolyMesh, edges: &[(u32, u32)], w: f32, segments: u32) {
    let es: HashSet<(u32, u32)> = edges.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).collect();
    let faces = m.faces.clone();
    let mut corner: HashMap<(usize, u32), u32> = HashMap::new();
    for (fi, l) in faces.iter().enumerate() { let n = l.len(); for k in 0..n { let v = l[k]; let p = l[(k + n - 1) % n]; let q = l[(k + 1) % n];
        let ep = es.contains(&(p, v)); let eq = es.contains(&(v, q)); if ep == eq { continue; }
        let pv = m.pos[v as usize]; let other = if ep { q } else { p };
        m.pos.push(pv + (m.pos[other as usize] - pv).normalize_or_zero() * w); corner.insert((fi, v), m.pos.len() as u32 - 1); } }
    let across = |m: &PolyMesh, x: u32, y: u32| m.find_he(x, y).map(|h| m.he[h as usize].face as usize);
    let mut chamfers = vec![]; let mut newfaces = faces.clone();
    for (fi, l) in faces.iter().enumerate() { let n = l.len(); let mut nl = vec![];
        for k in 0..n { let v = l[k]; let p = l[(k + n - 1) % n]; let q = l[(k + 1) % n];
            if let Some(&c) = corner.get(&(fi, v)) { nl.push(c); continue; }
            let cp = across(m, v, p).and_then(|g| corner.get(&(g, v)).copied()); let cq = across(m, q, v).and_then(|g| corner.get(&(g, v)).copied());
            match (cp, cq) { (Some(a), Some(b)) => { nl.push(a); nl.push(b); } _ => nl.push(v) } }
        newfaces[fi] = nl;
        for k in 0..n { let (a, b) = (l[k], l[(k + 1) % n]); if a < b && es.contains(&(a, b)) { if let Some(g) = across(m, b, a) {
            chamfers.push(vec![corner[&(fi, b)], corner[&(fi, a)], corner[&(g, a)], corner[&(g, b)]]); } } } }
    let first = newfaces.len(); newfaces.extend(chamfers);
    m.faces = newfaces; m.compact(); m.rebuild().expect("bevel keeps manifold");
    if segments > 1 {
        let rails: Vec<(u32, u32)> = (first..m.faces.len()).map(|c| (m.faces[c][1], m.faces[c][2])).collect();
        for (a, b) in rails { let mut cur = a; for s in 1..segments { let id = m.pos.len() as u32; loop_cut(m, cur, b, 1.0 / (segments - s + 1) as f32); cur = id; } }
    }
}

/// Loop cut: walk a quad edge ring starting at edge (a,b) and split each ring edge at `t`, connecting new verts.
pub fn loop_cut(m: &mut PolyMesh, a: u32, b: u32, t: f32) -> usize {
    let mut ring = vec![(a, b)]; let mut seen = HashSet::new(); seen.insert((a.min(b), a.max(b)));
    for dir in 0..2 { let (mut x, mut y) = if dir == 0 { (a, b) } else { (b, a) };
        loop { let Some(h) = m.find_he(x, y) else { break }; let f = m.he[h as usize].face as usize; if m.faces[f].len() != 4 { break; }
            let l = &m.faces[f]; let i = l.iter().position(|&v| v == x).unwrap(); let (nx, ny) = (l[(i + 3) % 4], l[(i + 2) % 4]);
            if !seen.insert((nx.min(ny), nx.max(ny))) { break; } ring.push((nx, ny)); x = nx; y = ny; } }
    let mut nv: HashMap<(u32, u32), u32> = HashMap::new();
    for &(x, y) in &ring { let p = m.pos[x as usize].lerp(m.pos[y as usize], t); m.pos.push(p); let id = m.pos.len() as u32 - 1; nv.insert((x, y), id); nv.insert((y, x), id); }
    let mut out = vec![];
    for l in m.faces.drain(..).collect::<Vec<_>>() {
        if l.len() == 4 { let hits: Vec<usize> = (0..4).filter(|&k| nv.contains_key(&(l[k], l[(k + 1) % 4]))).collect();
            if hits.len() == 2 && hits[1] == hits[0] + 2 { let k = hits[0]; let p = nv[&(l[k], l[k + 1])]; let q = nv[&(l[k + 2], l[(k + 3) % 4])];
                out.push(vec![l[k], p, q, l[(k + 3) % 4]]); out.push(vec![p, l[k + 1], l[k + 2], q]); continue; } }
        let mut nl = vec![]; for k in 0..l.len() { nl.push(l[k]); if let Some(&v) = nv.get(&(l[k], l[(k + 1) % l.len()])) { nl.push(v); } } out.push(nl);
    }
    m.faces = out; m.rebuild().expect("loop cut keeps manifold"); ring.len()
}

/// Bridge two boundary loops with a strip of quads (same vertex count; aligned by closest start, opposite winding).
pub fn bridge_loops(m: &mut PolyMesh, l1: &[u32], l2: &[u32]) -> bool {
    if l1.len() != l2.len() || l1.is_empty() { return false; }
    let n = l1.len(); let mut r2: Vec<u32> = l2.iter().rev().copied().collect();
    let best = (0..n).min_by(|&i, &j| { let c = |s: usize| (0..n).map(|k| m.pos[l1[k] as usize].distance(m.pos[r2[(k + s) % n] as usize])).sum::<f32>(); c(i).partial_cmp(&c(j)).unwrap() }).unwrap();
    r2.rotate_left(best);
    let before = m.faces.len();
    for k in 0..n { let j = (k + 1) % n; m.faces.push(vec![l1[j], l1[k], r2[k], r2[j]]); }
    if m.rebuild().is_ok() { return true; }
    for f in &mut m.faces[before..] { f.reverse(); } m.rebuild().is_ok()
}

/// Mirror across X, welding verts within `eps` of the plane (symmetric modeling).
pub fn mirror_x(m: &mut PolyMesh, eps: f32) {
    let n = m.pos.len(); let mut map = vec![0u32; n];
    for i in 0..n { let p = m.pos[i]; if p.x.abs() < eps { m.pos[i].x = 0.0; map[i] = i as u32; } else { m.pos.push(Vec3::new(-p.x, p.y, p.z)); map[i] = m.pos.len() as u32 - 1; } }
    let fl: Vec<Vec<u32>> = m.faces.iter().map(|f| f.iter().rev().map(|&v| map[v as usize]).collect()).collect();
    m.faces.extend(fl); m.rebuild().expect("mirror keeps manifold");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn extrude_top_of_cube_adds_volume() { let mut c = PolyMesh::cube(1.0); let top = (0..6).find(|&f| c.face_normal(f).y > 0.9).unwrap();
        extrude_region(&mut c, &[top], 1.0); assert!(c.is_closed()); assert_eq!(c.faces.len(), 10); assert!((c.signed_volume() - 12.0).abs() < 1e-3); }
    #[test] fn inset_keeps_closed_and_volume() { let mut c = PolyMesh::cube(1.0); inset_faces(&mut c, &[0, 1], 0.3); assert!(c.is_closed()); assert_eq!(c.faces.len(), 14); assert!((c.signed_volume() - 8.0).abs() < 1e-3); assert_eq!(c.euler_characteristic(), 2); }
    #[test] fn loop_cut_ring_around_cube() { let mut c = PolyMesh::cube(1.0); let n = loop_cut(&mut c, 0, 2, 0.5); assert_eq!(n, 4); assert_eq!(c.faces.len(), 10); assert!(c.is_closed()); assert!(c.faces.iter().all(|f| f.len() == 4)); }
    #[test] fn bridge_two_grids_makes_tube() { let mut a = PolyMesh::grid(1, 1.0); let mut b = PolyMesh::grid(1, 1.0); for p in &mut b.pos { p.y = 1.0; }
        // drop faces, keep loops: two open squares bridged
        let off = a.pos.len() as u32; a.pos.extend(b.pos.drain(..)); a.faces.clear(); a.faces.push(vec![0, 1, 3, 2]); a.faces.push(vec![off, off + 2, off + 3, off + 1]); a.rebuild().unwrap();
        let loops = a.boundary_loops(); assert!(bridge_loops(&mut a, &loops[0], &loops[1])); assert!(a.is_closed()); assert!(a.signed_volume().abs() > 0.99); }
    #[test] fn mirror_welds_center() { let g = PolyMesh::grid(2, 2.0); let faces: Vec<Vec<u32>> = g.faces.iter().filter(|f| f.iter().all(|&v| g.pos[v as usize].x >= -1e-6)).cloned().collect();
        let mut h = PolyMesh::new(g.pos.clone(), faces).unwrap(); h.compact(); h.rebuild().unwrap(); assert_eq!(h.pos.len(), 6);
        mirror_x(&mut h, 1e-4); assert_eq!(h.pos.len(), 9, "centre column welded"); assert_eq!(h.faces.len(), 4); assert_eq!(h.boundary_loops().len(), 1); }
    #[test] fn bevel_cube_edge_closed() { let mut c = PolyMesh::cube(1.0); bevel_edges(&mut c, &[(0, 2)], 0.2, 1); assert!(c.is_closed(), "bevel must keep the solid closed"); assert_eq!(c.faces.len(), 7); assert!(c.signed_volume() < 8.0 && c.signed_volume() > 7.9); }
}
