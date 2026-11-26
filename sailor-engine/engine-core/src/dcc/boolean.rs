//! Volumetric CSG (Blender "voxel remesh + boolean" style): meshes and primitives become signed distance
//! fields on a shared grid (sign from generalized winding number, so it tolerates small holes), combine with
//! union/difference/intersection/smooth-union, and re-extract as a closed quad mesh with surface nets.
use super::mesh::PolyMesh;
use glam::Vec3;

#[derive(Clone, Copy, Debug)]
pub enum Op { Union, Difference, Intersection, SmoothUnion(f32) }

pub enum Shape<'a> { Mesh(&'a PolyMesh), Sphere(Vec3, f32), Box(Vec3, Vec3), Capsule(Vec3, Vec3, f32) }

fn tri_dist(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    // Ericson closest-point on triangle
    let ab = b - a; let ac = c - a; let ap = p - a; let d1 = ab.dot(ap); let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 { return ap.length(); }
    let bp = p - b; let d3 = ab.dot(bp); let d4 = ac.dot(bp); if d3 >= 0.0 && d4 <= d3 { return bp.length(); }
    let vc = d1 * d4 - d3 * d2; if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return (p - (a + ab * v)).length(); }
    let cp = p - c; let d5 = ab.dot(cp); let d6 = ac.dot(cp); if d6 >= 0.0 && d5 <= d6 { return cp.length(); }
    let vb = d5 * d2 - d1 * d6; if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return (p - (a + ac * w)).length(); }
    let va = d3 * d6 - d5 * d4; if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return (p - (b + (c - b) * w)).length(); }
    let den = 1.0 / (va + vb + vc); let v = vb * den; let w = vc * den; (p - (a + ab * v + ac * w)).length()
}
fn solid_angle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let (a, b, c) = (a - p, b - p, c - p); let (la, lb, lc) = (a.length(), b.length(), c.length());
    let num = a.dot(b.cross(c)); let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb; 2.0 * num.atan2(den)
}
pub fn sdf(shape: &Shape, p: Vec3) -> f32 {
    match shape {
        Shape::Sphere(c, r) => p.distance(*c) - r,
        Shape::Box(c, h) => { let q = (p - *c).abs() - *h; q.max(Vec3::ZERO).length() + q.max_element().min(0.0) }
        Shape::Capsule(a, b, r) => { let pa = p - *a; let ba = *b - *a; let h = (pa.dot(ba) / ba.length_squared()).clamp(0.0, 1.0); (pa - ba * h).length() - r }
        Shape::Mesh(m) => { let mut d = f32::MAX; let mut w = 0.0;
            for t in m.triangulate() { let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]); d = d.min(tri_dist(p, a, b, c)); w += solid_angle(p, a, b, c); }
            if w / (4.0 * std::f32::consts::PI) > 0.5 { -d } else { d } }
    }
}
pub fn combine(op: Op, a: f32, b: f32) -> f32 {
    match op { Op::Union => a.min(b), Op::Difference => a.max(-b), Op::Intersection => a.max(b),
        Op::SmoothUnion(k) => { let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0); b + (a - b) * h - k * h * (1.0 - h) } }
}

