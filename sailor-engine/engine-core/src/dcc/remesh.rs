//! Retopology: isotropic remeshing (Botsch–Kobbelt split/collapse/flip/relax with projection back to the
//! source), principal-curvature estimation, a smoothed 4-RoSy cross field (Instant Meshes orientation
//! optimisation), field-aligned triangle pairing into quads and one Catmull–Clark step for an all-quad cage.
use super::{mesh::PolyMesh, multires::catmull_clark, sculpt::{dyntopo, triangulated}};
use glam::Vec3;
use std::collections::HashMap;

fn closest_on_tri(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let n = (b - a).cross(c - a).normalize_or_zero(); let q = p - n * (p - a).dot(n);
    let inside = |x: Vec3, y: Vec3| (y - x).cross(q - x).dot(n) >= 0.0;
    if inside(a, b) && inside(b, c) && inside(c, a) { return q; }
    let seg = |x: Vec3, y: Vec3| { let t = ((p - x).dot(y - x) / (y - x).length_squared().max(1e-12)).clamp(0.0, 1.0); x + (y - x) * t };
    [seg(a, b), seg(b, c), seg(c, a)].into_iter().min_by(|u, v| u.distance(p).partial_cmp(&v.distance(p)).unwrap()).unwrap()
}
pub fn project(src: &PolyMesh, tris: &[[u32; 3]], p: Vec3) -> Vec3 {
    tris.iter().map(|t| closest_on_tri(p, src.pos[t[0] as usize], src.pos[t[1] as usize], src.pos[t[2] as usize])).min_by(|u, v| u.distance(p).partial_cmp(&v.distance(p)).unwrap()).unwrap_or(p)
}

/// Isotropic remesh to target edge length `l`, keeping the surface on `src`.
pub fn isotropic(src: &PolyMesh, l: f32, iters: usize) -> PolyMesh {
    let tris = src.triangulate(); let mut m = triangulated(src);
    let (lo, hi) = (src.pos.iter().fold(Vec3::MAX, |a, &b| a.min(b)), src.pos.iter().fold(Vec3::MIN, |a, &b| a.max(b))); let r = (hi - lo).length() * 2.0;
    for _ in 0..iters {
        dyntopo(&mut m, (lo + hi) * 0.5, r, l * 4.0 / 3.0);
        let nb: Vec<Vec<u32>> = (0..m.pos.len() as u32).map(|v| m.one_ring(v)).collect(); let n = m.vertex_normals(); let old = m.pos.clone();
        for v in 0..m.pos.len() { if nb[v].is_empty() { continue; } let c = nb[v].iter().map(|&u| old[u as usize]).sum::<Vec3>() / nb[v].len() as f32;
            let d = c - old[v]; m.pos[v] = project(src, &tris, old[v] + (d - n[v] * d.dot(n[v])) * 0.5); }
    }
    m
}

/// Per-vertex principal (max-curvature) tangent direction, estimated from the normal variation along 1-ring edges.
pub fn principal_directions(m: &PolyMesh) -> Vec<Vec3> {
    let n = m.vertex_normals();
    (0..m.pos.len()).map(|v| { let mut best = (0.0f32, Vec3::ZERO); let mut tensor = [[0.0f32; 2]; 2];
        let t0 = m.one_ring(v as u32).first().map_or(Vec3::X, |&u| m.pos[u as usize] - m.pos[v]); let t = (t0 - n[v] * t0.dot(n[v])).normalize_or_zero(); let b = n[v].cross(t);
        for u in m.one_ring(v as u32) { let e = m.pos[u as usize] - m.pos[v]; let k = (n[u as usize] - n[v]).dot(e) / e.length_squared().max(1e-12);
            let (x, y) = (e.dot(t), e.dot(b)); let l = (x * x + y * y).sqrt().max(1e-9); let (x, y) = (x / l, y / l);
            tensor[0][0] += k * x * x; tensor[0][1] += k * x * y; tensor[1][1] += k * y * y; if k.abs() > best.0 { best = (k.abs(), e); } }
        let ang = 0.5 * (2.0 * tensor[0][1]).atan2(tensor[0][0] - tensor[1][1]); let d = t * ang.cos() + b * ang.sin();
        if d.length_squared() > 0.0 { d } else { best.1.normalize_or_zero() } }).collect()
}

