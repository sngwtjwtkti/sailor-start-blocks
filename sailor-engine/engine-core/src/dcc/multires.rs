//! Catmull–Clark subdivision with semi-sharp creases (OpenSubdiv rules) and a multiresolution stack:
//! sculpt detail is stored per level as tangent-frame displacements, so it rides along when the
//! low-poly animation cage moves or deforms.
use super::mesh::PolyMesh;
use glam::Vec3;
use std::collections::HashMap;

fn key(a: u32, b: u32) -> (u32, u32) { (a.min(b), a.max(b)) }

/// One Catmull–Clark step. `crease` maps undirected edges to sharpness (0 smooth, >=1 sharp this level; decays by 1 per level).
/// Returns the subdivided mesh and the decayed crease map on the child edges. Boundaries are treated as infinitely sharp.
pub fn catmull_clark(m: &PolyMesh, crease: &HashMap<(u32, u32), f32>) -> (PolyMesh, HashMap<(u32, u32), f32>) {
    let nv = m.pos.len(); let nf = m.faces.len();
    let fp: Vec<Vec3> = (0..nf).map(|f| m.face_center(f)).collect();
    let edges = m.edges(); let mut eidx: HashMap<(u32, u32), usize> = HashMap::new();
    let mut eface: Vec<Vec<usize>> = vec![vec![]; edges.len()];
    for (i, &(a, b)) in edges.iter().enumerate() { eidx.insert(key(a, b), i); }
    for (f, l) in m.faces.iter().enumerate() { for k in 0..l.len() { eface[eidx[&key(l[k], l[(k + 1) % l.len()])]].push(f); } }
    let sharp = |e: usize| -> f32 { if eface[e].len() < 2 { return 10.0; } let (a, b) = edges[e]; *crease.get(&key(a, b)).unwrap_or(&0.0) };
    let ep: Vec<Vec3> = edges.iter().enumerate().map(|(i, &(a, b))| { let mid = (m.pos[a as usize] + m.pos[b as usize]) * 0.5;
        if eface[i].len() < 2 { return mid; } let smooth = (m.pos[a as usize] + m.pos[b as usize] + fp[eface[i][0]] + fp[eface[i][1]]) * 0.25;
        let s = sharp(i).clamp(0.0, 1.0); smooth.lerp(mid, s) }).collect();
    let mut vedges: Vec<Vec<usize>> = vec![vec![]; nv]; let mut vfaces: Vec<Vec<usize>> = vec![vec![]; nv];
    for (i, &(a, b)) in edges.iter().enumerate() { vedges[a as usize].push(i); vedges[b as usize].push(i); }
    for (f, l) in m.faces.iter().enumerate() { for &v in l { vfaces[v as usize].push(f); } }
    let vp: Vec<Vec3> = (0..nv).map(|v| { let p = m.pos[v]; let es = &vedges[v]; if es.is_empty() { return p; }
        let sh: Vec<usize> = es.iter().copied().filter(|&e| sharp(e) > 0.0).collect();
        let other = |e: usize| { let (a, b) = edges[e]; m.pos[if a as usize == v { b } else { a } as usize] };
        let n = es.len() as f32; let q = vfaces[v].iter().map(|&f| fp[f]).sum::<Vec3>() / vfaces[v].len() as f32;
        let r = es.iter().map(|&e| (m.pos[v] + other(e)) * 0.5).sum::<Vec3>() / n;
        let smooth = (q + r * 2.0 + p * (n - 3.0)) / n;
        match sh.len() { 0 | 1 => smooth, 2 => { let crs = (other(sh[0]) + other(sh[1]) + p * 6.0) / 8.0; let s = ((sharp(sh[0]) + sharp(sh[1])) * 0.5).clamp(0.0, 1.0); smooth.lerp(crs, s) }
            _ => { let s = (sh.iter().map(|&e| sharp(e)).sum::<f32>() / sh.len() as f32).clamp(0.0, 1.0); smooth.lerp(p, s) } } }).collect();
    let mut pos = vp; let fbase = pos.len() as u32; pos.extend(fp); let ebase = pos.len() as u32; pos.extend(ep);
    let mut faces = vec![]; let mut nc = HashMap::new();
    for (f, l) in m.faces.iter().enumerate() { let n = l.len(); for k in 0..n {
        let v = l[k]; let e_next = ebase + eidx[&key(v, l[(k + 1) % n])] as u32; let e_prev = ebase + eidx[&key(l[(k + n - 1) % n], v)] as u32;
        faces.push(vec![v, e_next, fbase + f as u32, e_prev]); } }
    for (i, &(a, b)) in edges.iter().enumerate() { let s = *crease.get(&key(a, b)).unwrap_or(&0.0); if s > 0.0 { let e = ebase + i as u32; nc.insert(key(a, e), (s - 1.0).max(0.0)); nc.insert(key(e, b), (s - 1.0).max(0.0)); } }
    (PolyMesh::new(pos, faces).expect("CC output is manifold"), nc)
}