pub struct Grid { pub min: Vec3, pub cell: f32, pub n: [usize; 3], pub d: Vec<f32> }
impl Grid {
    pub fn new(min: Vec3, max: Vec3, cell: f32) -> Self { let s = ((max - min) / cell).ceil(); let n = [s.x as usize + 1, s.y as usize + 1, s.z as usize + 1]; Grid { min, cell, n, d: vec![f32::MAX; n[0] * n[1] * n[2]] } }
    fn idx(&self, i: usize, j: usize, k: usize) -> usize { (k * self.n[1] + j) * self.n[0] + i }
    pub fn p(&self, i: usize, j: usize, k: usize) -> Vec3 { self.min + Vec3::new(i as f32, j as f32, k as f32) * self.cell }
    pub fn fill(&mut self, f: impl Fn(Vec3) -> f32) { for k in 0..self.n[2] { for j in 0..self.n[1] { for i in 0..self.n[0] { let v = f(self.p(i, j, k)); let x = self.idx(i, j, k); self.d[x] = v; } } } }
    pub fn apply(&mut self, op: Op, shape: &Shape) { for k in 0..self.n[2] { for j in 0..self.n[1] { for i in 0..self.n[0] { let x = self.idx(i, j, k); let v = sdf(shape, self.p(i, j, k)); self.d[x] = if self.d[x] == f32::MAX { v } else { combine(op, self.d[x], v) }; } } } }
    /// Surface nets: one vertex per sign-changing cell, one quad per sign-changing grid edge. Closed if the grid border is outside.
    pub fn extract(&self) -> PolyMesh {
        let [nx, ny, nz] = self.n; let mut vid = vec![u32::MAX; nx * ny * nz]; let mut pos = vec![];
        let corners = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0), (0, 0, 1), (1, 0, 1), (0, 1, 1), (1, 1, 1)];
        let edges = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
        for k in 0..nz - 1 { for j in 0..ny - 1 { for i in 0..nx - 1 {
            let v: Vec<f32> = corners.iter().map(|c| self.d[self.idx(i + c.0, j + c.1, k + c.2)]).collect();
            let mut s = Vec3::ZERO; let mut c = 0;
            for &(a, b) in &edges { if (v[a] < 0.0) != (v[b] < 0.0) { let t = v[a] / (v[a] - v[b]); let pa = self.p(i + corners[a].0, j + corners[a].1, k + corners[a].2); let pb = self.p(i + corners[b].0, j + corners[b].1, k + corners[b].2); s += pa.lerp(pb, t); c += 1; } }
            if c > 0 { vid[self.idx(i, j, k)] = pos.len() as u32; pos.push(s / c as f32); } } } }
        let mut faces = vec![];
        let cell = |i: usize, j: usize, k: usize| vid[self.idx(i, j, k)];
        for k in 1..nz - 1 { for j in 1..ny - 1 { for i in 1..nx - 1 { let d0 = self.d[self.idx(i, j, k)] < 0.0;
            if i + 1 < nx { let d1 = self.d[self.idx(i + 1, j, k)] < 0.0; if d0 != d1 { let mut q = vec![cell(i, j - 1, k - 1), cell(i, j, k - 1), cell(i, j, k), cell(i, j - 1, k)]; if !d0 { q.reverse(); } faces.push(q); } }
            if j + 1 < ny { let d1 = self.d[self.idx(i, j + 1, k)] < 0.0; if d0 != d1 { let mut q = vec![cell(i - 1, j, k - 1), cell(i - 1, j, k), cell(i, j, k), cell(i, j, k - 1)]; if !d0 { q.reverse(); } faces.push(q); } }
            if k + 1 < nz { let d1 = self.d[self.idx(i, j, k + 1)] < 0.0; if d0 != d1 { let mut q = vec![cell(i - 1, j - 1, k), cell(i, j - 1, k), cell(i, j, k), cell(i - 1, j, k)]; if !d0 { q.reverse(); } faces.push(q); } }
        } } }
        faces.retain(|f: &Vec<u32>| f.iter().all(|&v| v != u32::MAX));
        let mut m = PolyMesh { pos, faces, ..Default::default() }; m.compact();
        if m.rebuild().is_err() { // pinched non-manifold voxel configurations: fall back to triangles so callers still get geometry
            m.faces = m.faces.iter().flat_map(|f| [vec![f[0], f[1], f[2]], vec![f[0], f[2], f[3]]]).collect(); let _ = m.rebuild(); }
        m
    }
}

/// One-call boolean between two shapes inside `bounds`, at voxel size `cell`.
pub fn boolean(a: &Shape, b: &Shape, op: Op, bounds: (Vec3, Vec3), cell: f32) -> PolyMesh {
    let pad = Vec3::splat(cell * 2.0); let mut g = Grid::new(bounds.0 - pad, bounds.1 + pad, cell);
    g.apply(Op::Union, a); g.apply(op, b); g.extract()
}

#[cfg(test)]
mod tests {
    use super::*;
    const PI: f32 = std::f32::consts::PI;
    #[test] fn mesh_sdf_sign_matches_inside() { let c = PolyMesh::cube(1.0); let s = Shape::Mesh(&c); assert!(sdf(&s, Vec3::ZERO) < -0.99); assert!((sdf(&s, Vec3::new(2.0, 0.0, 0.0)) - 1.0).abs() < 1e-4); }
    #[test] fn sphere_extracts_closed_with_right_volume() { let m = boolean(&Shape::Sphere(Vec3::ZERO, 1.0), &Shape::Sphere(Vec3::ZERO, 0.0), Op::Union, (Vec3::splat(-1.0), Vec3::splat(1.0)), 0.08);
        assert!(m.is_closed()); assert_eq!(m.euler_characteristic(), 2); assert!((m.signed_volume() - 4.0 / 3.0 * PI).abs() < 0.15, "{}", m.signed_volume()); }
    #[test] fn difference_carves_a_socket() { // a box minus a sphere at one face: volume drops by ~a hemisphere
        let m = boolean(&Shape::Box(Vec3::ZERO, Vec3::ONE), &Shape::Sphere(Vec3::new(0.0, 1.0, 0.0), 0.5), Op::Difference, (Vec3::splat(-1.0), Vec3::splat(1.6)), 0.05);
        assert!(m.is_closed()); let expect = 8.0 - 2.0 / 3.0 * PI * 0.125; assert!((m.signed_volume() - expect).abs() < 0.2, "{} vs {}", m.signed_volume(), expect); }
    #[test] fn mesh_cube_minus_capsule_makes_genus_one() { let c = PolyMesh::cube(1.0);
        let m = boolean(&Shape::Mesh(&c), &Shape::Capsule(Vec3::new(0.0, -2.0, 0.0), Vec3::new(0.0, 2.0, 0.0), 0.4), Op::Difference, (Vec3::splat(-1.03), Vec3::splat(1.03)), 0.09);
        assert!(m.is_closed()); assert_eq!(m.euler_characteristic(), 0, "a drilled hole is a torus"); }
}
