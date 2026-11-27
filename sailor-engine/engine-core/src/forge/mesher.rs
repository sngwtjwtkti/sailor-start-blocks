//! Sampled scalar grid + marching tetrahedra (Kuhn split, consistent across
//! cells). Shared edge vertices make every closed isosurface watertight and
//! 2-manifold by construction; triangles are wound outward (toward +field).
use glam::Vec3;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Grid { pub origin: Vec3, pub h: f32, /// point counts per axis
    pub dims: [u32; 3], pub values: Vec<f32> }

impl Grid {
    pub fn sample(lo: Vec3, hi: Vec3, cells_longest: u32, f: &dyn Fn(Vec3) -> f32) -> Grid {
        let ext = hi - lo; let h = ext.max_element() / cells_longest.max(4) as f32;
        let pad = 2.0 * h;
        let dims = [0, 1, 2].map(|k| ((ext[k] + 2.0 * pad) / h).ceil() as u32 + 1);
        // Centre the lattice on the bounds so mirror-symmetric shapes sample symmetrically.
        let c = (lo + hi) * 0.5;
        let origin = c - Vec3::new((dims[0] - 1) as f32, (dims[1] - 1) as f32, (dims[2] - 1) as f32) * h * 0.5;
        let mut values = Vec::with_capacity((dims[0] * dims[1] * dims[2]) as usize);
        for z in 0..dims[2] { for y in 0..dims[1] { for x in 0..dims[0] {
            let v = f(origin + Vec3::new(x as f32, y as f32, z as f32) * h);
            values.push(if v == 0.0 { 1e-7 } else { v });
        } } }
        let mut g = Grid { origin, h, dims, values };
        g.seal();
        g
    }
    /// Forces the outer shell positive so every surface closes inside the grid.
    pub fn seal(&mut self) {
        let [nx, ny, nz] = self.dims;
        for z in 0..nz { for y in 0..ny { for x in 0..nx {
            if x == 0 || y == 0 || z == 0 || x == nx - 1 || y == ny - 1 || z == nz - 1 { let i = self.idx(x, y, z); if self.values[i] <= 0.0 { self.values[i] = self.h; } }
        } } }
    }
    pub fn idx(&self, x: u32, y: u32, z: u32) -> usize { (x + self.dims[0] * (y + self.dims[1] * z)) as usize }
    pub fn pos(&self, i: usize) -> Vec3 {
        let nx = self.dims[0] as usize; let ny = self.dims[1] as usize;
        self.origin + Vec3::new((i % nx) as f32, ((i / nx) % ny) as f32, (i / (nx * ny)) as f32) * self.h
    }
    pub fn occupied(&self) -> Vec<u32> { self.values.iter().enumerate().filter(|(_, v)| **v < 0.0).map(|(i, _)| i as u32).collect() }
}

pub struct IsoMesh { pub positions: Vec<[f32; 3]>, pub indices: Vec<u32> }

const TETS: [[usize; 4]; 6] = [[0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7], [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7]];

pub fn polygonize(g: &Grid) -> IsoMesh {
    let mut cache: HashMap<(usize, usize), u32> = HashMap::new();
    let mut positions: Vec<[f32; 3]> = vec![]; let mut indices = vec![];
    let [nx, ny, nz] = g.dims;
    let mut vert = |a: usize, b: usize, positions: &mut Vec<[f32; 3]>| -> u32 {
        let key = (a.min(b), a.max(b));
        *cache.entry(key).or_insert_with(|| {
            let (va, vb) = (g.values[key.0], g.values[key.1]);
            let t = va / (va - vb);
            let p = g.pos(key.0).lerp(g.pos(key.1), t);
            positions.push(p.into()); (positions.len() - 1) as u32
        })
    };
    for z in 0..nz - 1 { for y in 0..ny - 1 { for x in 0..nx - 1 {
        let c: [usize; 8] = std::array::from_fn(|k| g.idx(x + (k & 1) as u32, y + ((k >> 1) & 1) as u32, z + ((k >> 2) & 1) as u32));
        for t in TETS {
            let v = t.map(|k| c[k]);
            let ins: Vec<usize> = v.iter().cloned().filter(|&i| g.values[i] < 0.0).collect();
            let out: Vec<usize> = v.iter().cloned().filter(|&i| g.values[i] >= 0.0).collect();
            if ins.is_empty() || out.is_empty() { continue; }
            let mean = |s: &[usize]| s.iter().map(|&i| g.pos(i)).sum::<Vec3>() / s.len() as f32;
            let dir = mean(&out) - mean(&ins);
            let polys: Vec<Vec<(usize, usize)>> = match ins.len() {
                1 => vec![out.iter().map(|&o| (ins[0], o)).collect()],
                3 => vec![ins.iter().map(|&i| (i, out[0])).collect()],
                _ => vec![vec![(ins[0], out[0]), (ins[0], out[1]), (ins[1], out[1]), (ins[1], out[0])]],
            };
            for poly in polys {
                let ids: Vec<u32> = poly.iter().map(|&(a, b)| vert(a, b, &mut positions)).collect();
                let tris: Vec<[u32; 3]> = if ids.len() == 3 { vec![[ids[0], ids[1], ids[2]]] } else { vec![[ids[0], ids[1], ids[2]], [ids[0], ids[2], ids[3]]] };
                for mut tri in tris {
                    let p = tri.map(|i| Vec3::from(positions[i as usize]));
                    if (p[1] - p[0]).cross(p[2] - p[0]).dot(dir) < 0.0 { tri.swap(1, 2); }
                    indices.extend(tri);
                }
            }
        }
    } } }
    IsoMesh { positions, indices }
}

/// Central-difference normal of `f`, falling back to +Y on flat spots.
pub fn gradient(f: &dyn Fn(Vec3) -> f32, p: Vec3, e: f32) -> Vec3 {
    let g = Vec3::new(f(p + Vec3::X * e) - f(p - Vec3::X * e), f(p + Vec3::Y * e) - f(p - Vec3::Y * e), f(p + Vec3::Z * e) - f(p - Vec3::Z * e));
    if g.length_squared() > 1e-20 { g.normalize() } else { Vec3::Y }
}

/// Undirected edge use counts: (boundary edges, non-manifold edges).
pub fn edge_defects(indices: &[u32]) -> (usize, usize) {
    let mut m: HashMap<(u32, u32), u32> = HashMap::new();
    for t in indices.chunks(3) { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); *m.entry((a.min(b), a.max(b))).or_default() += 1; } }
    (m.values().filter(|&&c| c == 1).count(), m.values().filter(|&&c| c > 2).count())
}

pub fn signed_volume(pos: &[[f32; 3]], indices: &[u32]) -> f32 {
    indices.chunks(3).map(|t| { let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(pos[t[k] as usize])); a.dot(b.cross(c)) / 6.0 }).sum()
}
