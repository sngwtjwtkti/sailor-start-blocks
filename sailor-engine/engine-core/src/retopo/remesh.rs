//! Field-aligned remesher. Stage 1: adaptive isotropic triangle remesh driven by the flow plan's
//! size field (split / collapse with link condition / valence flips / tangential relaxation, every
//! vertex re-projected onto the dense source). Stage 2: a 4-RoSy cross field smoothed from principal
//! curvature and anchored to the semantic guides. Stage 3: field-aligned triangle pairing and one
//! Catmull–Clark step give an all-quad cage, which is re-projected and relaxed on the source.
use super::edge_flow::FlowPlan;
use super::index::{vertex_normals, SurfaceIndex};
use crate::dcc::mesh::PolyMesh;
use crate::dcc::multires::catmull_clark;
use crate::dcc::remesh::{pair_to_quads, principal_directions};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

pub struct TriMesh { pub pos: Vec<Vec3>, pub tris: Vec<[u32; 3]> }

fn key(a: u32, b: u32) -> (u32, u32) { (a.min(b), a.max(b)) }

fn neighbours(n: usize, tris: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let mut nb: Vec<Vec<u32>> = vec![vec![]; n];
    for t in tris { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); if !nb[a as usize].contains(&b) { nb[a as usize].push(b); } if !nb[b as usize].contains(&a) { nb[b as usize].push(a); } } }
    nb
}

fn split_pass(m: &mut TriMesh, size: &dyn Fn(Vec3) -> f32) -> usize {
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    for t in &m.tris { for k in 0..3 { let (a, b) = key(t[k], t[(k + 1) % 3]); if mid.contains_key(&(a, b)) { continue; }
        let (pa, pb) = (m.pos[a as usize], m.pos[b as usize]); if pa.distance(pb) > size((pa + pb) * 0.5) * 4.0 / 3.0 { m.pos.push((pa + pb) * 0.5); mid.insert((a, b), m.pos.len() as u32 - 1); } } }
    let g = |a: u32, b: u32| mid.get(&key(a, b)).copied(); let mut out = Vec::with_capacity(m.tris.len() * 2);
    for &[a, b, c] in &m.tris {
        match (g(a, b), g(b, c), g(c, a)) {
            (None, None, None) => out.push([a, b, c]),
            (Some(x), Some(y), Some(z)) => out.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]]),
            (Some(x), None, None) => out.extend([[a, x, c], [x, b, c]]),
            (None, Some(y), None) => out.extend([[b, y, a], [y, c, a]]),
            (None, None, Some(z)) => out.extend([[c, z, b], [z, a, b]]),
            (Some(x), Some(y), None) => out.extend([[x, b, y], [a, x, y], [a, y, c]]),
            (None, Some(y), Some(z)) => out.extend([[y, c, z], [b, y, z], [b, z, a]]),
            (Some(x), None, Some(z)) => out.extend([[z, a, x], [c, z, x], [c, x, b]]),
        }
    }
    m.tris = out; mid.len()
}

fn tri_normal(p: &[Vec3], t: [u32; 3]) -> Vec3 { (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]) }

