//! Continuous mesh synthesis: SDF surface nets (watertight organic shapes), Loop subdivision,
//! displaced/faceted rocks, a rounded-bevel box and a lobed foliage crown.
use crate::{animation::Rig, mesh::Vertex, terrain::noise};
use glam::Vec3;
use std::collections::HashMap;

pub fn vert(p: Vec3, n: Vec3, uv: [f32; 2]) -> Vertex {
    let t = { let t = Vec3::Y.cross(n); if t.length_squared() < 1e-6 { Vec3::X } else { t.normalize() } };
    Vertex { pos: p.into(), normal: n.into(), uv, tangent: t.extend(1.0).into(), joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }
}

// ---------- SDF primitives ----------
pub fn smin(a: f32, b: f32, k: f32) -> f32 { let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0); b + (a - b) * h - k * h * (1.0 - h) }
/// Segment parameter and distance from p to segment a-b.
fn seg(p: Vec3, a: Vec3, b: Vec3) -> (f32, f32) {
    let ab = b - a; let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (t, (p - (a + ab * t)).length())
}
pub fn capsule(p: Vec3, a: Vec3, b: Vec3, r0: f32, r1: f32) -> f32 { let (t, d) = seg(p, a, b); d - (r0 + (r1 - r0) * t) }
pub fn ellipsoid(p: Vec3, c: Vec3, r: Vec3) -> f32 { let q = (p - c) / r; (q.length() - 1.0) * r.min_element() }

/// Surface nets over an SDF: one vertex per sign-changing cell, one quad per crossing edge.
/// Closed (watertight) whenever the surface stays inside the padded bounds.
pub fn surface_nets(f: &dyn Fn(Vec3) -> f32, lo: Vec3, hi: Vec3, step: f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<[u32; 3]>) {
    let n = ((hi - lo) / step).ceil().as_ivec3() + 1; let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let at = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
    let mut s = vec![0f32; nx * ny * nz]; let id = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    for z in 0..nz { for y in 0..ny { for x in 0..nx { s[id(x, y, z)] = f(at(x, y, z)); } } }
    let mut cell = HashMap::new(); let mut pos = vec![];
    for z in 0..nz - 1 { for y in 0..ny - 1 { for x in 0..nx - 1 {
        let c: Vec<(Vec3, f32)> = (0..8).map(|k| { let (a, b, d) = (x + (k & 1), y + ((k >> 1) & 1), z + (k >> 2)); (at(a, b, d), s[id(a, b, d)]) }).collect();
        let inside = c.iter().filter(|v| v.1 < 0.0).count(); if inside == 0 || inside == 8 { continue; }
        let mut sum = Vec3::ZERO; let mut cnt = 0.0;
        for (i, j) in [(0,1),(2,3),(4,5),(6,7),(0,2),(1,3),(4,6),(5,7),(0,4),(1,5),(2,6),(3,7)] {
            let (a, b) = (c[i], c[j]);
            if (a.1 < 0.0) != (b.1 < 0.0) { sum += a.0.lerp(b.0, a.1 / (a.1 - b.1)); cnt += 1.0; }
        }
        cell.insert((x, y, z), pos.len() as u32); pos.push(sum / cnt);
    } } }
    let grad = |p: Vec3| { let e = step * 0.5;
        Vec3::new(f(p + Vec3::X * e) - f(p - Vec3::X * e), f(p + Vec3::Y * e) - f(p - Vec3::Y * e), f(p + Vec3::Z * e) - f(p - Vec3::Z * e)).normalize_or(Vec3::Y) };
    let nrm: Vec<Vec3> = pos.iter().map(|p| grad(*p)).collect();
    let mut tris = vec![];
    for z in 1..nz - 1 { for y in 1..ny - 1 { for x in 1..nx - 1 {
        let s0 = s[id(x, y, z)] < 0.0;
        // edges +x, +y, +z from this sample; the 4 cells around each edge
        for axis in 0..3 {
            let (x1, y1, z1) = match axis { 0 => (x + 1, y, z), 1 => (x, y + 1, z), _ => (x, y, z + 1) };
            if x1 >= nx || y1 >= ny || z1 >= nz || (s[id(x1, y1, z1)] < 0.0) == s0 { continue; }
            let q: [(usize, usize, usize); 4] = match axis {
                0 => [(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)],
                1 => [(x - 1, y, z - 1), (x - 1, y, z), (x, y, z), (x, y, z - 1)],
                _ => [(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)],
            };
            let Some(v) = q.iter().map(|c| cell.get(c).copied()).collect::<Option<Vec<u32>>>() else { continue };
            // Quad winds counter-clockwise around +axis; outward is +axis when the lower sample is inside.
            let quad = if s0 { [v[0], v[1], v[2], v[3]] } else { [v[0], v[3], v[2], v[1]] };
            // Split along the shorter diagonal for better-shaped triangles.
            let d02 = (pos[quad[0] as usize] - pos[quad[2] as usize]).length_squared();
            let d13 = (pos[quad[1] as usize] - pos[quad[3] as usize]).length_squared();
            if d02 <= d13 { tris.push([quad[0], quad[1], quad[2]]); tris.push([quad[0], quad[2], quad[3]]); }
            else { tris.push([quad[1], quad[2], quad[3]]); tris.push([quad[1], quad[3], quad[0]]); }
        }
    } } }
    (pos, nrm, tris)
}