/// Rotate `q` (tangent at normal `nq`) by multiples of 90° about `nq` to best match `p`.
fn compat(p: Vec3, np: Vec3, q: Vec3, nq: Vec3) -> Vec3 {
    let _ = np; let cands = [q, nq.cross(q), -q, -nq.cross(q)]; *cands.iter().max_by(|a, b| a.dot(p).partial_cmp(&b.dot(p)).unwrap()).unwrap()
}
/// Smooth 4-RoSy cross field anchored to curvature directions where curvature is strong.
pub fn cross_field(m: &PolyMesh, iters: usize) -> Vec<Vec3> {
    let n = m.vertex_normals(); let pd = principal_directions(m); let nb: Vec<Vec<u32>> = (0..m.pos.len() as u32).map(|v| m.one_ring(v)).collect();
    let mut o: Vec<Vec3> = pd.clone();
    for (v, d) in o.iter_mut().enumerate() { if d.length_squared() < 1e-12 { *d = n[v].any_orthonormal_vector(); } }
    for _ in 0..iters { for v in 0..m.pos.len() { let mut s = o[v] * 0.5; // light anchor to the curvature direction
            for &u in &nb[v] { s += compat(o[v], n[v], o[u as usize], n[u as usize]); }
            let t = s - n[v] * s.dot(n[v]); if t.length_squared() > 1e-12 { o[v] = t.normalize(); } } }
    o
}
/// Average field misalignment of edges, 0 = every edge on a field axis, 1 = all at 45°.
pub fn field_misalignment(m: &PolyMesh, o: &[Vec3]) -> f32 {
    let n = m.vertex_normals(); let es = m.edges(); es.iter().map(|&(a, b)| { let e = (m.pos[b as usize] - m.pos[a as usize]).normalize_or_zero(); let d = o[a as usize]; let d2 = n[a as usize].cross(d);
        let c = e.dot(d).abs().max(e.dot(d2).abs()); 1.0 - (c - std::f32::consts::FRAC_1_SQRT_2) / (1.0 - std::f32::consts::FRAC_1_SQRT_2) }).sum::<f32>() / es.len().max(1) as f32
}

/// Pair triangles into field-aligned quads: the shared diagonal should sit at 45° to the cross field.
pub fn pair_to_quads(m: &PolyMesh, o: &[Vec3]) -> PolyMesh {
    let n = m.vertex_normals(); let mut cand = vec![];
    for (i, e) in m.he.iter().enumerate() { let Some(t) = e.twin else { continue }; if t < i as u32 { continue; }
        let (f1, f2) = (e.face as usize, m.he[t as usize].face as usize); let (a, b) = (e.origin, m.dest(i as u32));
        let c = m.he[e.prev as usize].origin; let d = m.he[m.he[t as usize].prev as usize].origin;
        let dir = (m.pos[b as usize] - m.pos[a as usize]).normalize_or_zero(); let f = o[a as usize]; let f2v = n[a as usize].cross(f);
        let diag = dir.dot(f).abs().max(dir.dot(f2v).abs()); // 1 = diagonal on axis (bad), ~0.707 = good
        let quad = [a, d, b, c]; let mut convex = true;
        for k in 0..4 { let p = m.pos[quad[(k + 3) % 4] as usize]; let q = m.pos[quad[k] as usize]; let r = m.pos[quad[(k + 1) % 4] as usize]; if (q - p).cross(r - q).dot(n[quad[k] as usize]) <= 0.0 { convex = false; } }
        if convex { cand.push((diag, f1, f2, quad)); } }
    cand.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap()); let mut used = vec![false; m.faces.len()]; let mut faces = vec![];
    for (_, f1, f2, q) in cand { if used[f1] || used[f2] { continue; } used[f1] = true; used[f2] = true; faces.push(q.to_vec()); }
    for (f, u) in used.iter().enumerate() { if !u { faces.push(m.faces[f].clone()); } }
    PolyMesh::new(m.pos.clone(), faces).expect("pairing keeps manifold")
}