fn collapse_pass(m: &mut TriMesh, size: &dyn Fn(Vec3) -> f32) -> usize {
    let n = m.pos.len(); let nb = neighbours(n, &m.tris);
    let mut vf: Vec<Vec<usize>> = vec![vec![]; n]; for (i, t) in m.tris.iter().enumerate() { for &v in t { vf[v as usize].push(i); } }
    let mut cand = vec![]; let mut seen = HashSet::new();
    for t in &m.tris { for k in 0..3 { let e = key(t[k], t[(k + 1) % 3]); if !seen.insert(e) { continue; }
        let (pa, pb) = (m.pos[e.0 as usize], m.pos[e.1 as usize]); let l = pa.distance(pb); if l < size((pa + pb) * 0.5) * 0.8 { cand.push((l, e)); } } }
    cand.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
    let mut locked = vec![false; n]; let mut dead = vec![false; m.tris.len()]; let mut done = 0;
    for (_, (a, b)) in cand {
        if locked[a as usize] || locked[b as usize] { continue; }
        let common = nb[a as usize].iter().filter(|v| nb[b as usize].contains(v)).count();
        if common != 2 || nb[a as usize].len() <= 3 || nb[b as usize].len() <= 3 || nb[a as usize].len() + nb[b as usize].len() > 16 { continue; }
        let mp = (m.pos[a as usize] + m.pos[b as usize]) * 0.5; let hi = size(mp) * 4.0 / 3.0;
        let mut ok = true;
        for &fi in vf[a as usize].iter().chain(vf[b as usize].iter()) { let t = m.tris[fi]; if t.contains(&a) && t.contains(&b) { continue; }
            let old = tri_normal(&m.pos, t); let g = |v: u32| if v == a || v == b { mp } else { m.pos[v as usize] }; let nw = (g(t[1]) - g(t[0])).cross(g(t[2]) - g(t[0]));
            if nw.dot(old) <= 0.2 * old.length() * nw.length() || nw.length() < 1e-12 { ok = false; break; }
            if t.iter().any(|&v| v != a && v != b && m.pos[v as usize].distance(mp) > hi) { ok = false; break; } }
        if !ok { continue; }
        m.pos[a as usize] = mp;
        for &fi in vf[b as usize].clone().iter() { let t = &mut m.tris[fi]; if t.contains(&a) { dead[fi] = true; } else { for v in t.iter_mut() { if *v == b { *v = a; } } } }
        for &v in nb[a as usize].iter().chain(nb[b as usize].iter()) { locked[v as usize] = true; } locked[a as usize] = true; locked[b as usize] = true; done += 1;
    }
    let mut i = 0; m.tris.retain(|_| { i += 1; !dead[i - 1] }); done
}

fn flip_pass(m: &mut TriMesh) -> usize {
    let n = m.pos.len(); let nb = neighbours(n, &m.tris); let val: Vec<i32> = nb.iter().map(|v| v.len() as i32).collect();
    let mut dir: HashMap<(u32, u32), usize> = HashMap::new(); for (i, t) in m.tris.iter().enumerate() { for k in 0..3 { dir.insert((t[k], t[(k + 1) % 3]), i); } }
    let mut locked = vec![false; n]; let mut done = 0; let mut val = val;
    let edges: Vec<(u32, u32)> = dir.keys().filter(|(a, b)| a < b).copied().collect();
    for (a, b) in edges {
        let (Some(&f1), Some(&f2)) = (dir.get(&(a, b)), dir.get(&(b, a))) else { continue };
        let opp = |t: [u32; 3]| *t.iter().find(|&&v| v != a && v != b).unwrap();
        let (c, d) = (opp(m.tris[f1]), opp(m.tris[f2]));
        if [a, b, c, d].iter().any(|&v| locked[v as usize]) || c == d || nb[c as usize].contains(&d) { continue; }
        let dev = |x: i32, y: i32, z: i32, w: i32| (x - 6).abs() + (y - 6).abs() + (z - 6).abs() + (w - 6).abs();
        let (va, vb, vc, vd) = (val[a as usize], val[b as usize], val[c as usize], val[d as usize]);
        if va <= 3 || vb <= 3 || dev(va - 1, vb - 1, vc + 1, vd + 1) >= dev(va, vb, vc, vd) { continue; }
        let (n1, n2) = (tri_normal(&m.pos, [a, d, c]), tri_normal(&m.pos, [d, b, c])); let old = tri_normal(&m.pos, m.tris[f1]) + tri_normal(&m.pos, m.tris[f2]);
        if n1.dot(old) <= 0.0 || n2.dot(old) <= 0.0 || n1.normalize_or_zero().dot(n2.normalize_or_zero()) < 0.5 { continue; }
        m.tris[f1] = [a, d, c]; m.tris[f2] = [d, b, c];
        val[a as usize] -= 1; val[b as usize] -= 1; val[c as usize] += 1; val[d as usize] += 1;
        for v in [a, b, c, d] { locked[v as usize] = true; } done += 1;
    }
    done
}

