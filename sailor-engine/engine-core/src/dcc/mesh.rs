//! Polygon mesh with half-edge topology (BMesh-style) and Euler operators.
use glam::Vec3;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HalfEdge { pub origin: u32, pub next: u32, pub prev: u32, pub twin: Option<u32>, pub face: u32 }

/// Editable n-gon mesh. Faces are CCW vertex loops; topology is derived and cached.
#[derive(Clone, Debug, Default)]
pub struct PolyMesh {
    pub pos: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    pub he: Vec<HalfEdge>,
    pub face_he: Vec<u32>,
    pub vert_he: Vec<Option<u32>>,
}

#[derive(Debug, PartialEq)]
pub enum TopoError { NonManifoldEdge(u32, u32), DegenerateFace(usize), BadIndex(usize) }

impl PolyMesh {
    pub fn new(pos: Vec<Vec3>, faces: Vec<Vec<u32>>) -> Result<Self, TopoError> {
        let mut m = PolyMesh { pos, faces, ..Default::default() };
        m.rebuild()?; Ok(m)
    }
    pub fn rebuild(&mut self) -> Result<(), TopoError> {
        self.he.clear(); self.face_he.clear(); self.vert_he = vec![None; self.pos.len()];
        let mut map: HashMap<(u32, u32), u32> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            if f.len() < 3 { return Err(TopoError::DegenerateFace(fi)); }
            let base = self.he.len() as u32; let n = f.len() as u32;
            for (k, &v) in f.iter().enumerate() {
                if v as usize >= self.pos.len() { return Err(TopoError::BadIndex(fi)); }
                let k = k as u32;
                self.he.push(HalfEdge { origin: v, next: base + (k + 1) % n, prev: base + (k + n - 1) % n, twin: None, face: fi as u32 });
            }
            self.face_he.push(base);
            for k in 0..n { let a = f[k as usize]; let b = f[((k + 1) % n) as usize];
                if a == b { return Err(TopoError::DegenerateFace(fi)); }
                if map.insert((a, b), base + k).is_some() { return Err(TopoError::NonManifoldEdge(a, b)); }
                if self.vert_he[a as usize].is_none() { self.vert_he[a as usize] = Some(base + k); } }
        }
        for (&(a, b), &h) in &map { if let Some(&t) = map.get(&(b, a)) { self.he[h as usize].twin = Some(t); } }
        // prefer boundary outgoing half-edges so one-ring walks start at a border
        for h in 0..self.he.len() as u32 { if self.he[h as usize].twin.is_none() { let o = self.he[h as usize].origin; self.vert_he[o as usize] = Some(h); } }
        Ok(())
    }
    pub fn dest(&self, h: u32) -> u32 { self.he[self.he[h as usize].next as usize].origin }
    pub fn find_he(&self, a: u32, b: u32) -> Option<u32> {
        let start = self.vert_he[a as usize]?; let mut h = start;
        loop { if self.dest(h) == b { return Some(h); }
            let p = self.he[h as usize].prev; let t = self.he[p as usize].twin?; if t == start { break; } h = t; }
        // boundary or unordered walk: fall back to scan
        self.he.iter().position(|e| e.origin == a && self.he[e.next as usize].origin == b).map(|i| i as u32)
    }
    /// Vertices adjacent to `v` (1-ring), in rotational order when interior.
    pub fn one_ring(&self, v: u32) -> Vec<u32> {
        let Some(start) = self.vert_he[v as usize] else { return vec![] };
        let mut out = vec![]; let mut h = start;
        loop { out.push(self.dest(h)); let p = self.he[h as usize].prev;
            match self.he[p as usize].twin { Some(t) if t != start => h = t, Some(_) => return out,
                None => { out.push(self.he[p as usize].origin); return out; } }
            if out.len() > self.he.len() { return out; } }
    }
    pub fn edges(&self) -> Vec<(u32, u32)> {
        self.he.iter().enumerate().filter(|(i, e)| e.twin.map_or(true, |t| t > *i as u32)).map(|(_, e)| (e.origin, self.he[e.next as usize].origin)).collect()
    }
    pub fn boundary_loops(&self) -> Vec<Vec<u32>> {
        let mut seen = vec![false; self.he.len()]; let mut loops = vec![];
        let nxt: HashMap<u32, u32> = self.he.iter().enumerate().filter(|(_, e)| e.twin.is_none()).map(|(i, e)| (self.he[e.next as usize].origin, i as u32)).collect();
        // boundary half-edge h goes a->b along a face; the boundary loop runs the opposite way b->a
        for (i, e) in self.he.iter().enumerate() { if e.twin.is_some() || seen[i] { continue; }
            let mut lp = vec![]; let mut h = i as u32;
            loop { seen[h as usize] = true; lp.push(self.dest(h)); match nxt.get(&self.he[h as usize].origin) { Some(&n) if !seen[n as usize] => h = n, _ => break } }
            loops.push(lp); }
        loops
    }
    pub fn is_closed(&self) -> bool { self.he.iter().all(|e| e.twin.is_some()) }
    pub fn euler_characteristic(&self) -> i64 { self.vert_he.iter().filter(|h| h.is_some()).count() as i64 - self.edges().len() as i64 + self.faces.len() as i64 }
    pub fn face_normal(&self, f: usize) -> Vec3 {
        let l = &self.faces[f]; let mut n = Vec3::ZERO;
        for k in 0..l.len() { let a = self.pos[l[k] as usize]; let b = self.pos[l[(k + 1) % l.len()] as usize]; n += a.cross(b); }
        n.normalize_or_zero()
    }
    pub fn face_center(&self, f: usize) -> Vec3 { self.faces[f].iter().map(|&v| self.pos[v as usize]).sum::<Vec3>() / self.faces[f].len() as f32 }
    pub fn vertex_normals(&self) -> Vec<Vec3> {
        let mut n = vec![Vec3::ZERO; self.pos.len()];
        for f in &self.faces { for k in 0..f.len() { let p = self.pos[f[(k + f.len() - 1) % f.len()] as usize]; let c = self.pos[f[k] as usize]; let q = self.pos[f[(k + 1) % f.len()] as usize];
            n[f[k] as usize] += (q - c).cross(p - c); } }
        n.into_iter().map(|v| v.normalize_or_zero()).collect()
    }
    pub fn triangulate(&self) -> Vec<[u32; 3]> { self.faces.iter().flat_map(|f| (1..f.len() - 1).map(move |k| [f[0], f[k], f[k + 1]])).collect() }
    pub fn signed_volume(&self) -> f32 { self.triangulate().iter().map(|t| self.pos[t[0] as usize].dot(self.pos[t[1] as usize].cross(self.pos[t[2] as usize])) / 6.0).sum() }
    pub fn compact(&mut self) {
        let mut used = vec![u32::MAX; self.pos.len()]; let mut np = vec![];
        for f in &mut self.faces { for v in f.iter_mut() { if used[*v as usize] == u32::MAX { used[*v as usize] = np.len() as u32; np.push(self.pos[*v as usize]); } *v = used[*v as usize]; } }
        self.pos = np;
    }

    // ---------- Euler operators ----------
    /// Insert a vertex at `t` along edge a-b; every face using the edge gains the vertex. Returns new vertex.
    pub fn split_edge(&mut self, a: u32, b: u32, t: f32) -> u32 {
        let nv = self.pos.len() as u32; self.pos.push(self.pos[a as usize].lerp(self.pos[b as usize], t));
        for f in &mut self.faces { let n = f.len(); for k in 0..n { let (x, y) = (f[k], f[(k + 1) % n]);
            if (x == a && y == b) || (x == b && y == a) { f.insert(k + 1, nv); break; } } }
        let _ = self.rebuild(); nv
    }
    /// Split face `f` by a new edge between two of its non-adjacent vertices.
    pub fn split_face(&mut self, f: usize, a: u32, b: u32) -> Option<usize> {
        let l = self.faces[f].clone(); let ia = l.iter().position(|&v| v == a)?; let ib = l.iter().position(|&v| v == b)?;
        let n = l.len(); if (ia + 1) % n == ib || (ib + 1) % n == ia || ia == ib { return None; }
        let walk = |s: usize, e: usize| { let mut o = vec![]; let mut i = s; loop { o.push(l[i]); if i == e { break; } i = (i + 1) % n; } o };
        self.faces[f] = walk(ia, ib); self.faces.push(walk(ib, ia)); self.rebuild().ok()?; Some(self.faces.len() - 1)
    }
    /// Merge the two faces sharing edge a-b (kill-edge-make-face).
    pub fn join_faces(&mut self, a: u32, b: u32) -> bool {
        let Some(h) = self.find_he(a, b) else { return false }; let Some(t) = self.he[h as usize].twin else { return false };
        let (f1, f2) = (self.he[h as usize].face as usize, self.he[t as usize].face as usize); if f1 == f2 { return false; }
        let l1 = &self.faces[f1]; let l2 = &self.faces[f2];
        let i = l1.iter().position(|&v| v == b).unwrap(); let j = l2.iter().position(|&v| v == a).unwrap();
        let mut merged = vec![]; for k in 0..l1.len() - 1 { merged.push(l1[(i + k) % l1.len()]); }
        for k in 0..l2.len() - 1 { merged.push(l2[(j + k) % l2.len()]); }
        self.faces[f1] = merged; self.faces.remove(f2); self.rebuild().is_ok()
    }
    /// Triangle-mesh edge flip.
    pub fn flip_edge(&mut self, a: u32, b: u32) -> bool {
        let Some(h) = self.find_he(a, b) else { return false }; let Some(t) = self.he[h as usize].twin else { return false };
        let (f1, f2) = (self.he[h as usize].face as usize, self.he[t as usize].face as usize);
        if self.faces[f1].len() != 3 || self.faces[f2].len() != 3 { return false; }
        let c = self.he[self.he[h as usize].prev as usize].origin; let d = self.he[self.he[t as usize].prev as usize].origin;
        if c == d || self.find_he(c, d).is_some() { return false; }
        let (o1, o2) = (self.faces[f1].clone(), self.faces[f2].clone());
        self.faces[f1] = vec![c, a, d]; self.faces[f2] = vec![d, b, c];
        if self.rebuild().is_err() { self.faces[f1] = o1; self.faces[f2] = o2; let _ = self.rebuild(); return false; } true
    }
    /// Collapse edge a-b into its midpoint (triangle meshes). Checks the link condition; returns false if unsafe.
    pub fn collapse_edge(&mut self, a: u32, b: u32) -> bool {
        let ra = self.one_ring(a); let rb = self.one_ring(b);
        let common = ra.iter().filter(|v| rb.contains(v)).count();
        let opp = self.faces.iter().filter(|f| f.contains(&a) && f.contains(&b)).count();
        if common != opp { return false; }
        let backup = (self.faces.clone(), self.pos[a as usize]);
        self.pos[a as usize] = (self.pos[a as usize] + self.pos[b as usize]) * 0.5;
        for f in &mut self.faces { for v in f.iter_mut() { if *v == b { *v = a; } } f.dedup(); if f.len() > 1 && f[0] == *f.last().unwrap() { f.pop(); } }
        self.faces.retain(|f| f.len() >= 3);
        if self.rebuild().is_err() { self.faces = backup.0; self.pos[a as usize] = backup.1; let _ = self.rebuild(); return false; }
        true
    }

    // ---------- primitives ----------
    pub fn cube(h: f32) -> Self {
        let p = (0..8).map(|i| Vec3::new(if i & 1 == 0 { -h } else { h }, if i & 2 == 0 { -h } else { h }, if i & 4 == 0 { -h } else { h })).collect();
        PolyMesh::new(p, vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]]).unwrap()
    }
    pub fn grid(n: u32, size: f32) -> Self {
        let mut p = vec![]; for j in 0..=n { for i in 0..=n { p.push(Vec3::new((i as f32 / n as f32 - 0.5) * size, 0.0, (j as f32 / n as f32 - 0.5) * size)); } }
        let mut f = vec![]; for j in 0..n { for i in 0..n { let a = j * (n + 1) + i; f.push(vec![a, a + n + 1, a + n + 2, a + 1]); } }
        PolyMesh::new(p, f).unwrap()
    }
    pub fn uv_sphere(seg: u32, rings: u32, r: f32) -> Self {
        let mut p = vec![Vec3::Y * r];
        for j in 1..rings { let th = std::f32::consts::PI * j as f32 / rings as f32; for i in 0..seg { let ph = std::f32::consts::TAU * i as f32 / seg as f32;
            p.push(Vec3::new(th.sin() * ph.cos(), th.cos(), -th.sin() * ph.sin()) * r); } }
        p.push(-Vec3::Y * r); let s = p.len() as u32 - 1; let mut f = vec![];
        for i in 0..seg { f.push(vec![0, 1 + i, 1 + (i + 1) % seg]); }
        for j in 0..rings - 2 { for i in 0..seg { let a = 1 + j * seg + i; let b = 1 + j * seg + (i + 1) % seg; f.push(vec![a, a + seg, b + seg, b]); } }
        let l = 1 + (rings - 2) * seg; for i in 0..seg { f.push(vec![l + i, s, l + (i + 1) % seg]); }
        PolyMesh::new(p, f).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn cube_is_closed_genus0() { let c = PolyMesh::cube(1.0); assert!(c.is_closed()); assert_eq!(c.euler_characteristic(), 2); assert!(c.signed_volume() > 7.9); }
    #[test] fn sphere_outward_and_closed() { let s = PolyMesh::uv_sphere(16, 8, 1.0); assert!(s.is_closed()); assert_eq!(s.euler_characteristic(), 2); assert!(s.signed_volume() > 3.0); }
    #[test] fn nonmanifold_rejected() { let p = vec![Vec3::ZERO, Vec3::X, Vec3::Y]; assert!(PolyMesh::new(p, vec![vec![0, 1, 2], vec![0, 1, 2]]).is_err()); }
    #[test] fn one_ring_interior_valence4() { let g = PolyMesh::grid(2, 1.0); let mut r = g.one_ring(4); r.sort(); assert_eq!(r, vec![1, 3, 5, 7]); }
    #[test] fn grid_has_one_boundary_loop() { let g = PolyMesh::grid(3, 1.0); let b = g.boundary_loops(); assert_eq!(b.len(), 1); assert_eq!(b[0].len(), 12); }
    #[test] fn euler_ops_preserve_euler_characteristic() {
        let mut c = PolyMesh::cube(1.0); let v = c.split_edge(0, 2, 0.5); assert_eq!(c.euler_characteristic(), 2);
        let f = c.he[c.find_he(0, v).unwrap() as usize].face as usize; let iv = c.faces[f].iter().position(|&x| x == v).unwrap(); let opp = c.faces[f][(iv + 2) % c.faces[f].len()]; assert!(c.split_face(f, v, opp).is_some()); assert_eq!(c.euler_characteristic(), 2);
        assert!(c.join_faces(v, opp)); assert_eq!(c.euler_characteristic(), 2); assert!(c.is_closed());
    }
    #[test] fn flip_and_collapse() {
        let mut m = PolyMesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::new(1., 1., 0.), Vec3::Y], vec![vec![0, 1, 2], vec![0, 2, 3]]).unwrap();
        assert!(m.flip_edge(0, 2)); assert!(m.find_he(1, 3).is_some() || m.find_he(3, 1).is_some());
        let mut s = PolyMesh::uv_sphere(12, 6, 1.0); let t = s.triangulate(); s.faces = t.iter().map(|t| t.to_vec()).collect(); s.rebuild().unwrap();
        let (a, b) = s.edges()[20]; assert!(s.collapse_edge(a, b)); assert!(s.is_closed()); assert_eq!(s.euler_characteristic(), 2);
    }
}
