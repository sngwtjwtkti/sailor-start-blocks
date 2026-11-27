//! Spatial hash over a dense source surface: exact closest-point queries with barycentric
//! normal interpolation. Every remesh, projection and bake step reads the source through it.
use glam::Vec3;
use std::collections::HashMap;

pub struct SurfaceIndex {
    pub pos: Vec<Vec3>,
    pub nrm: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub parts: Vec<u32>,
    h: f32,
    lo: [i32; 3], hi: [i32; 3],
    cells: HashMap<(i32, i32, i32), Vec<u32>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Hit { pub p: Vec3, pub n: Vec3, pub tri: u32, pub dist: f32 }

/// Closest point on triangle (Ericson, RTCD 5.1.5) with barycentrics.
pub fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, Vec3) {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 { return (a, Vec3::X); }
    let bp = p - b; let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 { return (b, Vec3::Y); }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return (a + ab * v, Vec3::new(1.0 - v, v, 0.0)); }
    let cp = p - c; let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 { return (c, Vec3::Z); }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return (a + ac * w, Vec3::new(1.0 - w, 0.0, w)); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return (b + (c - b) * w, Vec3::new(0.0, 1.0 - w, w)); }
    let denom = 1.0 / (va + vb + vc); let (v, w) = (vb * denom, vc * denom);
    (a + ab * v + ac * w, Vec3::new(1.0 - v - w, v, w))
}

pub fn vertex_normals(pos: &[Vec3], tris: &[[u32; 3]]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; pos.len()];
    for t in tris { let f = (pos[t[1] as usize] - pos[t[0] as usize]).cross(pos[t[2] as usize] - pos[t[0] as usize]); for &v in t { n[v as usize] += f; } }
    n.iter().map(|v| v.normalize_or(Vec3::Y)).collect()
}

impl SurfaceIndex {
    pub fn new(pos: Vec<Vec3>, tris: Vec<[u32; 3]>, parts: Vec<u32>) -> Self {
        let nrm = vertex_normals(&pos, &tris);
        let mean = tris.iter().map(|t| pos[t[0] as usize].distance(pos[t[1] as usize])).sum::<f32>() / tris.len().max(1) as f32;
        let h = (mean * 2.0).max(1e-4);
        let mut cells: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            let ps = t.map(|v| pos[v as usize]);
            let lo = (ps[0].min(ps[1]).min(ps[2]) / h).floor(); let hi = (ps[0].max(ps[1]).max(ps[2]) / h).floor();
            for z in lo.z as i32..=hi.z as i32 { for y in lo.y as i32..=hi.y as i32 { for x in lo.x as i32..=hi.x as i32 { cells.entry((x, y, z)).or_default().push(i as u32); } } }
        }
        let mut lo = [i32::MAX; 3]; let mut hi = [i32::MIN; 3];
        for k in cells.keys() { let k = [k.0, k.1, k.2]; for a in 0..3 { lo[a] = lo[a].min(k[a]); hi[a] = hi[a].max(k[a]); } }
        SurfaceIndex { pos, nrm, tris, parts, h, lo, hi, cells }
    }
    pub fn from_mesh(m: &crate::canon::geometry_bundle::ProductionMesh) -> Self {
        Self::new(m.positions.iter().map(|&p| Vec3::from(p)).collect(), m.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect(), m.triangle_parts.clone())
    }
    pub fn cell(&self) -> f32 { self.h }
    /// Exact closest point on the indexed surface (ring search stops once no closer cell can exist).
    pub fn closest(&self, p: Vec3) -> Hit {
        let c = (p / self.h).floor(); let (cx, cy, cz) = (c.x as i32, c.y as i32, c.z as i32);
        let mut best = (f32::INFINITY, Vec3::ZERO, Vec3::ZERO, 0u32);
        let cc = [cx, cy, cz]; let rmax = (0..3).map(|a| (cc[a] - self.lo[a]).abs().max((self.hi[a] - cc[a]).abs())).max().unwrap_or(0);
        for r in 0..=rmax {
            for z in -r..=r { for y in -r..=r { for x in -r..=r {
                if x.abs().max(y.abs()).max(z.abs()) != r { continue; }
                let Some(list) = self.cells.get(&(cx + x, cy + y, cz + z)) else { continue };
                for &t in list { let tr = self.tris[t as usize];
                    let (q, bc) = closest_on_triangle(p, self.pos[tr[0] as usize], self.pos[tr[1] as usize], self.pos[tr[2] as usize]);
                    let d = q.distance_squared(p); if d < best.0 { best = (d, q, bc, t); } }
            } } }
            if best.0.is_finite() && best.0.sqrt() <= r as f32 * self.h { break; }
        }
        let tr = self.tris[best.3 as usize];
        let n = (self.nrm[tr[0] as usize] * best.2.x + self.nrm[tr[1] as usize] * best.2.y + self.nrm[tr[2] as usize] * best.2.z).normalize_or(Vec3::Y);
        Hit { p: best.1, n, tri: best.3, dist: best.0.sqrt() }
    }
    pub fn part_at(&self, p: Vec3) -> u32 { let h = self.closest(p); self.parts.get(h.tri as usize).copied().unwrap_or(0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn closest_matches_brute_force() {
        let m = crate::dcc::mesh::PolyMesh::uv_sphere(24, 12, 1.0);
        let tris = m.triangulate(); let idx = SurfaceIndex::new(m.pos.clone(), tris.clone(), vec![0; tris.len()]);
        for i in 0..200 { let f = i as f32; let p = Vec3::new((f * 0.37).sin(), (f * 0.71).cos(), (f * 1.3).sin()) * (0.3 + (i % 7) as f32 * 0.3);
            let brute = tris.iter().map(|t| closest_on_triangle(p, m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]).0.distance(p)).fold(f32::MAX, f32::min);
            assert!((idx.closest(p).dist - brute).abs() < 1e-5, "query {i}"); }
    }
}