fn relax(pos: &mut [Vec3], faces: &[Vec<u32>], src: &SurfaceIndex, iters: usize, lambda: f32, only: Option<&[bool]>) {
    let mut nb: Vec<Vec<u32>> = vec![vec![]; pos.len()];
    for f in faces { for k in 0..f.len() { let (a, b) = (f[k], f[(k + 1) % f.len()]); if !nb[a as usize].contains(&b) { nb[a as usize].push(b); } if !nb[b as usize].contains(&a) { nb[b as usize].push(a); } } }
    for _ in 0..iters {
        let old = pos.to_vec();
        for v in 0..pos.len() { if nb[v].is_empty() || only.map_or(false, |o| !o[v]) { continue; }
            let c = nb[v].iter().map(|&u| old[u as usize]).sum::<Vec3>() / nb[v].len() as f32; let h = src.closest(old[v]); let n = h.n;
            let d = c - old[v]; pos[v] = src.closest(old[v] + (d - n * d.dot(n)) * lambda).p; }
    }
}

/// Adaptive isotropic remesh onto `src`, starting from `start` (any closed triangle mesh near it).
pub fn adaptive_remesh(src: &SurfaceIndex, start: TriMesh, size: &dyn Fn(Vec3) -> f32, iters: usize) -> TriMesh {
    let mut m = start;
    for _ in 0..iters {
        for _ in 0..3 { if split_pass(&mut m, size) == 0 { break; } }
        for _ in 0..3 { if collapse_pass(&mut m, size) == 0 { break; } }
        compact(&mut m);
        for _ in 0..2 { flip_pass(&mut m); }
        let faces: Vec<Vec<u32>> = m.tris.iter().map(|t| t.to_vec()).collect(); relax(&mut m.pos, &faces, src, 1, 0.6, None);
    }
    for _ in 0..2 { flip_pass(&mut m); }
    m
}

pub fn compact(m: &mut TriMesh) {
    let mut map = vec![u32::MAX; m.pos.len()]; let mut np = vec![];
    for t in m.tris.iter_mut() { for v in t.iter_mut() { if map[*v as usize] == u32::MAX { map[*v as usize] = np.len() as u32; np.push(m.pos[*v as usize]); } *v = map[*v as usize]; } }
    m.pos = np;
}

fn compat(p: Vec3, q: Vec3, nq: Vec3) -> Vec3 { let c = [q, nq.cross(q), -q, -nq.cross(q)]; *c.iter().max_by(|a, b| a.dot(p).partial_cmp(&b.dot(p)).unwrap()).unwrap() }

/// 4-RoSy field: curvature-initialised, smoothed, softly anchored to the flow plan.
pub fn guided_field(m: &PolyMesh, flow: Option<&FlowPlan>, iters: usize) -> Vec<Vec3> {
    let n = m.vertex_normals(); let nb: Vec<Vec<u32>> = (0..m.pos.len() as u32).map(|v| m.one_ring(v)).collect();
    let anchors: Vec<Option<(Vec3, f32)>> = (0..m.pos.len()).map(|v| flow.and_then(|f| f.anchor(m.pos[v], n[v]))).collect();
    let pd = principal_directions(m);
    let mut o: Vec<Vec3> = (0..m.pos.len()).map(|v| anchors[v].map(|a| a.0).unwrap_or_else(|| { let d = pd[v] - n[v] * pd[v].dot(n[v]); if d.length_squared() > 1e-10 { d.normalize() } else { n[v].any_orthonormal_vector() } })).collect();
    for it in 0..iters { let order: Box<dyn Iterator<Item = usize>> = if it % 2 == 0 { Box::new(0..m.pos.len()) } else { Box::new((0..m.pos.len()).rev()) };
        for v in order { let mut s = Vec3::ZERO; for &u in &nb[v] { s += compat(o[v], o[u as usize], n[v]); }
            if let Some((a, w)) = anchors[v] { s += compat(o[v], a, n[v]) * w * nb[v].len() as f32 * 0.5; }
            let t = s - n[v] * s.dot(n[v]); if t.length_squared() > 1e-12 { o[v] = t.normalize(); } } }
    o
}