fn frames(m: &PolyMesh) -> Vec<(Vec3, Vec3, Vec3)> {
    let n = m.vertex_normals();
    (0..m.pos.len()).map(|v| { let nb = m.one_ring(v as u32); let t0 = nb.first().map_or(Vec3::X, |&u| m.pos[u as usize] - m.pos[v]);
        let t = (t0 - n[v] * t0.dot(n[v])).normalize_or_zero(); (t, n[v].cross(t), n[v]) }).collect()
}

/// Multiresolution stack over a base cage.
pub struct Multires { pub base: PolyMesh, pub crease: HashMap<(u32, u32), f32>, pub disp: Vec<Vec<Vec3>> }
impl Multires {
    pub fn new(base: PolyMesh, levels: usize) -> Self {
        let mut mr = Multires { base, crease: HashMap::new(), disp: vec![] }; let mut cur = mr.base.clone(); let mut c = mr.crease.clone();
        for _ in 0..levels { let (n, nc) = catmull_clark(&cur, &c); mr.disp.push(vec![Vec3::ZERO; n.pos.len()]); cur = n; c = nc; } mr
    }
    pub fn levels(&self) -> usize { self.disp.len() }
    /// Evaluate up to `level` (0 = base cage), applying stored displacements at each level.
    pub fn evaluate(&self, level: usize) -> PolyMesh {
        let mut cur = self.base.clone(); let mut c = self.crease.clone();
        for l in 0..level.min(self.levels()) { let (mut n, nc) = catmull_clark(&cur, &c); let fr = frames(&n);
            for (i, d) in self.disp[l].iter().enumerate() { let (t, b, nn) = fr[i]; n.pos[i] += t * d.x + b * d.y + nn * d.z; } cur = n; c = nc; }
        cur
    }
    /// Store a sculpted version of level `level` (same vertex count) as tangent-space detail.
    pub fn store_sculpt(&mut self, level: usize, sculpted: &[Vec3]) {
        assert!(level >= 1 && level <= self.levels());
        let parent = self.evaluate(level - 1); let n = catmull_clark(&parent, &self.crease_at(level - 1)).0; let fr = frames(&n);
        for i in 0..n.pos.len() { let d = sculpted[i] - n.pos[i]; let (t, b, nn) = fr[i]; self.disp[level - 1][i] = Vec3::new(d.dot(t), d.dot(b), d.dot(nn)); }
    }
    fn crease_at(&self, level: usize) -> HashMap<(u32, u32), f32> { let mut c = self.crease.clone(); let mut cur = self.base.clone();
        for _ in 0..level { let (a, b) = catmull_clark(&cur, &c); cur = a; c = b; } c }
    /// Bake the finest level's detail into a per-vertex scalar normal displacement relative to the undisplaced limit.
    pub fn bake_displacement(&self) -> Vec<f32> { self.disp.last().map(|d| d.iter().map(|v| v.z).collect()).unwrap_or_default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn cube_converges_toward_sphere_and_stays_quads() { let mut m = PolyMesh::cube(1.0); for _ in 0..3 { m = catmull_clark(&m, &HashMap::new()).0; }
        assert!(m.is_closed()); assert!(m.faces.iter().all(|f| f.len() == 4)); assert_eq!(m.faces.len(), 6 * 64);
        let r: Vec<f32> = m.pos.iter().map(|p| p.length()).collect(); let (lo, hi) = r.iter().fold((9f32, 0f32), |a, &x| (a.0.min(x), a.1.max(x))); assert!(hi / lo < 1.25); }
    #[test] fn sharp_crease_keeps_cube_corner_edges() { let c = PolyMesh::cube(1.0); let mut cr = HashMap::new(); for (a, b) in c.edges() { cr.insert(key(a, b), 10.0); }
        let (m, _) = catmull_clark(&c, &cr); for v in 0..8 { assert!((m.pos[v].abs() - Vec3::ONE).length() < 1e-5, "corners stay put"); } }
    #[test] fn semi_sharp_is_between() { let c = PolyMesh::cube(1.0); let mut half = HashMap::new(); for (a, b) in c.edges() { half.insert(key(a, b), 0.5); }
        let s = catmull_clark(&c, &HashMap::new()).0.pos[0].length(); let h = catmull_clark(&c, &half).0.pos[0].length(); assert!(h > s && h < 3f32.sqrt()); }
    #[test] fn sculpt_detail_follows_base_motion() { let mut mr = Multires::new(PolyMesh::cube(1.0), 2);
        let mut lvl = mr.evaluate(2).pos; let tip = 60; let n = mr.evaluate(2).vertex_normals()[tip]; lvl[tip] += n * 0.3; mr.store_sculpt(2, &lvl);
        let before = mr.evaluate(2); assert!((before.pos[tip] - lvl[tip]).length() < 1e-4);
        for p in &mut mr.base.pos { *p += Vec3::new(5.0, 0.0, 0.0); } let after = mr.evaluate(2); assert!((after.pos[tip] - before.pos[tip] - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-4);
        assert!(mr.bake_displacement()[tip] > 0.29); }
}