// ---------- Humanoid ----------
/// Bones as (owning joint, start, end) in bind space; the extra end points cover head, hands and feet.
fn bones(rig: &Rig) -> Vec<(usize, Vec3, Vec3, f32)> {
    let j = |i: usize| rig.bind_world[i].w_axis.truncate();
    // (owner, start, end, flesh radius): distance is measured in units of the bone's own thickness.
    let mut b = vec![(0, j(0), j(1) - Vec3::Y * 0.14, 0.16), (1, j(1) - Vec3::Y * 0.14, j(2), 0.17), (2, j(2), j(2) + Vec3::Y * 0.26, 0.1),
        (1, j(1), j(3), 0.1), (1, j(1), j(6), 0.1), (3, j(3), j(4), 0.055), (4, j(4), j(5), 0.04), (5, j(5), j(5) - Vec3::Y * 0.15, 0.035),
        (6, j(6), j(7), 0.055), (7, j(7), j(8), 0.04), (8, j(8), j(8) - Vec3::Y * 0.15, 0.035),
        (0, j(0), j(9), 0.15), (0, j(0), j(12), 0.15), (9, j(9), j(10), 0.085), (10, j(10), j(11), 0.055), (12, j(12), j(13), 0.085), (13, j(13), j(14), 0.055),
        (11, j(11), j(11) + Vec3::new(0.0, -0.03, -0.18), 0.045), (14, j(14), j(14) + Vec3::new(0.0, -0.03, -0.18), 0.045),
        (15, j(15), j(16), 0.035)];
    b.retain(|x| (x.2 - x.1).length() > 1e-4); b
}
pub fn humanoid_sdf(rig: &Rig) -> impl Fn(Vec3) -> f32 {
    let j: Vec<Vec3> = (0..rig.joints.len()).map(|i| rig.bind_world[i].w_axis.truncate()).collect();
    move |p: Vec3| {
        let (hip, chest, head) = (j[0], j[1], j[2]);
        // Sculpted torso: pelvis, waist, ribcage with pecs and shoulder blades.
        let mut d = ellipsoid(p, hip + Vec3::Y * 0.02, Vec3::new(0.175, 0.13, 0.12));
        d = smin(d, capsule(p, hip + Vec3::Y * 0.06, chest - Vec3::Y * 0.12, 0.125, 0.14), 0.07);
        d = smin(d, ellipsoid(p, chest - Vec3::Y * 0.1, Vec3::new(0.2, 0.17, 0.125)), 0.07);
        for s in [-1.0f32, 1.0] { d = smin(d, ellipsoid(p, chest + Vec3::new(0.08 * s, -0.11, -0.06), Vec3::new(0.085, 0.07, 0.06)), 0.04); }
        // Neck, cranium and jaw.
        d = smin(d, capsule(p, chest - Vec3::Y * 0.02, head + Vec3::Y * 0.04, 0.062, 0.05), 0.05);
        d = smin(d, ellipsoid(p, head + Vec3::new(0.0, 0.12, 0.01), Vec3::new(0.1, 0.12, 0.115)), 0.04);
        d = smin(d, ellipsoid(p, head + Vec3::new(0.0, 0.05, -0.05), Vec3::new(0.075, 0.065, 0.07)), 0.04);
        d = smin(d, ellipsoid(p, head + Vec3::new(0.0, 0.1, -0.11), Vec3::new(0.018, 0.03, 0.02)), 0.015); // nose
        // Arms: trapezius into deltoid, biceps taper to wrist, hand with thumb.
        for (sh, el, ha) in [(j[3], j[4], j[5]), (j[6], j[7], j[8])] {
            d = smin(d, capsule(p, chest + Vec3::new(0.0, 0.0, 0.01), sh, 0.08, 0.07), 0.06);
            d = smin(d, ellipsoid(p, sh + Vec3::new(0.0, -0.03, 0.0), Vec3::new(0.075, 0.085, 0.075)), 0.04);
            d = smin(d, capsule(p, sh, el, 0.062, 0.045), 0.03);
            // Forearm and hand blend only into the arm (tiny k) so they never web onto the hips.
            let arm = smin(capsule(p, el, ha, 0.045, 0.032), ellipsoid(p, ha - Vec3::Y * 0.07, Vec3::new(0.028, 0.075, 0.045)), 0.025);
            d = smin(d, arm, 0.008);
            d = smin(d, capsule(p, ha - Vec3::new(0.0, 0.03, 0.03), ha - Vec3::new(0.0, 0.08, 0.055), 0.014, 0.011), 0.012);
        }
        // Legs: glutes, thigh, calf muscle, ankle, shoe.
        for (hp, kn, ft) in [(j[9], j[10], j[11]), (j[12], j[13], j[14])] {
            d = smin(d, ellipsoid(p, hp + Vec3::new(0.0, -0.02, 0.05), Vec3::new(0.09, 0.1, 0.08)), 0.05);
            d = smin(d, capsule(p, hp, kn, 0.095, 0.06), 0.05);
            d = smin(d, capsule(p, kn, ft, 0.058, 0.04), 0.03);
            d = smin(d, ellipsoid(p, kn.lerp(ft, 0.3) + Vec3::Z * 0.02, Vec3::new(0.055, 0.1, 0.055)), 0.03);
            d = smin(d, capsule(p, ft + Vec3::new(0.0, -0.035, 0.04), ft + Vec3::new(0.0, -0.045, -0.16), 0.045, 0.05), 0.03);
        }
        // Back strap (secondary spring joint).
        smin(d, capsule(p, j[15], j[16], 0.04, 0.028), 0.02)
    }
}
pub const HUMANOID_STEP: f32 = 0.012;
/// Body region for the shader's material split: 0 skin (head, neck, forearms, hands), 1 shirt, 2 trousers, 3 shoes.
pub fn body_region(rig: &Rig, p: Vec3, owner: usize) -> u32 {
    let j = |i: usize| rig.bind_world[i].w_axis.truncate();
    match owner {
        2 | 4 | 5 | 7 | 8 => 0,
        11 | 14 => 3,
        9 | 10 | 12 | 13 => 2,
        0 => if p.y > j(0).y + 0.07 { 1 } else { 2 },
        1 => if p.y > j(2).y - 0.03 { 0 } else { 1 },
        _ => 1,
    }
}
pub fn humanoid() -> (Vec<Vertex>, Vec<u16>) {
    let rig = Rig::humanoid(); let f = humanoid_sdf(&rig);
    let (pos, nrm, tris) = surface_nets(&f, Vec3::new(-0.6, -0.12, -0.35), Vec3::new(0.6, 1.95, 0.35), HUMANOID_STEP);
    let bs = bones(&rig);
    let verts = pos.iter().zip(&nrm).map(|(p, n)| {
        let mut v = vert(*p, *n, [0.0, p.y * 0.5]);
        // Two nearest bones by thickness-relative distance, inverse^6 blended: smooth deformation across every joint.
        let mut best: Vec<(usize, f32)> = bs.iter().map(|(o, a, b, r)| (*o, seg(*p, *a, *b).1 / r)).collect();
        best.sort_by(|a, b| a.1.total_cmp(&b.1));
        let w0 = 1.0 / (best[0].1 + 0.05).powi(6);
        // The second influence must be a direct parent or child of the first: a hand hanging by the hip never takes hip weight.
        let linked = |a: usize, b: usize| rig.joints[a].parent == Some(b) || rig.joints[b].parent == Some(a);
        let second = best.iter().find(|b| b.0 != best[0].0 && linked(b.0, best[0].0)).copied()
            .unwrap_or_else(|| best.iter().find(|b| b.0 != best[0].0).copied().unwrap());
        let w1 = 1.0 / (second.1 + 0.05).powi(6);
        v.joints = [best[0].0 as u32, second.0 as u32, 0, 0];
        v.uv[0] = body_region(&rig, *p, best[0].0) as f32;
        let w1n = w1 / (w0 + w1); v.weights = [1.0 - w1n, w1n, 0.0, 0.0]; v
    }).collect::<Vec<_>>();
    assert!(verts.len() < 65_536, "humanoid fits u16 indices");
    (verts, tris.into_iter().flatten().map(|i| i as u16).collect())
}