pub struct QuadResult { pub mesh: PolyMesh, pub pre_quads: usize, pub pre_faces: usize, pub tri_mesh_faces: usize, pub rotations: usize, pub collapses: usize }

/// Full Phase 3 remesh: adaptive triangles → guided field → pairing → Catmull–Clark → project/relax.
pub fn field_aligned_quads(src: &SurfaceIndex, start: TriMesh, flow: Option<&FlowPlan>, size: &dyn Fn(Vec3) -> f32, iters: usize) -> Result<QuadResult, String> {
    let pre_size = |p: Vec3| size(p) * 2.0; // one CC step halves edges
    // dense working mesh at the final edge length; the lattice runs at twice that spacing
    let tm = adaptive_remesh(src, start, size, iters);
    let tri_mesh_faces = tm.tris.len();
    let pm = PolyMesh::new(tm.pos, tm.tris.iter().map(|t| t.to_vec()).collect()).map_err(|e| format!("remesh lost manifoldness: {e:?}"))?;
    let euler = pm.euler_characteristic();
    let o = guided_field(&pm, flow, 60);
    let qd = match super::im::extract(&pm, &o, &pre_size, 40) {
        Ok(x) if x.mesh.is_closed() && x.mesh.euler_characteristic() == euler => { if std::env::var("SAILOR_RETOPO_DEBUG").is_ok() { eprintln!("im: {}/{} quads", x.quads, x.faces); } x.mesh }
        r => { if std::env::var("SAILOR_RETOPO_DEBUG").is_ok() { match &r { Ok(x) => eprintln!("im rejected: closed {} euler {} vs {} ({}/{} quads)", x.mesh.is_closed(), x.mesh.euler_characteristic(), euler, x.quads, x.faces), Err(e) => eprintln!("im failed: {e}") } } pair_to_quads(&pm, &o) } };
    let pre_quads = qd.faces.iter().filter(|f| f.len() == 4).count(); let pre_faces = qd.faces.len();
    let (mut q, _) = catmull_clark(&qd, &HashMap::new());
    for p in q.pos.iter_mut() { *p = src.closest(*p).p; }
    let faces = q.faces.clone(); relax(&mut q.pos, &faces, src, 3, 0.5, None);
    q.rebuild().map_err(|e| format!("{e:?}"))?;
    let band = |p: Vec3| flow.map_or(1.0, |f| if f.loops.iter().any(|g| g.contains(p)) { 3.0 } else if f.pole_zones.iter().any(|z| p.distance(Vec3::from(z.center)) < z.radius) { 0.5 } else { 1.0 });
    let (mut q, rotations, collapses) = optimize_quads(&q, src, &band, 30)?;
    let faces = q.faces.clone(); relax(&mut q.pos, &faces, src, 2, 0.5, None); q.rebuild().map_err(|e| format!("{e:?}"))?;
    Ok(QuadResult { mesh: q, pre_quads, pre_faces, tri_mesh_faces, rotations, collapses })
}

pub fn tri_normals(pos: &[Vec3], tris: &[[u32; 3]]) -> Vec<Vec3> { vertex_normals(pos, tris) }