pub struct RemeshReport { pub quads: usize, pub faces: usize, pub misalignment: f32 }
/// Full retopology: isotropic → cross field → quad-dominant → Catmull–Clark (all quads) → reproject.
pub fn quad_remesh(src: &PolyMesh, target_edge: f32) -> (PolyMesh, RemeshReport) {
    let iso = isotropic(src, target_edge * 2.0, 4); let o = cross_field(&iso, 20); let qd = pair_to_quads(&iso, &o);
    let (mut q, _) = catmull_clark(&qd, &HashMap::new()); let tris = src.triangulate(); for p in q.pos.iter_mut() { *p = project(src, &tris, *p); }
    let o2 = cross_field(&triangulated(&q), 10); let mis = field_misalignment(&q, &o2);
    let r = RemeshReport { quads: q.faces.iter().filter(|f| f.len() == 4).count(), faces: q.faces.len(), misalignment: mis }; (q, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dcc::boolean::{boolean, Op, Shape};
    #[test] fn isotropic_evens_edge_lengths() { let src = PolyMesh::uv_sphere(24, 12, 1.0); let m = isotropic(&src, 0.25, 3);
        let ls: Vec<f32> = m.edges().iter().map(|&(a, b)| m.pos[a as usize].distance(m.pos[b as usize])).collect(); let mean = ls.iter().sum::<f32>() / ls.len() as f32;
        let var = ls.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / ls.len() as f32; assert!(m.is_closed()); assert!(var.sqrt() / mean < 0.35, "cv {}", var.sqrt() / mean);
        assert!(m.pos.iter().all(|p| (p.length() - 1.0).abs() < 0.03)); }
    #[test] fn cylinder_field_follows_axis_or_ring() { // capsule: curvature directions are along the axis or around it
        let src = boolean(&Shape::Capsule(Vec3::new(0.0, -0.8, 0.0), Vec3::new(0.0, 0.8, 0.0), 0.5), &Shape::Sphere(Vec3::ZERO, 0.0), Op::Union, (Vec3::new(-0.5, -1.3, -0.5), Vec3::new(0.5, 1.3, 0.5)), 0.08);
        let m = triangulated(&src); let o = cross_field(&m, 30);
        let mid: Vec<f32> = (0..m.pos.len()).filter(|&v| m.pos[v].y.abs() < 0.4).map(|v| { let a = o[v].dot(Vec3::Y).abs(); a.max((1.0 - a * a).sqrt()) }).collect();
        let avg = mid.iter().sum::<f32>() / mid.len() as f32; assert!(avg > 0.9, "field aligned to principal axes: {}", avg); }
    #[test] fn quad_remesh_gives_closed_all_quad_cage() { let src = boolean(&Shape::Box(Vec3::ZERO, Vec3::new(0.8, 0.5, 0.4)), &Shape::Sphere(Vec3::new(0.0, 0.5, 0.0), 0.35), Op::Difference, (Vec3::splat(-0.8), Vec3::splat(0.8)), 0.08);
        let (q, r) = quad_remesh(&src, 0.12); assert!(q.is_closed()); assert_eq!(r.quads, r.faces); assert_eq!(q.euler_characteristic(), src.euler_characteristic());
        let iso = triangulated(&src); let rand_mis = field_misalignment(&iso, &cross_field(&iso, 10)); assert!(r.misalignment < rand_mis, "{} < {}", r.misalignment, rand_mis); }
}
