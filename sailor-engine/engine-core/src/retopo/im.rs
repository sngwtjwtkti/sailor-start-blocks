//! Field-aligned quad extraction after Jakob et al., "Instant Field-Aligned Meshes" (2015):
//! a 4-RoSy position field is smoothed on a dense triangle mesh so every vertex snaps to a local
//! integer lattice aligned with the (semantically guided) orientation field; vertices that land on
//! the same lattice point are merged, unit lattice offsets become edges, and faces are read off
//! the rotation system of the resulting graph (always an oriented closed 2-manifold).
use crate::dcc::mesh::PolyMesh;
use glam::Vec3;
use std::collections::{HashMap, HashSet};

fn compat_o(p: Vec3, q: Vec3, nq: Vec3) -> Vec3 { let c = [q, nq.cross(q), -q, -nq.cross(q)]; *c.iter().max_by(|a, b| a.dot(p).partial_cmp(&b.dot(p)).unwrap()).unwrap() }

fn middle_point(p0: Vec3, n0: Vec3, p1: Vec3, n1: Vec3) -> Vec3 {
    let (n0p0, n0p1, n1p0, n1p1, n0n1) = (n0.dot(p0), n0.dot(p1), n1.dot(p0), n1.dot(p1), n0.dot(n1));
    let denom = 1.0 / (1.0 - n0n1 * n0n1 + 1e-4);
    let l0 = 2.0 * (n0p1 - n0p0 - n0n1 * (n1p0 - n1p1)) * denom; let l1 = 2.0 * (n1p0 - n1p1 - n0n1 * (n0p1 - n0p0)) * denom;
    0.5 * (p0 + p1) - 0.25 * (n0 * l0 + n1 * l1)
}
fn floor_lattice(o: Vec3, q: Vec3, n: Vec3, p: Vec3, s: f32) -> Vec3 { let t = n.cross(q); let d = p - o; o + q * (q.dot(d) / s).floor() * s + t * (t.dot(d) / s).floor() * s }
fn round_lattice(o: Vec3, q: Vec3, n: Vec3, p: Vec3, s: f32) -> Vec3 { let t = n.cross(q); let d = p - o; o + q * (q.dot(d) / s).round() * s + t * (t.dot(d) / s).round() * s }

#[allow(clippy::too_many_arguments)]
fn compat_pos(p0: Vec3, n0: Vec3, q0: Vec3, o0: Vec3, p1: Vec3, n1: Vec3, q1: Vec3, o1: Vec3, s: f32) -> (Vec3, Vec3) {
    let (t0, t1) = (n0.cross(q0), n1.cross(q1)); let mid = middle_point(p0, n0, p1, n1);
    let (b0, b1) = (floor_lattice(o0, q0, n0, mid, s), floor_lattice(o1, q1, n1, mid, s));
    let mut best = (f32::INFINITY, b0, b1);
    for i in 0..4 { let a = b0 + (q0 * (i & 1) as f32 + t0 * ((i >> 1) & 1) as f32) * s;
        for j in 0..4 { let b = b1 + (q1 * (j & 1) as f32 + t1 * ((j >> 1) & 1) as f32) * s; let d = a.distance_squared(b); if d < best.0 { best = (d, a, b); } } }
    (best.1, best.2)
}

pub struct Extracted { pub mesh: PolyMesh, pub quads: usize, pub faces: usize }