fn quad_area(p: &[Vec3], q: &[u32]) -> Vec3 { let n = q.len(); let mut a = Vec3::ZERO; for k in 0..n { a += p[q[k] as usize].cross(p[q[(k + 1) % n] as usize]); } a * 0.5 }
fn quad_ok(p: &[Vec3], q: &[u32], up: Vec3) -> bool {
    let n = q.len(); if quad_area(p, q).dot(up) <= 0.0 { return false; }
    (0..n).all(|k| { let (a, b, c) = (p[q[(k + n - 1) % n] as usize], p[q[k] as usize], p[q[(k + 1) % n] as usize]); (b - a).cross(c - b).dot(up) > 0.0 })
}

/// Quad-mesh valence optimisation (edge rotations and 3-3 diagonal collapses, after Tarini et al.
/// "Practical quad mesh simplification"). Energy Σ w(v)·|valence − 4|; `weight` makes poles costlier
/// inside deformation bands so they migrate out. Keeps the mesh closed, all-quad and manifold.
pub fn optimize_quads(m: &PolyMesh, src: &SurfaceIndex, weight: &dyn Fn(Vec3) -> f32, passes: usize) -> Result<(PolyMesh, usize, usize), String> {
    let mut pos = m.pos.clone(); let mut faces = m.faces.clone(); let (mut rot, mut col) = (0, 0);
    for _ in 0..passes {
        let mut changed = 0;
        // ---- edge rotations ----
        { let nv = pos.len(); let nb = neighbours_poly(nv, &faces); let mut val: Vec<i32> = nb.iter().map(|v| v.len() as i32).collect();
          let w: Vec<f32> = pos.iter().map(|&p| weight(p)).collect();
          let mut dir: HashMap<(u32, u32), usize> = HashMap::new(); for (i, f) in faces.iter().enumerate() { for k in 0..f.len() { dir.insert((f[k], f[(k + 1) % f.len()]), i); } }
          let mut locked = vec![false; nv]; let mut adj: HashSet<(u32, u32)> = dir.keys().map(|&(a, b)| key(a, b)).collect();
          let edges: Vec<(u32, u32)> = dir.keys().filter(|(a, b)| a < b).copied().collect();
          for (a, b) in edges {
              let (Some(&f1), Some(&f2)) = (dir.get(&(a, b)), dir.get(&(b, a))) else { continue };
              if locked[a as usize] || locked[b as usize] || faces[f1].len() != 4 || faces[f2].len() != 4 || f1 == f2 { continue; }
              let rot_to = |f: &Vec<u32>, s: u32| { let k = f.iter().position(|&v| v == s).unwrap(); [f[k], f[(k + 1) % 4], f[(k + 2) % 4], f[(k + 3) % 4]] };
              let q1 = rot_to(&faces[f1], a); let q2 = rot_to(&faces[f2], b); if q1[1] != b || q2[1] != a { continue; }
              let (c, d, e, f) = (q1[2], q1[3], q2[2], q2[3]);
              let hex = [b, c, d, a, e, f]; { let mut s = hex.to_vec(); s.sort(); s.dedup(); if s.len() != 6 { continue; } }
              if hex.iter().any(|&v| locked[v as usize]) { continue; }
              let up = quad_area(&pos, &q1) + quad_area(&pos, &q2);
              let dv = |v: u32, dlt: i32| w[v as usize] * (((val[v as usize] + dlt) - 4).abs() - (val[v as usize] - 4).abs()) as f32;
              let mut best: Option<(f32, [u32; 4], [u32; 4], u32, u32)> = None;
              for (x, y, n1, n2) in [(c, e, [c, d, a, e], [e, f, b, c]), (d, f, [d, a, e, f], [f, b, c, d])] {
                  if adj.contains(&key(x, y)) || val[a as usize] <= 3 || val[b as usize] <= 3 { continue; }
                  let de = dv(a, -1) + dv(b, -1) + dv(x, 1) + dv(y, 1);
                  if de < -1e-4 && quad_ok(&pos, &n1, up) && quad_ok(&pos, &n2, up) && best.map_or(true, |bb| de < bb.0) { best = Some((de, n1, n2, x, y)); } }
              if let Some((_, n1, n2, x, y)) = best {
                  faces[f1] = n1.to_vec(); faces[f2] = n2.to_vec(); adj.remove(&key(a, b)); adj.insert(key(x, y));
                  val[a as usize] -= 1; val[b as usize] -= 1; val[x as usize] += 1; val[y as usize] += 1;
                  for v in hex { locked[v as usize] = true; } rot += 1; changed += 1; } } }
        // ---- 3-3 diagonal collapses ----
        { let nv = pos.len(); let nb = neighbours_poly(nv, &faces); let val: Vec<i32> = nb.iter().map(|v| v.len() as i32).collect(); let w: Vec<f32> = pos.iter().map(|&p| weight(p)).collect();
          let mut locked = vec![false; nv]; let mut dead = vec![false; faces.len()]; let mut remap: Vec<u32> = (0..nv as u32).collect();
          for fi in 0..faces.len() { if faces[fi].len() != 4 { continue; } let q = faces[fi].clone();
              for s in 0..2 { let (a, b, c, d) = (q[s], q[s + 1], q[(s + 2) % 4], q[(s + 3) % 4]);
                  if [a, b, c, d].iter().any(|&v| locked[v as usize]) || val[b as usize] <= 3 || val[d as usize] <= 3 { continue; }
                  let (va, vc, vb, vd) = (val[a as usize], val[c as usize], val[b as usize], val[d as usize]);
                  if va != 3 && vc != 3 { continue; }
                  let common: Vec<&u32> = nb[a as usize].iter().filter(|v| nb[c as usize].contains(v)).collect(); if common.len() != 2 || nb[a as usize].contains(&c) { continue; }
                  let wac = (w[a as usize] + w[c as usize]) * 0.5;
                  let de = wac * ((va + vc - 2 - 4).abs() as f32) - w[a as usize] * (va - 4).abs() as f32 - w[c as usize] * (vc - 4).abs() as f32
                      + w[b as usize] * ((vb - 5).abs() - (vb - 4).abs()) as f32 + w[d as usize] * ((vd - 5).abs() - (vd - 4).abs()) as f32;
                  if de >= -1e-4 { continue; }
                  let mp = src.closest((pos[a as usize] + pos[c as usize]) * 0.5).p;
                  pos[a as usize] = mp; remap[c as usize] = a; dead[fi] = true;
                  for &v in nb[a as usize].iter().chain(nb[c as usize].iter()) { locked[v as usize] = true; } locked[a as usize] = true; locked[c as usize] = true; col += 1; changed += 1; break; } }
          let mut nf = vec![]; for (i, f) in faces.iter().enumerate() { if !dead[i] { nf.push(f.iter().map(|&v| remap[v as usize]).collect::<Vec<u32>>()); } } faces = nf; }
        let mut pm = PolyMesh { pos: pos.clone(), faces: faces.clone(), ..Default::default() }; pm.compact(); pos = pm.pos; faces = pm.faces;
        relax(&mut pos, &faces, src, 1, 0.5, None);
        if changed == 0 { break; }
    }
    let out = PolyMesh::new(pos, faces).map_err(|e| format!("quad optimisation broke manifoldness: {e:?}"))?;
    Ok((out, rot, col))
}

fn neighbours_poly(n: usize, faces: &[Vec<u32>]) -> Vec<Vec<u32>> {
    let mut nb: Vec<Vec<u32>> = vec![vec![]; n];
    for f in faces { for k in 0..f.len() { let (a, b) = (f[k], f[(k + 1) % f.len()]); if !nb[a as usize].contains(&b) { nb[a as usize].push(b); } if !nb[b as usize].contains(&a) { nb[b as usize].push(a); } } }
    nb
}