// ---------- Loop subdivision ----------
pub fn loop_subdivide(pos: &[Vec3], tris: &[[u32; 3]]) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut opp: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let mut nbr: Vec<Vec<u32>> = vec![vec![]; pos.len()];
    for t in tris { for k in 0..3 { let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        opp.entry(key(a, b)).or_default().push(c);
        if !nbr[a as usize].contains(&b) { nbr[a as usize].push(b); } if !nbr[b as usize].contains(&a) { nbr[b as usize].push(a); } } }
    let mut out: Vec<Vec3> = pos.iter().enumerate().map(|(i, p)| {
        let n = nbr[i].len() as f32; if n < 3.0 { return *p; }
        let beta = if n == 3.0 { 3.0 / 16.0 } else { 3.0 / (8.0 * n) };
        *p * (1.0 - n * beta) + nbr[i].iter().map(|j| pos[*j as usize]).sum::<Vec3>() * beta
    }).collect();
    let mut mid = HashMap::new();
    let mut edge = |a: u32, b: u32, out: &mut Vec<Vec3>| *mid.entry(key(a, b)).or_insert_with(|| {
        let o = &opp[&key(a, b)];
        let p = if o.len() == 2 { (pos[a as usize] + pos[b as usize]) * 0.375 + (pos[o[0] as usize] + pos[o[1] as usize]) * 0.125 }
            else { (pos[a as usize] + pos[b as usize]) * 0.5 };
        out.push(p); (out.len() - 1) as u32 });
    let mut nt = vec![];
    for t in tris {
        let (ab, bc, ca) = (edge(t[0], t[1], &mut out), edge(t[1], t[2], &mut out), edge(t[2], t[0], &mut out));
        nt.extend([[t[0], ab, ca], [ab, t[1], bc], [ca, bc, t[2]], [ab, bc, ca]]);
    }
    (out, nt)
}
pub fn icosahedron() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let p = [(-1.0, g, 0.0), (1.0, g, 0.0), (-1.0, -g, 0.0), (1.0, -g, 0.0), (0.0, -1.0, g), (0.0, 1.0, g), (0.0, -1.0, -g), (0.0, 1.0, -g),
        (g, 0.0, -1.0), (g, 0.0, 1.0), (-g, 0.0, -1.0), (-g, 0.0, 1.0)].map(|(x, y, z)| Vec3::new(x, y, z).normalize());
    let t = [[0,11,5],[0,5,1],[0,1,7],[0,7,10],[0,10,11],[1,5,9],[5,11,4],[11,10,2],[10,7,6],[7,1,8],
        [3,9,4],[3,4,2],[3,2,6],[3,6,8],[3,8,9],[4,9,5],[2,4,11],[6,2,10],[8,6,7],[9,8,1]];
    (p.to_vec(), t.to_vec())
}
/// Area-weighted smooth vertex normals.
pub fn smooth_normals(pos: &[Vec3], tris: &[[u32; 3]]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; pos.len()];
    for t in tris { let f = (pos[t[1] as usize] - pos[t[0] as usize]).cross(pos[t[2] as usize] - pos[t[0] as usize]); for i in t { n[*i as usize] += f; } }
    n.into_iter().map(|v| v.normalize_or(Vec3::Y)).collect()
}
fn pack(pos: &[Vec3], nrm: &[Vec3], tris: &[[u32; 3]]) -> (Vec<Vertex>, Vec<u32>) {
    let v = pos.iter().zip(nrm).map(|(p, n)| vert(*p, *n, [p.x * 0.5 + p.z * 0.5, p.y + p.z * 0.3])).collect();
    (v, tris.iter().flatten().copied().collect())
}
/// Eroded boulder: Loop-subdivided icosahedron, fbm displacement, then sharp fracture planes.
pub fn rock(seed: u32) -> (Vec<Vertex>, Vec<u32>) {
    let (mut p, mut t) = icosahedron();
    for _ in 0..4 { let r = loop_subdivide(&p, &t); p = r.0; t = r.1; }
    let planes: Vec<(Vec3, f32)> = (0..7).map(|k| { let a = noise(k as f32 * 3.1, 0.5, seed) * std::f32::consts::TAU;
        let b = noise(0.5, k as f32 * 2.3, seed + 1) * 1.6 - 0.3;
        (Vec3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos()).normalize(), 0.36 + noise(k as f32, 1.7, seed + 2) * 0.1) }).collect();
    for v in &mut p {
        let d = v.normalize();
        let mut r = 0.5; let mut amp = 0.09; let mut fr = 2.0;
        for o in 0..4 { r += (noise(d.x * fr + d.y * 7.0, d.z * fr - d.y * 3.0, seed + 10 + o) - 0.5) * amp; amp *= 0.5; fr *= 2.1; }
        let mut q = d * r;
        for (n, off) in &planes { let s = q.dot(*n); if s > *off { q -= *n * (s - off); } } // flat fractured facets
        *v = Vec3::new(q.x, q.y.max(-0.25) + 0.25, q.z); // flattened base sits on the ground
    }
    let n = smooth_normals(&p, &t); pack(&p, &n, &t)
}
/// Rounded-bevel unit cube (same face layout and UVs as mesh::cube), bevel radius `r` in unit size.
pub fn bevel_box(r: f32) -> (Vec<Vertex>, Vec<u16>) {
    let r2 = (r * 2.0).clamp(0.0, 0.9); let mut st = vec![-1.0];
    for k in 1..=3 { st.push(-1.0 + r2 * k as f32 / 3.0); } st.push(0.0); for k in (0..=3).rev() { st.push(1.0 - r2 * k as f32 / 3.0); }
    st.dedup(); st.push(1.0); st.dedup(); let m = st.len();
    let (mut v, mut i) = (vec![], vec![]);
    for n in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
        let u = if n.y.abs() > 0.5 { Vec3::X } else { Vec3::Y }; let w = n.cross(u); let b = v.len() as u16;
        for c in &st { for a in &st {
            let q = n + u * *a + w * *c; let inner = q.clamp(Vec3::splat(-1.0 + r2), Vec3::splat(1.0 - r2));
            let dir = (q - inner).normalize_or(n);
            let mut vx = vert((inner + dir * r2) * 0.5, dir, [a * 0.5 + 0.5, c * 0.5 + 0.5]); vx.tangent = u.extend(1.0).into(); v.push(vx);
        } }
        for y in 0..m - 1 { for x in 0..m - 1 { let a = b + (y * m + x) as u16; let mm = m as u16;
            i.extend([a, a + 1, a + mm + 1, a, a + mm + 1, a + mm]); } }
    }
    (v, i)
}
/// Lobed foliage crown in canopy space (base y≈0.25, top y≈1, radius ≤1), watertight.
pub fn canopy() -> (Vec<Vertex>, Vec<u32>) {
    let f = |p: Vec3| {
        let mut d = ellipsoid(p, Vec3::new(0.0, 0.55, 0.0), Vec3::new(0.62, 0.3, 0.62));
        for k in 0..5 { let a = k as f32 * 1.2566 + 0.3;
            d = smin(d, ellipsoid(p, Vec3::new(a.cos() * 0.5, 0.48 + (k % 2) as f32 * 0.08, a.sin() * 0.5), Vec3::new(0.38, 0.22, 0.38)), 0.12); }
        d = smin(d, ellipsoid(p, Vec3::new(0.05, 0.8, -0.03), Vec3::new(0.38, 0.2, 0.38)), 0.12);
        d - (noise(p.x * 9.0 + p.y * 4.0, p.z * 9.0 - p.y * 3.0, 77) - 0.5) * 0.06
    };
    let (p, n, t) = surface_nets(&f, Vec3::new(-1.05, 0.1, -1.05), Vec3::new(1.05, 1.2, 1.05), 0.04);
    pack(&p, &n, &t)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every directed edge appears once and its reverse once: closed, consistently wound 2-manifold.
    fn assert_watertight(t: &[[u32; 3]]) {
        let mut e: HashMap<(u32, u32), u32> = HashMap::new();
        for tr in t { for k in 0..3 { *e.entry((tr[k], tr[(k + 1) % 3])).or_default() += 1; } }
        let bad = e.iter().filter(|((a, b), c)| **c != 1 || e.get(&(*b, *a)) != Some(&1)).count();
        assert_eq!(bad, 0, "{bad} non-manifold / open / flipped edges of {}", e.len());
    }
    /// Closed and consistently wound (each directed edge matched by its reverse); returns pinched edges shared by >2 faces.
    fn assert_closed(t: &[[u32; 3]]) -> usize {
        let mut e: HashMap<(u32, u32), u32> = HashMap::new();
        for tr in t { for k in 0..3 { *e.entry((tr[k], tr[(k + 1) % 3])).or_default() += 1; } }
        assert!(e.iter().all(|((a, b), c)| e.get(&(*b, *a)) == Some(c)), "open or flipped edge");
        e.values().filter(|c| **c > 1).count()
    }
    fn tris_u16(i: &[u16]) -> Vec<[u32; 3]> { i.chunks(3).map(|c| [c[0] as u32, c[1] as u32, c[2] as u32]).collect() }
    fn tris_u32(i: &[u32]) -> Vec<[u32; 3]> { i.chunks(3).map(|c| [c[0], c[1], c[2]]).collect() }
    fn outward(v: &[Vertex], t: &[[u32; 3]]) -> f32 {
        let ok = t.iter().filter(|t| { let p = |k: usize| Vec3::from(v[t[k] as usize].pos);
            let n: Vec3 = (0..3).map(|k| Vec3::from(v[t[k] as usize].normal)).sum(); (p(1) - p(0)).cross(p(2) - p(0)).dot(n) > 0.0 }).count();
        ok as f32 / t.len() as f32
    }
    #[test]
    fn loop_subdivision_scales_and_stays_closed() {
        let (mut p, mut t) = icosahedron(); assert_watertight(&t);
        for lvl in 1..=3 { let r = loop_subdivide(&p, &t); p = r.0; t = r.1;
            assert_eq!(t.len(), 20 * 4usize.pow(lvl)); assert_eq!(p.len(), 10 * 4usize.pow(lvl) + 2); assert_watertight(&t); }
        // Loop shrinks toward the limit surface smoothly: all points stay near a sphere.
        let r: Vec<f32> = p.iter().map(|v| v.length()).collect();
        let (lo, hi) = r.iter().fold((9f32, 0f32), |(a, b), x| (a.min(*x), b.max(*x)));
        assert!(hi - lo < 0.04, "{lo} {hi}");
    }
    #[test]
    fn humanoid_is_one_watertight_surface_with_unit_normals() {
        let (v, i) = humanoid(); let t = tris_u16(&i);
        assert!(v.len() > 8000, "high-res: {}", v.len()); assert_watertight(&t);
        assert!(v.iter().all(|v| (Vec3::from(v.normal).length() - 1.0).abs() < 1e-3));
        assert!(outward(&v, &t) > 0.999);
        // One connected component: no floating parts or seams anywhere (shoulders, neck, hips, knees).
        let mut parent: Vec<u32> = (0..v.len() as u32).collect();
        fn find(p: &mut Vec<u32>, x: u32) -> u32 { let mut x = x; while p[x as usize] != x { p[x as usize] = p[p[x as usize] as usize]; x = p[x as usize]; } x }
        for tr in &t { for k in 1..3 { let (a, b) = (find(&mut parent, tr[0]), find(&mut parent, tr[k])); parent[a as usize] = b; } }
        let root = find(&mut parent, 0); assert!((0..v.len() as u32).all(|x| find(&mut parent, x) == root), "single connected body");
    }
    #[test]
    fn humanoid_has_no_joint_seam_gaps() {
        let rig = Rig::humanoid(); let f = humanoid_sdf(&rig);
        let j = |i: usize| rig.bind_world[i].w_axis.truncate();
        // Densely sample every bone path: the bone must be inside flesh everywhere, including across joints.
        for (a, b) in [(0, 1), (1, 2), (1, 3), (3, 4), (4, 5), (1, 6), (6, 7), (7, 8), (0, 9), (9, 10), (10, 11), (0, 12), (12, 13), (13, 14), (15, 16)] {
            for k in 0..=40 { let p = j(a).lerp(j(b), k as f32 / 40.0); assert!(f(p) < -0.008, "gap between joints {a}-{b} at {p}: {}", f(p)); }
        }
    }
    #[test]
    fn humanoid_is_dressed_and_hands_never_follow_the_hips() {
        let rig = Rig::humanoid(); let (v, _) = humanoid();
        let hand = rig.bind_world[5].w_axis.truncate();
        for x in &v {
            let p = Vec3::from(x.pos);
            if p.distance(hand) < 0.06 { assert_eq!(x.uv[0], 0.0, "hands are skin"); assert!(!x.joints[..2].contains(&0) || x.weights[x.joints.iter().position(|j| *j == 0).unwrap()] < 0.01, "hand takes no pelvis weight"); }
        }
        let count = |r: f32| v.iter().filter(|x| x.uv[0] == r).count();
        for r in 0..4 { assert!(count(r as f32) > 100, "region {r} present"); }
    }
    #[test]
    fn humanoid_weights_blend_and_follow_bones() {
        let (v, _) = humanoid();
        for p in &v { assert!((p.weights.iter().sum::<f32>() - 1.0).abs() < 1e-5); assert!(p.joints.iter().all(|j| *j < 17)); }
        assert!(v.iter().any(|p| p.weights[0] > 0.3 && p.weights[1] > 0.3), "joints blend smoothly");
        let thigh = v.iter().find(|p| p.pos[1] > 0.6 && p.pos[1] < 0.75 && p.pos[0] < -0.1).unwrap();
        assert!(thigh.joints[0] == 9, "left thigh follows the left hip joint");
    }
    #[test]
    fn rocks_are_closed_faceted_and_finite() {
        for seed in [1, 2, 3] { let (v, i) = rock(seed); let t = tris_u32(&i); assert_watertight(&t);
            assert!(v.iter().all(|v| v.pos.iter().chain(&v.normal).all(|x| x.is_finite())));
            assert!(outward(&v, &t) > 0.99); assert!(v.iter().all(|v| v.pos[1] >= -1e-4)); }
        assert_ne!(rock(1).0[100].pos, rock(2).0[100].pos, "seed varies shape");
    }
    #[test]
    fn bevel_box_rounds_edges_and_faces_outward() {
        let (v, i) = bevel_box(0.04); let t = tris_u16(&i); assert!(outward(&v, &t) > 0.999);
        assert!(v.iter().all(|v| Vec3::from(v.pos).abs().max_element() <= 0.5 + 1e-5));
        let edge = v.iter().find(|v| (v.pos[0] - 0.5).abs() < 1e-4 && (v.pos[1] - 0.5).abs() < 1e-4);
        assert!(edge.is_none(), "sharp corner edge replaced by bevel");
    }
    #[test]
    fn canopy_is_watertight_lumpy_crown() {
        let (v, i) = canopy(); let t = tris_u32(&i);
        let pinched = assert_closed(&t); assert!(pinched * 1000 < t.len(), "{pinched} pinched edges"); assert!(outward(&v, &t) > 0.999);
        assert!(v.iter().all(|v| v.pos[1] > 0.1 && v.pos[1] < 1.1 && v.pos[0].abs() <= 1.05));
    }
}