/// `m`: dense closed triangle mesh, `o`: its 4-RoSy orientation field, `scale(p)`: lattice spacing.
pub fn extract(m: &PolyMesh, o: &[Vec3], scale: &dyn Fn(Vec3) -> f32, iters: usize) -> Result<Extracted, String> {
    let nv = m.pos.len(); let n = m.vertex_normals(); let nb: Vec<Vec<u32>> = (0..nv as u32).map(|v| m.one_ring(v)).collect();
    let sc: Vec<f32> = m.pos.iter().map(|&p| scale(p)).collect();
    let mut q: Vec<Vec3> = o.to_vec();
    // align neighbouring orientation representatives once, so lattice axes are consistent per edge
    let mut lat: Vec<Vec3> = m.pos.clone();
    for it in 0..iters { let order: Vec<usize> = if it % 2 == 0 { (0..nv).collect() } else { (0..nv).rev().collect() };
        for &i in &order { let (pi, ni, qi) = (m.pos[i], n[i], q[i]); let mut sum = lat[i]; let mut w = 0.0f32;
            for &j in &nb[i] { let j = j as usize; let qj = compat_o(qi, q[j], n[j]); let s = 0.5 * (sc[i] + sc[j]);
                let (a, b) = compat_pos(pi, ni, qi, sum, m.pos[j], n[j], qj, lat[j], s);
                sum = a * w + b; w += 1.0; sum /= w; sum -= ni * ni.dot(sum - pi); }
            lat[i] = round_lattice(sum, qi, ni, pi, sc[i]); }
        let _ = &mut q; }
    // ---- graph extraction ----
    let mut parent: Vec<usize> = (0..nv).collect();
    fn find(p: &mut Vec<usize>, x: usize) -> usize { let mut r = x; while p[r] != r { p[r] = p[p[r]]; r = p[r]; } r }
    if std::env::var("SAILOR_RETOPO_DEBUG").is_ok() { let mut h = [0usize; 12]; for i in 0..nv { for &j in &nb[i] { let d = lat[i].distance(lat[j as usize]) / sc[i]; h[((d * 4.0) as usize).min(11)] += 1; } } eprintln!("lattice dist hist (0.25 bins) {h:?}");
        let off: f32 = (0..nv).map(|i| lat[i].distance(m.pos[i]) / sc[i]).sum::<f32>() / nv as f32; eprintln!("mean |lat-p|/s {off}"); }
    { let h = sc.iter().cloned().fold(f32::MAX, f32::min).max(1e-6) * 0.15; let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
      for i in 0..nv { let c = (lat[i] / h).floor(); grid.entry((c.x as i32, c.y as i32, c.z as i32)).or_default().push(i); }
      for i in 0..nv { let c = (lat[i] / h).floor(); let c = (c.x as i32, c.y as i32, c.z as i32);
          for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 { if let Some(l) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) { for &j in l { if j <= i { continue; }
              if lat[j].distance(lat[i]) < 0.12 * sc[i].min(sc[j]) && n[i].dot(n[j]) > 0.5 { let (a, b) = (find(&mut parent, i), find(&mut parent, j)); if a != b { parent[a] = b; } } } } } } } } }
    // cluster ids, then absorb tiny noise clusters into their closest mesh-adjacent cluster
    let mut cid: Vec<u32>; let mut cpos: Vec<Vec3>; let mut cn: Vec<Vec3>;
    let expect = { let es = m.edges(); let el = es.iter().map(|&(a, b)| m.pos[a as usize].distance(m.pos[b as usize])).sum::<f32>() / es.len().max(1) as f32; let r = sc.iter().sum::<f32>() / nv as f32 / el.max(1e-9); (r * r * 0.1).max(1.0) as usize };
    loop {
        let mut map: HashMap<usize, u32> = HashMap::new(); cid = vec![0; nv]; cpos = vec![]; cn = vec![]; let mut cnt: Vec<usize> = vec![];
        for i in 0..nv { let r = find(&mut parent, i); let id = *map.entry(r).or_insert_with(|| { cpos.push(Vec3::ZERO); cn.push(Vec3::ZERO); cnt.push(0); (cpos.len() - 1) as u32 }); cid[i] = id; cpos[id as usize] += lat[i]; cn[id as usize] += n[i]; cnt[id as usize] += 1; }
        for k in 0..cpos.len() { cpos[k] /= cnt[k] as f32; cn[k] = cn[k].normalize_or(Vec3::Y); }
        let mut merged = false;
        for i in 0..nv { let a = cid[i] as usize; if cnt[a] >= expect { continue; }
            let mut best: Option<(f32, usize)> = None;
            for &j in &nb[i] { let b = cid[j as usize] as usize; if b == a { continue; } let d = cpos[b].distance(cpos[a]); if best.map_or(true, |x| d < x.0) { best = Some((d, j as usize)); } }
            if let Some((_, j)) = best { let (ra, rb) = (find(&mut parent, i), find(&mut parent, j)); if ra != rb { parent[ra] = rb; merged = true; } } }
        if !merged { break; }
    }
    let mut adj: Vec<HashSet<u32>> = vec![HashSet::new(); cpos.len()];
    for i in 0..nv { for &j in &nb[i] { let (a, b) = (cid[i], cid[j as usize]); if a == b { continue; } let s = 0.5 * (sc[i] + sc[j as usize]); let d = lat[i].distance(lat[j as usize]) / s;
        if d > 0.6 && d < 1.25 { adj[a as usize].insert(b); adj[b as usize].insert(a); } } }
{ if std::env::var("SAILOR_RETOPO_DEBUG").is_ok() { let mut dh = std::collections::BTreeMap::new(); for a in &adj { *dh.entry(a.len()).or_insert(0) += 1; } eprintln!("pre-prune degrees {dh:?}"); } }
    // prune quad diagonals: an edge whose endpoints share two or more neighbours, longest first
    { let mut es: Vec<(f32, u32, u32)> = vec![];
      for a in 0..adj.len() as u32 { for &b in &adj[a as usize] { if b > a { es.push((cpos[a as usize].distance(cpos[b as usize]), a, b)); } } }
      es.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap());
      for (_, a, b) in es { let common = adj[a as usize].iter().filter(|c| adj[b as usize].contains(c)).count(); if common >= 2 { adj[a as usize].remove(&b); adj[b as usize].remove(&a); } } }
{ if std::env::var("SAILOR_RETOPO_DEBUG").is_ok() { let mut dh = std::collections::BTreeMap::new(); for a in &adj { *dh.entry(a.len()).or_insert(0) += 1; } eprintln!("post-prune degrees {dh:?}"); } }
    // cleanup: drop dangling vertices, dissolve degree-2 vertices
    loop { let mut changed = false;
        for v in 0..adj.len() { let d = adj[v].len();
            if d == 1 || d == 2 { let ns: Vec<u32> = adj[v].iter().copied().collect(); for &u in &ns { adj[u as usize].remove(&(v as u32)); } adj[v].clear();
                if d == 2 && !adj[ns[0] as usize].contains(&ns[1]) { adj[ns[0] as usize].insert(ns[1]); adj[ns[1] as usize].insert(ns[0]); } changed = true; } }
        if !changed { break; } }
    // rotation system: neighbours ordered counter-clockwise about the cluster normal
    let rot: Vec<Vec<u32>> = (0..adj.len()).map(|v| { let nn = cn[v]; let u = nn.any_orthonormal_vector(); let w = nn.cross(u);
        let mut l: Vec<u32> = adj[v].iter().copied().collect(); l.sort_by(|&a, &b| { let da = cpos[a as usize] - cpos[v]; let db = cpos[b as usize] - cpos[v];
            da.dot(w).atan2(da.dot(u)).partial_cmp(&db.dot(w).atan2(db.dot(u))).unwrap() }); l }).collect();
    let mut used: HashSet<(u32, u32)> = HashSet::new(); let mut faces: Vec<Vec<u32>> = vec![];
    for a in 0..rot.len() as u32 { for &b in &rot[a as usize] { if used.contains(&(a, b)) { continue; }
        let mut f = vec![]; let (mut u, mut v) = (a, b);
        loop { if !used.insert((u, v)) { break; } f.push(u); let r = &rot[v as usize]; let k = r.iter().position(|&x| x == u).unwrap(); let w = r[(k + r.len() - 1) % r.len()]; u = v; v = w; if u == a && v == b { break; } if f.len() > 64 { break; } }
        faces.push(f); } }
    // the traversal leaves faces on the left of each directed edge; make them face outward
    let flip = { let mut s = 0.0; for f in &faces { if f.len() < 3 { continue; } let c = f.iter().map(|&v| cpos[v as usize]).sum::<Vec3>() / f.len() as f32; let mut a = Vec3::ZERO;
        for k in 0..f.len() { a += (cpos[f[k] as usize] - c).cross(cpos[f[(k + 1) % f.len()] as usize] - c); } s += a.dot(cn[f[0] as usize]); } s < 0.0 };
    if flip { for f in faces.iter_mut() { f.reverse(); } }
    if std::env::var("SAILOR_RETOPO_DEBUG").is_ok() { let mut h = std::collections::BTreeMap::new(); for f in &faces { let rep = f.iter().collect::<HashSet<_>>().len() != f.len(); *h.entry((f.len().min(20), rep)).or_insert(0) += 1; }
        let deg: Vec<usize> = adj.iter().map(|a| a.len()).collect(); let mut dh = std::collections::BTreeMap::new(); for d in deg { *dh.entry(d).or_insert(0) += 1; } eprintln!("im faces {h:?} degrees {dh:?}"); }
    if faces.iter().any(|f| f.len() < 3 || f.len() > 12 || f.iter().collect::<HashSet<_>>().len() != f.len()) { return Err("lattice extraction produced a degenerate face".into()); }
    let mut pm = PolyMesh::new(cpos, faces).map_err(|e| format!("extraction not manifold: {e:?}"))?; pm.compact(); pm.rebuild().map_err(|e| format!("{e:?}"))?;
    let quads = pm.faces.iter().filter(|f| f.len() == 4).count(); let nf = pm.faces.len();
    Ok(Extracted { mesh: pm, quads, faces: nf })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sphere_extracts_mostly_quads() {
        let s = PolyMesh::uv_sphere(96, 48, 1.0); let tris = s.triangulate(); let src = crate::retopo::index::SurfaceIndex::new(s.pos.clone(), tris.clone(), vec![0; tris.len()]);
        let m = crate::retopo::remesh::adaptive_remesh(&src, crate::retopo::remesh::TriMesh { pos: s.pos.clone(), tris }, &|_| 0.025, 5);
        let pm = PolyMesh::new(m.pos, m.tris.iter().map(|t| t.to_vec()).collect()).unwrap();
        let o = crate::retopo::remesh::guided_field(&pm, None, 60);
        let x = extract(&pm, &o, &|_| 0.1, 300).unwrap();
        assert!(x.mesh.is_closed()); assert_eq!(x.mesh.euler_characteristic(), 2); assert!(x.quads as f32 / x.faces as f32 > 0.9, "{}/{}", x.quads, x.faces);
    }
}
