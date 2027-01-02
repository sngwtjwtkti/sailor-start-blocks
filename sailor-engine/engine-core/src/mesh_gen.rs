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
pub fn smax(a: f32, b: f32, k: f32) -> f32 { -smin(-a, -b, k) }
pub fn round_box(p: Vec3, c: Vec3, half: Vec3, r: f32) -> f32 { let q = (p - c).abs() - half + r; q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - r }
pub fn capsule(p: Vec3, a: Vec3, b: Vec3, r0: f32, r1: f32) -> f32 { let (t, d) = seg(p, a, b); d - (r0 + (r1 - r0) * t) }
pub fn ellipsoid(p: Vec3, c: Vec3, r: Vec3) -> f32 { let q = (p - c) / r; (q.length() - 1.0) * r.min_element() }

/// Surface nets over an SDF: one vertex per sign-changing cell, one quad per crossing edge.
/// Closed (watertight) whenever the surface stays inside the padded bounds.
pub fn surface_nets(f: &dyn Fn(Vec3) -> f32, lo: Vec3, hi: Vec3, step: f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<[u32; 3]>) {
    let n = ((hi - lo) / step).ceil().as_ivec3() + 1; let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let at = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
    let mut s = vec![0f32; nx * ny * nz]; let id = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    for z in 0..nz { for y in 0..ny { for x in 0..nx { s[id(x, y, z)] = f(at(x, y, z)); } } }
    nets_from_samples(f, s, lo, step, (nx, ny, nz))
}
/// Surface nets with the SDF sampled on every core in parallel (same output as `surface_nets`).
pub fn surface_nets_par(f: &(dyn Fn(Vec3) -> f32 + Sync), lo: Vec3, hi: Vec3, step: f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<[u32; 3]>) {
    let n = ((hi - lo) / step).ceil().as_ivec3() + 1; let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let mut s = vec![0f32; nx * ny * nz];
    let threads = crate::par::parallelism().clamp(1, 16);
    let slab = nx * ny; let per = nz.div_ceil(threads).max(1);
    crate::par::scope(|sc| { for (c, chunk) in s.chunks_mut(slab * per).enumerate() { sc.spawn(move || {
        for (k, v) in chunk.iter_mut().enumerate() { let i = c * slab * per + k; let (x, y, z) = (i % nx, (i / nx) % ny, i / slab);
            *v = f(lo + Vec3::new(x as f32, y as f32, z as f32) * step); } }); } });
    nets_from_samples(f, s, lo, step, (nx, ny, nz))
}
fn nets_from_samples(f: &dyn Fn(Vec3) -> f32, s: Vec<f32>, lo: Vec3, step: f32, (nx, ny, nz): (usize, usize, usize)) -> (Vec<Vec3>, Vec<Vec3>, Vec<[u32; 3]>) {
    let at = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * step;
    let id = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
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
    let mut tris: Vec<[u32; 3]> = vec![];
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
    let (mut pos, mut nrm) = (pos, nrm);
    split_pinches(&mut pos, &mut nrm, &mut tris);
    (pos, nrm, tris)
}

/// Manifold repair for surface nets: where an ambiguous cell made two surface sheets share a vertex (an edge used by four
/// faces), pair each face with its nearest opposite-wound neighbour across the edge, then give every fan of faces around a
/// vertex its own copy of it. Positions are unchanged; every edge ends up shared by exactly two faces.
pub fn split_pinches(pos: &mut Vec<Vec3>, nrm: &mut Vec<Vec3>, tris: &mut [[u32; 3]]) {
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut edges: HashMap<(u32, u32), Vec<(usize, bool)>> = HashMap::new();
    for (f, t) in tris.iter().enumerate() { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); edges.entry(key(a, b)).or_default().push((f, a < b)); } }
    if edges.values().all(|e| e.len() == 2) { return; }
    let cen = |f: usize| (pos[tris[f][0] as usize] + pos[tris[f][1] as usize] + pos[tris[f][2] as usize]) / 3.0;
    let mut link: Vec<Vec<usize>> = vec![vec![]; tris.len()];
    for e in edges.values() {
        let (fw, mut bw): (Vec<usize>, Vec<usize>) = (e.iter().filter(|x| x.1).map(|x| x.0).collect(), e.iter().filter(|x| !x.1).map(|x| x.0).collect());
        for f in fw { if bw.is_empty() { break; }
            let (bi, _) = bw.iter().enumerate().map(|(i, g)| (i, cen(f).distance_squared(cen(*g)))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let g = bw.swap_remove(bi); link[f].push(g); link[g].push(f); }
    }
    let mut around: Vec<Vec<usize>> = vec![vec![]; pos.len()];
    for (f, t) in tris.iter().enumerate() { for v in t { around[*v as usize].push(f); } }
    for v in 0..around.len() {
        let fs = &around[v]; if fs.len() < 2 { continue; }
        let mut comp: HashMap<usize, usize> = HashMap::new(); let mut n = 0;
        for &start in fs { if comp.contains_key(&start) { continue; }
            let mut stack = vec![start]; comp.insert(start, n);
            while let Some(f) = stack.pop() { for &g in &link[f] { if fs.contains(&g) && !comp.contains_key(&g) { comp.insert(g, n); stack.push(g); } } }
            n += 1; }
        if n < 2 { continue; }
        let ids: Vec<u32> = (0..n).map(|c| if c == 0 { v as u32 } else { pos.push(pos[v]); nrm.push(nrm[v]); (pos.len() - 1) as u32 }).collect();
        for (&f, &c) in &comp { for x in tris[f].iter_mut() { if *x == v as u32 { *x = ids[c]; } } }
    }
}

// ---------- Humanoid ----------
/// Bones as (owning joint, start, end) in bind space; the extra end points cover head, hands and feet.
pub fn bones(rig: &Rig) -> Vec<(usize, Vec3, Vec3, f32)> {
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
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
pub fn humanoid_sdf(rig: &Rig) -> impl Fn(Vec3) -> f32 {
    let j: Vec<Vec3> = (0..rig.joints.len()).map(|i| rig.bind_world[i].w_axis.truncate()).collect();
    move |p: Vec3| {
        let (hip, chest, head) = (j[0], j[1], j[2]);
        // Sculpted torso: pelvis, waist, ribcage with pecs and shoulder blades.
        let mut t = ellipsoid(p, hip + Vec3::Y * 0.02, Vec3::new(0.175, 0.13, 0.12));
        t = smin(t, capsule(p, hip + Vec3::Y * 0.06, chest - Vec3::Y * 0.12, 0.125, 0.14), 0.07);
        t = smin(t, ellipsoid(p, chest - Vec3::Y * 0.1, Vec3::new(0.2, 0.17, 0.125)), 0.07);
        for s in [-1.0f32, 1.0] { t = smin(t, ellipsoid(p, chest + Vec3::new(0.08 * s, -0.11, -0.06), Vec3::new(0.085, 0.07, 0.06)), 0.04); }
        // Waistband where shirt meets trousers: a raised band of the torso itself, hard-unioned so the seam creases.
        let mut d = smin(t, (t - 0.010).max((p.y - (hip.y + WAIST_Y)).abs() - 0.022), 0.006);
        // Neck with a shirt collar ridge at its base, cranium, jaw and chin.
        let neck = capsule(p, chest - Vec3::Y * 0.02, head + Vec3::Y * 0.04, 0.062, 0.05);
        d = smin(d, neck, 0.07); // wider blend: neck flows into trapezius and jaw
        d = d.min((neck - 0.012).max((p.y - (chest.y + 0.05)).abs() - 0.016));
        let mut h = ellipsoid(p, head + Vec3::new(0.0, 0.12, 0.01), Vec3::new(0.1, 0.12, 0.115));
        h = smin(h, ellipsoid(p, head + Vec3::new(0.0, 0.05, -0.05), Vec3::new(0.075, 0.065, 0.07)), 0.04);
        h = smin(h, ellipsoid(p, head + Vec3::new(0.0, 0.025, -0.085), Vec3::new(0.035, 0.028, 0.03)), 0.02); // chin
        // Soft brow ridge and cheekbones; shallow sockets filled by real eye globes so no dark cavities form.
        h = smin(h, ellipsoid(p, head + Vec3::new(0.0, 0.156, -0.092), Vec3::new(0.07, 0.016, 0.022)), 0.025);
        for s in [-1.0f32, 1.0] { h = smin(h, ellipsoid(p, head + Vec3::new(0.05 * s, 0.095, -0.08), Vec3::new(0.03, 0.02, 0.025)), 0.03); } // cheekbones
        for s in [-1.0f32, 1.0] { h = smin(h, (p - eye_globe(head, s)).length() - EYE_R, 0.003); }
        for s in [-1.0f32, 1.0] { let e = eye_globe(head, s);
            h = smin(h, ellipsoid(p, e + Vec3::new(0.0, 0.011, -0.004), Vec3::new(0.026, 0.009, 0.019)).max(-(p.y - e.y - 0.009)), 0.004); // upper lid covers the top of the globe
            h = smin(h, ellipsoid(p, e + Vec3::new(0.0, -0.013, -0.002), Vec3::new(0.022, 0.006, 0.016)).max(p.y - e.y + 0.012), 0.004); // lower lid
            h = smax(h, -ellipsoid(p, e + Vec3::new(0.0, 0.024, -0.012), Vec3::new(0.022, 0.0035, 0.008)), 0.003); // soft lid crease
            h = smin(h, ellipsoid(p, head + Vec3::new(0.016 * s, 0.084, -0.11), Vec3::new(0.01, 0.009, 0.011)), 0.008); } // nostril wings
        h = smin(h, ellipsoid(p, head + Vec3::new(0.0, 0.11, -0.108), Vec3::new(0.014, 0.034, 0.02)), 0.015); // nose bridge
        h = smin(h, ellipsoid(p, head + Vec3::new(0.0, 0.088, -0.12), Vec3::new(0.018, 0.015, 0.017)), 0.012); // nose tip
        h = smin(h, ellipsoid(p, head + LIPS + Vec3::new(0.0, 0.006, 0.0), Vec3::new(0.026, 0.008, 0.016)), 0.01); // upper lip
        h = smin(h, ellipsoid(p, head + LIPS + Vec3::new(0.0, -0.007, 0.002), Vec3::new(0.024, 0.009, 0.016)), 0.01); // lower lip
        h = smax(h, -ellipsoid(p, head + LIPS + Vec3::new(0.0, 0.0, -0.02), Vec3::new(0.025, 0.0022, 0.014)), 0.002); // closed mouth line
        h = smax(h, -ellipsoid(p, head + LIPS + Vec3::new(0.0, 0.024, -0.021), Vec3::new(0.005, 0.01, 0.005)), 0.004); // philtrum
        for s in [-1.0f32, 1.0] { h = smin(h, ellipsoid(p, head + Vec3::new(0.1 * s, 0.11, 0.005), Vec3::new(0.018, 0.038, 0.026)), 0.014); } // ears
        let hair = hair_sdf(head, p);
        h = smin(h, hair, 0.01);
        d = smin(d, h, 0.055);
        // Arms: trapezius into deltoid, biceps taper to wrist, hand with thumb.
        for (sh, el, ha) in [(j[3], j[4], j[5]), (j[6], j[7], j[8])] {
            d = smin(d, capsule(p, chest + Vec3::new(0.0, 0.0, 0.01), sh, 0.08, 0.07), 0.06);
            d = smin(d, ellipsoid(p, sh + Vec3::new(0.0, -0.03, 0.0), Vec3::new(0.075, 0.085, 0.075)), 0.04);
            let upper = capsule(p, sh, el, 0.062, 0.045);
            d = smin(d, upper, 0.03);
            d = d.min((upper - 0.01).max((p - el).length() - 0.035)); // sleeve cuff
            // Forearm and hand blend only into the arm (tiny k) so they never web onto the hips.
            let arm = smin(capsule(p, el, ha, 0.045, 0.032), ellipsoid(p, ha - Vec3::Y * 0.07, Vec3::new(0.028, 0.075, 0.045)), 0.025);
            d = smin(d, arm, 0.008);
            d = smin(d, capsule(p, ha - Vec3::new(0.0, 0.03, 0.03), ha - Vec3::new(0.0, 0.08, 0.055), 0.014, 0.011), 0.012);
        }
        // Legs: glutes, thigh, calf muscle, ankle, shoe.
        for (hp, kn, ft) in [(j[9], j[10], j[11]), (j[12], j[13], j[14])] {
            d = smin(d, ellipsoid(p, hp + Vec3::new(0.0, -0.02, 0.05), Vec3::new(0.09, 0.1, 0.08)), 0.05);
            d = smin(d, capsule(p, hp, kn, 0.095, 0.06), 0.05);
            let shin = capsule(p, kn, ft, 0.058, 0.04);
            d = smin(d, shin, 0.03);
            d = d.min((shin - 0.01).max((p - (ft + Vec3::Y * 0.07)).length() - 0.03)); // trouser hem
            d = smin(d, ellipsoid(p, kn.lerp(ft, 0.3) + Vec3::Z * 0.02, Vec3::new(0.055, 0.1, 0.055)), 0.03);
            d = smin(d, capsule(p, ft + Vec3::new(0.0, -0.035, 0.04), ft + Vec3::new(0.0, -0.045, -0.16), 0.045, 0.05), 0.03);
        }
        // Back strap (secondary spring joint).
        smin(d, capsule(p, j[15], j[16], 0.04, 0.028), 0.02)
    }
}
/// 6 mm cells: fine enough for lids, lips and hair locks while the mesh stays under 65,535 vertices.
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
pub const HUMANOID_STEP: f32 = 0.006;
/// Half-thickness of a wing membrane at its root: thin, but above two creature cells so surface nets stays 2-manifold.
pub const WING_MEMBRANE: f32 = 0.024;
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
pub const WAIST_Y: f32 = 0.08;
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
const EYE: Vec3 = Vec3::new(0.0, 0.125, -0.098); const EYE_X: f32 = 0.038;
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
const LIPS: Vec3 = Vec3::new(0.0, 0.048, -0.112);
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
const EYE_R: f32 = 0.021;
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
fn eye_globe(head: Vec3, s: f32) -> Vec3 { head + EYE + Vec3::new(EYE_X * s, 0.0, 0.01) }
/// Hair volume: a full crown shell, a swept fringe and side locks, with shallow strand grooves; cut by the hairline at the face.
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
fn hair_sdf(head: Vec3, p: Vec3) -> f32 {
    let q = p - head;
    let mut d = ellipsoid(p, head + Vec3::new(0.0, 0.14, 0.02), Vec3::new(0.118, 0.13, 0.13)).max(hairline(head, p));
    d = smin(d, ellipsoid(p, head + Vec3::new(0.025, 0.205, -0.06), Vec3::new(0.085, 0.03, 0.055)), 0.03); // swept fringe
    for s in [-1.0f32, 1.0] { d = smin(d, ellipsoid(p, head + Vec3::new(0.1 * s, 0.16, 0.02), Vec3::new(0.03, 0.06, 0.07)), 0.03); } // side volume
    d + (q.x * 70.0 + q.z * 25.0).sin().abs() * 0.0035 // strand grooves running front to back
}
/// Positive in front of / below the hairline: the hair shell keeps only the crown and the back of the head.
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
fn hairline(head: Vec3, p: Vec3) -> f32 { (head.y + 0.17 - (p.z - head.z) * 0.9) - p.y }
/// Body region for the shader's material split: -1 hair/brows, 0 skin, 1 shirt, 2 trousers, 3 shoes/belt.
/// Region codes interpolate across triangles, so hair sits at -1 (next to skin) and never shows a shirt-coloured rim.
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
pub const HAIR: f32 = -1.0;
/// Facial paint carried in uv.y, blended smoothly over skin: 1 lips, -1 eyes.
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
pub fn face_mark(rig: &Rig, p: Vec3) -> f32 {
    let q = p - rig.bind_world[2].w_axis.truncate();
    for s in [-1.0f32, 1.0] { let e = eye_globe(Vec3::ZERO, s);
        if (q - e).length() < EYE_R + 0.002 && q.z < e.z - 0.006 {
            let r = Vec2Len(q.x - e.x, q.y - e.y); return if r < 0.009 { -1.0 } else { -0.4 }; } } // iris/pupil, then sclera
    if (q - LIPS).length() < 0.026 && q.z < LIPS.z + 0.01 { return 0.6; }
    0.0
}
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
pub fn body_region(rig: &Rig, p: Vec3, owner: usize) -> i32 {
    let j = |i: usize| rig.bind_world[i].w_axis.truncate();
    let head = j(2);
    if p.distance(head) < 0.3 && p.y > head.y - 0.02 {
        let q = p - head;
        for s in [-1.0f32, 1.0] { if (q - Vec3::new(0.04 * s, 0.163, -0.1)).abs().cmplt(Vec3::new(0.026, 0.006, 0.03)).all() { return HAIR as i32; } } // thin brows
        if hair_sdf(head, p) < HUMANOID_STEP * 0.7 { return HAIR as i32; }
    }
    if matches!(owner, 0 | 1) && (p.y - (j(0).y + WAIST_Y)).abs() < 0.024 { return 3; }
    // Hands hang beside the thighs: whatever bone is nearest, anything on the forearm or hand is skin.
    if on_forearm(rig, p).is_some() { return 0; }
    match owner {
        2 | 4 | 5 | 7 | 8 => 0,
        11 | 14 => 3,
        9 | 10 | 12 | 13 => 2,
        0 => if p.y > j(0).y + WAIST_Y { 1 } else { 2 },
        1 => if p.y > j(2).y - 0.03 { 0 } else { 1 },
        _ => 1,
    }
}
/// Which arm chain (shoulder, elbow, wrist joints) a point on a forearm or hand belongs to, if any.
fn on_forearm(rig: &Rig, p: Vec3) -> Option<[usize; 3]> {
    let j = |i: usize| rig.bind_world[i].w_axis.truncate();
    [[3, 4, 5], [6, 7, 8]].into_iter().find(|c| { let (el, ha) = (j(c[1]), j(c[2])); seg(p, el, ha).1 < 0.05 || seg(p, ha, ha - Vec3::Y * 0.15).1 < 0.05 })
}
/// Two nearest bones by thickness-relative distance, inverse^6 blended: smooth deformation across every joint.
/// Forearms and hands only ever take weight from their own arm chain, even where they hang against the thighs.
pub fn bone_weights(rig: &Rig, bs: &[(usize, Vec3, Vec3, f32)], p: Vec3) -> ([u32; 4], [f32; 4]) {
    let arm = on_forearm(rig, p);
    let mut best: Vec<(usize, f32)> = bs.iter().filter(|b| arm.map_or(true, |c| c.contains(&b.0))).map(|(o, a, b, r)| (*o, seg(p, *a, *b).1 / r)).collect();
    best.sort_by(|a, b| a.1.total_cmp(&b.1));
    let w0 = 1.0 / (best[0].1 + 0.05).powi(6);
    // The second influence must be a direct parent or child of the first: a hand hanging by the hip never takes hip weight.
    let linked = |a: usize, b: usize| rig.joints[a].parent == Some(b) || rig.joints[b].parent == Some(a);
    let second = best.iter().find(|b| b.0 != best[0].0 && linked(b.0, best[0].0)).copied()
        .unwrap_or_else(|| best.iter().find(|b| b.0 != best[0].0).copied().unwrap());
    let w1 = 1.0 / (second.1 + 0.05).powi(6);
    let w1n = w1 / (w0 + w1);
    ([best[0].0 as u32, second.0 as u32, 0, 0], [1.0 - w1n, w1n, 0.0, 0.0])
}
pub fn humanoid() -> (Vec<Vertex>, Vec<u32>) {
    let (a, _) = crate::character::generate_params(&crate::character::CharacterParams::selected());
    (a.vertices, a.indices)
}
#[cfg(test)]
fn legacy_humanoid() -> (Vec<Vertex>, Vec<u32>) { extract_humanoid(false) }
#[cfg_attr(not(test), allow(dead_code))] // legacy single-surface humanoid, kept as a test asset
pub fn extract_humanoid(body_only: bool) -> (Vec<Vertex>, Vec<u32>) { extract_humanoid_at(body_only, HUMANOID_STEP) }
/// `step` is the surface-nets cell size in metres: larger is coarser and much faster (cost grows with 1/step³).
pub fn extract_humanoid_at(body_only: bool, step: f32) -> (Vec<Vertex>, Vec<u32>) {
    let rig = Rig::humanoid(); let f = humanoid_sdf(&rig);
    let cap_y = crate::character::head_origin(&rig).y - 0.06;
    let f = |p: Vec3| if body_only {
        // Only replace the central neck/head: a global clip also sheared the tops off both shoulders.
        let neck_limit = if p.y > cap_y-0.05 && p.x.abs()<0.12 { p.x.hypot(p.z)-(0.051+(cap_y-p.y).max(0.0)*0.35).min(0.075) } else { -1.0 };
        let central_cap = (p.y-cap_y).min(0.13-p.x.abs());
        f(p).max(central_cap).max(p.y-cap_y-0.08).max(neck_limit)
    } else { f(p) };
    let (pos, nrm, tris) = surface_nets(&f, Vec3::new(-0.6, -0.12, -0.35), Vec3::new(0.6, 1.95, 0.35), step);
    let bs = bones(&rig);
    let verts = pos.iter().zip(&nrm).map(|(p, n)| {
        let mut v = vert(*p, *n, [0.0, 0.0]);
        let (j, w) = bone_weights(&rig, &bs, *p); v.joints = j; v.weights = w;
        v.uv[0] = body_region(&rig, *p, j[0] as usize) as f32; v.uv[1] = face_mark(&rig, *p);
        if body_only && p.y > rig.bind_world[1].w_axis.y + 0.045 && p.x.abs() < 0.085 { v.uv = [0.0,0.0]; }
        if body_only && (p.y-rig.bind_world[1].w_axis.y-0.05).abs()<0.018 && p.x.abs()<0.10 { v.uv=[1.0,0.0]; }
        v
    }).collect::<Vec<_>>();
    (verts, tris.into_iter().flatten().collect())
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
pub(crate) fn pack(pos: &[Vec3], nrm: &[Vec3], tris: &[[u32; 3]]) -> (Vec<Vertex>, Vec<u32>) {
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
        smin(d, ellipsoid(p, Vec3::new(0.05, 0.8, -0.03), Vec3::new(0.38, 0.2, 0.38)), 0.12)
    };
    // The SDF stays smooth (no ambiguous cells, so no pinched edges); leafy lumps are displaced along the normal afterwards.
    let (mut p, n, t) = surface_nets(&f, Vec3::new(-1.05, 0.1, -1.05), Vec3::new(1.05, 1.2, 1.05), 0.04);
    for (v, n) in p.iter_mut().zip(&n) { *v += *n * (noise(v.x * 9.0 + v.y * 4.0, v.z * 9.0 - v.y * 3.0, 77) - 0.5) * 0.06; }
    let n = smooth_normals(&p, &t); pack(&p, &n, &t)
}

/// Fern rosette in plant space (base y≈0, radius ≤0.8, height ≤0.5): a ring of arching, serrated, pointed fronds, watertight.
pub fn fern() -> (Vec<Vertex>, Vec<u32>) { fern_with(0.035, 0.04) }
pub fn fern_with(step: f32, floor: f32) -> (Vec<Vertex>, Vec<u32>) {
    const FRONDS: usize = 11;
    let f = |p: Vec3| {
        let mut d = ellipsoid(p, Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.07, 0.07, 0.07));
        for k in 0..FRONDS { let a = k as f32 * 2.399 + 0.2; // golden-angle spacing
            let (c, s) = (a.cos(), a.sin());
            let q = Vec3::new(p.x * c + p.z * s, p.y, -p.x * s + p.z * c);
            let len = 0.5 + 0.25 * (((k * 7) % 5) as f32 / 4.0);
            let lift = 0.14 + 0.1 * (((k * 3) % 4) as f32 / 3.0);
            let t = ((q.x - 0.04) / len).clamp(0.0, 1.0);
            let y = q.y - (lift + len * (0.6 * t - 0.55 * t * t)); // rises then arches over under its own weight
            let leaflets = 0.55 + 0.45 * (q.x * 44.0).sin().abs(); // serrated outline
            let w = 0.11 * (1.0 - t).powf(0.8) * leaflets + floor;
            let (dz, dy) = (q.z.abs() - w, y.abs() - 0.034);
            let blade = Vec3::new(dz, dy, 0.0).truncate().max(glam::Vec2::ZERO).length() + dz.max(dy).min(0.0);
            let cut = (0.03 - q.x).max(q.x - 0.04 - len); // blade runs from the hub to its tip
            d = smin(d, blade.max(cut), 0.03); }
        d
    };
    let (mut p, n, t) = surface_nets(&f, Vec3::new(-0.9, -0.05, -0.9), Vec3::new(0.9, 0.7, 0.9), step);
    for (v, n) in p.iter_mut().zip(&n) { *v += *n * (noise(v.x * 13.0, v.z * 13.0 + v.y * 5.0, 91) - 0.5) * 0.01; }
    let n = smooth_normals(&p, &t); pack(&p, &n, &t)
}
/// Fallen log along X in plant space (length ≈1.9, radius ≈0.18, base y≈0): rough ridged bark, a splintered broken end, a branch stub; watertight.
pub fn log() -> (Vec<Vertex>, Vec<u32>) {
    let f = |p: Vec3| {
        let wob = (p.x * 3.1).sin() * 0.015;
        let ang = (p.y - 0.18).atan2(p.z);
        let r = 0.19 - 0.04 * ((p.x + 0.85) / 1.7).clamp(0.0, 1.0);
        let bark = (ang * 9.0 + p.x * 1.7 + (p.x * 5.0).sin() * 0.8).sin() * 0.016 + (ang * 23.0 - p.x * 3.0).sin() * 0.006;
        let mut d = capsule(p, Vec3::new(-0.85, 0.17 + wob, 0.0), Vec3::new(0.85, 0.19 - wob, 0.02), r, r - 0.02) + bark;
        // splintered, jagged break at the thick end
        d = d.max(-p.x - 0.82 + ((ang * 5.0).sin() * 0.05 + noise(p.y * 9.0, p.z * 9.0, 7) * 0.06));
        smin(d, capsule(p, Vec3::new(0.2, 0.2, 0.0), Vec3::new(0.38, 0.44, 0.13), 0.07, 0.04), 0.06)
    };
    let (mut p, n, t) = surface_nets(&f, Vec3::new(-1.2, -0.1, -0.45), Vec3::new(1.2, 0.7, 0.45), 0.04);
    let _ = n; let n2 = smooth_normals(&p, &t);
    for (v, n) in p.iter_mut().zip(&n2) { *v += *n * (noise(v.x * 14.0, v.z * 14.0 + v.y * 6.0, 55) - 0.5) * 0.012; }
    let n = smooth_normals(&p, &t); pack(&p, &n, &t)
}

/// Trunk in the same unit space as the old lathe (x/z unit = 0.22 m, y unit = 2.2 m): flared root, taper, forked limbs reaching into the crown. Watertight.
pub fn tree_trunk() -> (Vec<Vertex>, Vec<u32>) {
    const K: Vec3 = Vec3::new(0.22, 2.2, 0.22);
    let f = |p: Vec3| {
        let y = p.y.max(0.0);
        let r = 0.17 + 0.07 * (1.0 - (y / 2.2).min(1.0)) + 0.17 * (-y * 4.5).exp(); // buttress flare at the root
        let lean = Vec3::new((y * 1.3).sin() * 0.04, 0.0, (y * 0.9).cos() * 0.03 - 0.03);
        let q = p - lean;
        let mut d = (q.x * q.x + q.z * q.z).sqrt() - r - ((q.z.atan2(q.x) * 5.0).sin() * 0.012) * (1.0 - (y / 1.2).min(1.0)); // bark fluting low down
        d = d.max(-p.y - 0.0517).max(p.y - 2.2483);
        for (k, (a, h, reach, up)) in [(0.4f32, 1.45f32, 0.75f32, 1.2f32), (2.5, 1.7, 0.7, 1.1), (4.4, 1.9, 0.55, 1.0), (5.5, 2.0, 0.4, 0.9)].into_iter().enumerate() {
            let base = Vec3::new(lean.x, h, lean.z); let tip = base + Vec3::new(a.cos() * reach, up, a.sin() * reach);
            let mid = base.lerp(tip, 0.5) + Vec3::new(0.0, 0.1 + 0.05 * k as f32, 0.0);
            d = smin(d, capsule(p, base, mid, 0.11 - 0.008 * k as f32, 0.085), 0.1);
            d = smin(d, capsule(p, mid, tip, 0.085, 0.065), 0.06);
        }
        d
    };
    let (mut p, _, t) = surface_nets(&f, Vec3::new(-1.1, -0.1, -1.1), Vec3::new(1.1, 3.5, 1.1), 0.045);
    for v in &mut p { *v /= K; }
    let n = smooth_normals(&p, &t); pack(&p, &n, &t)
}
/// Broadleaf crown in the old canopy space (x/z unit = 1.6 m, y unit = 3.6 m, base y≈0.25): many overlapping leaf clumps with a knobbly outline. Watertight.
pub fn tree_crown() -> (Vec<Vertex>, Vec<u32>) {
    const K: Vec3 = Vec3::new(1.6, 3.6, 1.6);
    let f = |p: Vec3| {
        let mut d = ellipsoid(p, Vec3::new(0.0, 2.1, 0.0), Vec3::new(1.15, 0.85, 1.15));
        for k in 0..9 { let a = k as f32 * 2.399 + 0.5; let rad = 0.75 + 0.45 * (((k * 5) % 7) as f32 / 6.0); let h = 1.35 + 1.55 * (((k * 3) % 8) as f32 / 7.0);
            let sz = 0.55 + 0.3 * (((k * 11) % 5) as f32 / 4.0);
            d = smin(d, ellipsoid(p, Vec3::new(a.cos() * rad, h, a.sin() * rad), Vec3::new(sz, sz * 0.8, sz)), 0.22); }
        d = smin(d, ellipsoid(p, Vec3::new(0.1, 3.05, -0.05), Vec3::new(0.7, 0.5, 0.7)), 0.25);
        // leaf-clump knobs and a ragged underside
        d + (noise(p.x * 3.4 + p.y * 1.7, p.z * 3.4 - p.y * 1.1, 77) - 0.5) * 0.3 + (noise(p.x * 5.5, p.z * 5.5 + p.y * 3.0, 78) - 0.5) * 0.1
    };
    let (mut p, _, t) = surface_nets(&f, Vec3::new(-2.5, 0.3, -2.5), Vec3::new(2.5, 3.9, 2.5), 0.11);
    for v in &mut p { *v /= K; }
    let n = smooth_normals(&p, &t); pack(&p, &n, &t)
}

// ---------- Generators beyond the humanoid ----------
pub const CREATURE_MESH: u32 = 10; pub const VEHICLE_MESH: u32 = 11; pub const WHEEL_MESH: u32 = 12; pub const ARCH_MESH: u32 = 13; pub const GLASS_MESH: u32 = 14; pub const MYTHIC_MESH: u32 = 15; pub const INTERIOR_MESH: u32 = 16;
/// Seeded creature parameters: everything about the body plan comes from the seed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CreatureSpec { pub length: f32, pub girth: f32, pub leg: f32, pub legs: u32, pub neck: f32, pub tail: f32, pub horns: bool, pub ears: f32,
    pub wings: f32, pub fin: f32, pub antlers: bool, pub eyes: u32 }
pub fn creature_spec(seed: u32) -> CreatureSpec {
    let r = |k: u32| noise(k as f32 * 1.37 + 0.2, seed as f32 * 0.71 + 0.4, seed.wrapping_mul(31) + k);
    CreatureSpec { length: 0.45 + r(1) * 0.35, girth: 0.16 + r(2) * 0.1, leg: 0.28 + r(3) * 0.3, legs: if r(4) > 0.72 { 6 } else { 4 },
        neck: 0.12 + r(5) * 0.3, tail: r(6) * 0.5, horns: r(7) > 0.5, ears: 0.03 + r(8) * 0.06,
        wings: if r(9) > 0.6 { 0.35 + r(10) * 0.3 } else { 0.0 }, fin: if r(11) > 0.55 { 0.06 + r(12) * 0.08 } else { 0.0 },
        antlers: r(7) <= 0.5 && r(13) > 0.45, eyes: if r(14) > 0.7 { 4 } else { 2 } }
}
/// First seed whose body plan is mythic: winged plus a fin, antlers or extra eyes.
pub fn mythic_seed() -> u32 {
    (0..10_000).find(|&s| { let c = creature_spec(s); c.wings > 0.0 && (c.fin > 0.0 || c.antlers || c.eyes == 4) }).unwrap_or(0)
}
/// Creature facing -Z, feet on y=0: torso, chest, N legs with hooves, neck, head with snout, ears, optional horns, tail.
pub fn creature_sdf(c: CreatureSpec) -> impl Fn(Vec3) -> f32 {
    move |p: Vec3| {
        let y = c.leg + c.girth * 0.6; let (back, front) = (Vec3::new(0.0, y, c.length * 0.5), Vec3::new(0.0, y + 0.03, -c.length * 0.5));
        let mut d = capsule(p, back, front, c.girth * 0.95, c.girth);
        d = smin(d, ellipsoid(p, front + Vec3::new(0.0, 0.02, 0.05), Vec3::new(c.girth * 1.05, c.girth * 1.1, c.girth * 1.1)), 0.06);
        let pairs = c.legs / 2;
        for k in 0..pairs { let z = back.z + (front.z - back.z + 0.04) * k as f32 / (pairs - 1).max(1) as f32;
            for s in [-1.0f32, 1.0] { let hip = Vec3::new(c.girth * 0.6 * s, y - c.girth * 0.3, z); let knee = Vec3::new(c.girth * 0.65 * s, c.leg * 0.5, z - 0.03 * s.abs());
                let foot = Vec3::new(c.girth * 0.65 * s, 0.04, z);
                d = smin(d, capsule(p, hip, knee, c.girth * 0.38, c.girth * 0.2), 0.05);
                d = smin(d, capsule(p, knee, foot, c.girth * 0.2, c.girth * 0.16), 0.03);
                d = smin(d, round_box(p, foot + Vec3::new(0.0, -0.01, -0.01), Vec3::new(c.girth * 0.2, 0.035, c.girth * 0.25), 0.02), 0.02); } }
        let head = front + Vec3::new(0.0, c.neck + 0.05, -0.08 - c.neck * 0.4);
        d = smin(d, capsule(p, front, head, c.girth * 0.55, c.girth * 0.38), 0.06);
        d = smin(d, ellipsoid(p, head, Vec3::new(0.09, 0.085, 0.11)), 0.04);
        d = smin(d, capsule(p, head + Vec3::new(0.0, -0.02, -0.05), head + Vec3::new(0.0, -0.035, -0.17), 0.06, 0.045), 0.03); // snout
        for s in [-1.0f32, 1.0] {
            for row in 0..(c.eyes / 2) { let e = head + Vec3::new((0.05 - row as f32 * 0.012) * s, 0.03 + row as f32 * 0.045, -0.085 + row as f32 * 0.012);
                d = smax(d, -((p - e).length() - 0.018), 0.01); // eye socket
                d = smin(d, (p - (e + Vec3::Z * 0.007)).length() - 0.014, 0.004); }
            d = smin(d, ellipsoid(p, head + Vec3::new(0.065 * s, 0.08 + c.ears * 0.5, 0.03), Vec3::new(0.02, c.ears + 0.02, 0.03)), 0.02);
            if c.horns { d = smin(d, capsule(p, head + Vec3::new(0.04 * s, 0.07, -0.01), head + Vec3::new(0.11 * s, 0.2, 0.06), 0.022, 0.006), 0.015); }
            if c.antlers { // branched beam with two tines
                let (a, b) = (head + Vec3::new(0.04 * s, 0.07, 0.0), head + Vec3::new(0.13 * s, 0.3, 0.07));
                d = smin(d, capsule(p, a, b, 0.018, 0.01), 0.012);
                for t in [0.4f32, 0.7] { let m = a.lerp(b, t); d = smin(d, capsule(p, m, m + Vec3::new(0.02 * s, 0.08, -0.06), 0.012, 0.008), 0.01); } }
            if c.wings > 0.0 { // bony leading edge with a thick membrane swept back from the shoulders
                let sh = front.lerp(back, 0.25) + Vec3::new(c.girth * 0.5 * s, c.girth * 0.6, 0.0);
                let tip = sh + Vec3::new(c.wings * s, c.wings * 0.45, c.wings * 0.35);
                d = smin(d, capsule(p, sh, tip, 0.03, 0.012), 0.03);
                // Thin cambered membrane: a flattened sheet bent downward toward the tip and trailing edge, tapering in thickness.
                let mid = sh.lerp(tip, 0.5) + Vec3::new(0.0, -0.03, c.wings * 0.22);
                let u = ((p.x - mid.x) / (c.wings * 0.5)).clamp(-1.2, 1.2); let w = ((p.z - mid.z) / (c.wings * 0.3)).clamp(-1.2, 1.2);
                let bent = p + Vec3::Y * (c.wings * 0.07 * (u * u + w * 0.6 * w.max(0.0)));
                let th = WING_MEMBRANE * (1.0 - 0.2 * w.max(0.0));
                d = smin(d, ellipsoid(bent, mid, Vec3::new(c.wings * 0.5, th, c.wings * 0.3)), 0.02);
                // Rib struts fanning from the wrist of the leading edge to the trailing edge.
                let wrist = sh.lerp(tip, 0.55);
                for k in 0..3 { let f = k as f32 / 2.0; let end = mid + Vec3::new(c.wings * (0.45 * f - 0.2) * s, -0.04, c.wings * 0.27);
                    d = smin(d, capsule(p, wrist, end, 0.014, 0.012), 0.012); } } }
        if c.fin > 0.0 { d = smin(d, ellipsoid(p, back.lerp(front, 0.5) + Vec3::Y * (c.girth * 0.8), Vec3::new(0.03, c.fin + c.girth * 0.3, c.length * 0.3)), 0.03); }
        if c.tail > 0.05 { d = smin(d, capsule(p, back, back + Vec3::new(0.0, 0.05, c.tail).normalize() * c.tail, c.girth * 0.3, 0.02), 0.04); }
        d
    }
}
pub fn creature(seed: u32) -> (Vec<Vertex>, Vec<u32>) {
    let c = creature_spec(seed); let f = creature_sdf(c);
    let ext = c.length * 0.5 + c.tail + 0.45;
    let wx = 0.5 + c.wings; let top = c.leg + c.girth * 2.0 + c.neck + 0.45 + c.wings * 0.5 + c.fin;
    let (p, n, t) = surface_nets(&f, Vec3::new(-wx, -0.05, -ext - 0.2), Vec3::new(wx, top, ext + c.wings * 0.4), 0.016);
    pack(&p, &n, &t)
}
/// Car body facing -Z: rounded chassis with wheel arches cut out, cabin, bumpers and headlight bulges.
pub fn vehicle_body() -> (Vec<Vertex>, Vec<u32>) {
    let f = |p: Vec3| {
        let mut d = round_box(p, Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.85, 0.22, 2.0), 0.12);
        d = smin(d, round_box(p, Vec3::new(0.0, 0.86, 0.25), Vec3::new(0.72, 0.2, 0.95), 0.16), 0.08); // cabin
        // Hollow cabin: an inner cavity plus window openings between A, B and C pillars so the glass shows the interior.
        d = smax(d, -round_box(p, Vec3::new(0.0, 0.84, 0.25), Vec3::new(0.64, 0.16, 0.86), 0.08), 0.02);
        let window = ((p.y - 0.94).abs() - 0.075).max((p.z - 0.25).abs() - 0.74).max(-((p.z - 0.3).abs() - 0.05));
        d = smax(d, -window, 0.015);
        for z in [-1.25f32, 1.3] { for s in [-1.0f32, 1.0] { let q = p - Vec3::new(0.85 * s, 0.36, z);
            d = smax(d, -(Vec2Len(q.y, q.z) - 0.44).max(0.55 - p.x * s), 0.03); } } // wheel arches
        for z in [-2.0f32, 2.0] { d = smin(d, round_box(p, Vec3::new(0.0, 0.38, z), Vec3::new(0.86, 0.08, 0.07), 0.05), 0.03); } // bumpers
        for s in [-1.0f32, 1.0] { d = smin(d, ellipsoid(p, Vec3::new(0.58 * s, 0.56, -2.0), Vec3::new(0.16, 0.07, 0.05)), 0.03); } // headlights
        d
    };
    let (p, n, t) = surface_nets(&f, Vec3::new(-1.1, 0.0, -2.3), Vec3::new(1.1, 1.3, 2.3), 0.03); pack(&p, &n, &t)
}
/// Tinted window band wrapped around the car cabin, sitting just proud of the bodywork.
pub fn vehicle_glass() -> (Vec<Vertex>, Vec<u32>) {
    let f = |p: Vec3| smax(round_box(p, Vec3::new(0.0, 0.86, 0.25), Vec3::new(0.74, 0.22, 0.97), 0.17), (p.y - 0.95).abs() - 0.1, 0.02);
    let (p, n, t) = surface_nets(&f, Vec3::new(-0.95, 0.7, -0.85), Vec3::new(0.95, 1.15, 1.35), 0.015); pack(&p, &n, &t)
}
/// Cabin interior in car space: two front seats, a dashboard and a steering wheel on its column (driver on -X).
pub fn vehicle_interior() -> (Vec<Vertex>, Vec<u32>) {
    let f = |p: Vec3| {
        let mut d = round_box(p, Vec3::new(0.0, 0.8, -0.52), Vec3::new(0.6, 0.07, 0.1), 0.04); // dashboard
        for s in [-1.0f32, 1.0] {
            d = d.min(round_box(p, Vec3::new(0.32 * s, 0.76, 0.3), Vec3::new(0.18, 0.05, 0.18), 0.04)); // seat cushion
            d = d.min(round_box(p, Vec3::new(0.32 * s, 0.87, 0.5), Vec3::new(0.17, 0.1, 0.045), 0.04)); } // seat back
        d = d.min(round_box(p, Vec3::new(0.0, 0.76, 0.95), Vec3::new(0.5, 0.05, 0.14), 0.04)); // rear bench
        let c = Vec3::new(-0.32, 0.9, -0.33); let q = p - c; let (cy, sy) = (0.45f32.cos(), 0.45f32.sin());
        let q = Vec3::new(q.x, q.y * cy - q.z * sy, q.y * sy + q.z * cy); // wheel tilted back toward the driver
        d = d.min(Vec2Len(Vec2Len(q.x, q.y) - 0.12, q.z) - 0.018);
        smin(d, capsule(p, c + Vec3::new(0.0, -0.02, -0.04), Vec3::new(-0.32, 0.84, -0.46), 0.022, 0.025), 0.02)
    };
    let (p, n, t) = surface_nets(&f, Vec3::new(-0.8, 0.6, -0.75), Vec3::new(0.8, 1.15, 1.2), 0.012); pack(&p, &n, &t)
}
#[allow(non_snake_case)] fn Vec2Len(a: f32, b: f32) -> f32 { (a * a + b * b).sqrt() }
/// Tyre with tread ribs and a recessed hub, axle along X, radius 0.36.
pub fn wheel() -> (Vec<Vertex>, Vec<u32>) {
    let f = |p: Vec3| {
        let r = Vec2Len(p.y, p.z); let a = p.z.atan2(p.y);
        let tread = (a * 12.0).sin() * 0.008;
        let q = (r - 0.36 + 0.05 - tread, p.x.abs() - 0.13 + 0.05);
        let d = Vec2Len(q.0.max(0.0), q.1.max(0.0)) + q.0.max(q.1).min(0.0) - 0.05;
        smax(d, -(r - 0.2).max(0.09 - p.x.abs()), 0.01) // recessed hub

    };
    let (p, n, t) = surface_nets(&f, Vec3::new(-0.25, -0.45, -0.45), Vec3::new(0.25, 0.45, 0.45), 0.012); pack(&p, &n, &t)
}
/// Modular stone archway: two pillars with plinths and capitals, a keystoned lintel.
pub fn arch() -> (Vec<Vertex>, Vec<u32>) {
    let f = |p: Vec3| {
        let mut d = f32::MAX;
        for s in [-1.0f32, 1.0] {
            d = d.min(round_box(p, Vec3::new(0.7 * s, 0.1, 0.0), Vec3::new(0.24, 0.1, 0.24), 0.03));
            d = d.min(round_box(p, Vec3::new(0.7 * s, 0.95, 0.0), Vec3::new(0.17, 0.8, 0.17), 0.04));
            d = d.min(round_box(p, Vec3::new(0.7 * s, 1.8, 0.0), Vec3::new(0.23, 0.07, 0.23), 0.03)); }
        d = d.min(round_box(p, Vec3::new(0.0, 2.02, 0.0), Vec3::new(1.0, 0.15, 0.2), 0.04));
        d.min(round_box(p, Vec3::new(0.0, 2.05, -0.02), Vec3::new(0.12, 0.2, 0.2), 0.03))
    };
    let (p, n, t) = surface_nets(&f, Vec3::new(-1.15, -0.05, -0.35), Vec3::new(1.15, 2.4, 0.35), 0.025); pack(&p, &n, &t)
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
    fn legacy_body_is_one_watertight_surface_with_unit_normals() {
        let (v, i) = legacy_humanoid(); let t = tris_u32(&i);
        assert!(v.len() > 8000, "high-res: {}", v.len()); assert_watertight(&t);
        assert!(v.iter().all(|v| (Vec3::from(v.normal).length() - 1.0).abs() < 1e-3));
        assert!(outward(&v, &t) > 0.999);
        // One connected component: no floating parts or seams anywhere (shoulders, neck, hips, knees).
        let mut parent: Vec<u32> = (0..v.len() as u32).collect();
        fn find(p: &mut Vec<u32>, x: u32) -> u32 { let mut x = x; while p[x as usize] != x { p[x as usize] = p[p[x as usize] as usize]; x = p[x as usize]; } x }
        for tr in &t { for k in 1..3 { let (a, b) = (find(&mut parent, tr[0]), find(&mut parent, tr[k])); parent[a as usize] = b; } }
        let root = find(&mut parent, 0); let stray: Vec<[f32; 3]> = (0..v.len() as u32).filter(|&x| find(&mut parent, x) != root).take(5).map(|x| v[x as usize].pos).collect();
        assert!(stray.is_empty(), "single connected body; stray parts at {stray:?}");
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
        let p = crate::character::CharacterParams::selected(); let rig = Rig::humanoid_for(&p);
        let (a, _) = crate::character::generate_params(&p); let b = a.part_named("body").unwrap();
        let v = &a.vertices[b.first_vertex as usize..(b.first_vertex + b.vertex_count) as usize];
        let hand = rig.bind_world[5].w_axis.truncate();
        for x in v {
            let p = Vec3::from(x.pos);
            if p.distance(hand) < 0.06 { assert_eq!(x.uv[0], 0.0, "hands are skin"); assert!(!x.joints[..2].contains(&0) || x.weights[x.joints.iter().position(|j| *j == 0).unwrap()] < 0.01, "hand takes no pelvis weight"); }
        }
        let count = |r: f32| a.vertices.iter().filter(|x| x.uv[0] == r).count();
        for r in [0, 1, 3] { assert!(count(r as f32) > 100, "region {r} present"); }
    }
    #[test]
    fn humanoid_weights_blend_and_follow_bones() {
        let (v, _) = humanoid();
        for p in &v { assert!((p.weights.iter().sum::<f32>() - 1.0).abs() < 1e-5); assert!(p.joints.iter().all(|j| (*j as usize) < crate::character::JOINT_COUNT)); }
        assert!(v.iter().any(|p| p.weights[0] > 0.3 && p.weights[1] > 0.3), "joints blend smoothly");
        let (a, _) = crate::character::generate_params(&crate::character::CharacterParams::selected()); let b = a.part_named("body").unwrap();
        let body = &a.vertices[b.first_vertex as usize..(b.first_vertex + b.vertex_count) as usize];
        let thigh = body.iter().find(|p| p.pos[1] > 0.6 && p.pos[1] < 0.75 && p.pos[0] < -0.08).unwrap();
        assert!(thigh.joints[0] == 9, "left thigh follows the left hip joint");
        assert!(v.iter().all(|v| v.pos[1] > -0.1 && v.pos[1] < 2.1 && v.pos[0].abs() <= 1.05));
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
        assert_watertight(&t); assert!(outward(&v, &t) > 0.999);
        assert!(v.iter().all(|v| v.pos[1] > 0.1 && v.pos[1] < 1.1 && v.pos[0].abs() <= 1.05));
    }

    #[test]
    fn tree_parts_are_watertight_and_sized() {
        let (v, i) = tree_trunk(); assert_watertight(&tris_u32(&i)); assert!(v.iter().any(|x| x.pos[1] > 1.3), "limbs reach into the crown");
        let (v, i) = tree_crown(); assert_watertight(&tris_u32(&i)); assert!(v.len() > 3000);
        assert!(v.iter().all(|x| x.pos[0].abs() < 1.6 && x.pos[1] > 0.05 && x.pos[1] < 1.1), "crown stays in canopy space");
    }
    #[test]
    fn fern_and_log_are_watertight() {
        for (name, (v, i)) in [("fern", fern()), ("log", log())] { assert!(v.len() > 100, "{name}"); eprintln!("checking {name}"); assert_watertight(&tris_u32(&i)); }
    }
    #[test]
    fn fern_and_log_sit_on_ground_in_bounds() {
        let (v, _) = fern(); assert!(v.iter().all(|x| x.pos[1] > -0.1 && x.pos[1] < 0.7 && x.pos[0].abs() < 0.9));
        let (v, _) = log(); assert!(v.iter().all(|x| x.pos[1] > -0.1 && x.pos[1] < 0.7 && x.pos[0].abs() < 1.2));
    }
    #[test]
    fn canopy_has_no_pinched_edges() { let (_, i) = canopy(); assert_watertight(&tris_u32(&i)); }
    #[test]
    fn face_and_garment_regions_are_present() {
        let (v, _) = humanoid();
        let count = |r: f32| v.iter().filter(|x| x.uv[0] == r).count();
        let mark = |m: f32| v.iter().filter(|x| x.uv[1] == m).count();
        assert!(count(3.0) > 20 && count(HAIR) > 200, "belt/shoes {} hair {}", count(3.0), count(HAIR));
        assert!(mark(-1.0) > 8 && mark(-0.4) > 20 && mark(crate::character::PAINTED) > 1000, "iris {} sclera {} painted {}", mark(-1.0), mark(-0.4), mark(crate::character::PAINTED));
        let rig = Rig::humanoid(); let head = crate::character::head_origin(&rig);
        // The face has relief: the nose tip sticks out in front of the eyes, the eyes sit in front of the brow-socket depth.
        // Head-local heights go through the character's head proportion transform (bigger stylized heads sit lower).
        let tf = crate::character::head_transform(&crate::character::CharacterParams::selected(), head); let y = |l: f32| tf(head + Vec3::Y * l).y;
        let front = |lo: f32, hi: f32| v.iter().filter(|x| x.pos[1] > y(lo) && x.pos[1] < y(hi) && x.pos[0].abs() < 0.015).map(|x| x.pos[2]).fold(9f32, f32::min);
        let (nose, brow) = (front(0.08, 0.095), front(0.185, 0.2));
        assert!(nose < brow - 0.008, "nose {nose} protrudes past the forehead {brow}"); // a stylized button nose still projects
        // Ears stick out sideways beyond the cranium.
        assert!(v.iter().any(|x| x.pos[0].abs() > head.x + 0.112 && (x.pos[1] - head.y - 0.11).abs() < 0.03));
        // Waistband is raised: the widest point of the torso near the belt line is outside the shirt just above it.
        let hip = rig.bind_world[0].w_axis.truncate();
        let w = |y: f32| v.iter().filter(|x| (x.pos[1] - y).abs() < 0.006 && x.pos[0].abs() < 0.03).map(|x| -x.pos[2]).fold(0f32, f32::max);
        assert!(w(hip.y + WAIST_Y) > w(hip.y + WAIST_Y + 0.06) - 0.02);
    }
    #[test]
    fn creatures_vehicles_and_props_are_clean_and_deterministic() {
        for seed in 0..6 { let (v, i) = creature(seed); let t = tris_u32(&i); assert_watertight(&t); assert!(outward(&v, &t) > 0.99, "seed {seed}");
            assert!(v.len() > 2000); assert_eq!(creature(seed).0.len(), v.len(), "deterministic"); }
        let specs: Vec<_> = (0..12).map(creature_spec).collect();
        assert!(specs.iter().any(|c| c.horns) && specs.iter().any(|c| !c.horns), "horned and hornless");
        assert!(specs.iter().any(|c| c.legs == 6) && specs.iter().any(|c| c.legs == 4), "four and six legs");
        assert_ne!(specs[0], specs[1]);
        for (name, (v, i)) in [("vehicle", vehicle_body()), ("wheel", wheel()), ("arch", arch())] {
            let t = tris_u32(&i); assert_watertight(&t); assert!(outward(&v, &t) > 0.99, "{name}");
            assert!(v.iter().all(|v| v.pos.iter().all(|x| x.is_finite())), "{name}"); }
    }
    #[test]
    fn seeds_reach_winged_finned_antlered_and_many_eyed_forms() {
        let specs: Vec<_> = (0..40).map(creature_spec).collect();
        assert!(specs.iter().any(|c| c.wings > 0.0) && specs.iter().any(|c| c.wings == 0.0), "winged and wingless");
        assert!(specs.iter().any(|c| c.fin > 0.0), "finned");
        assert!(specs.iter().any(|c| c.antlers) && specs.iter().all(|c| !(c.antlers && c.horns)), "antlers never stack on horns");
        assert!(specs.iter().any(|c| c.eyes == 4), "extra eyes");
        let s = mythic_seed(); let c = creature_spec(s); assert!(c.wings > 0.0);
        let (v, i) = creature(s); let t = tris_u32(&i); assert_watertight(&t); assert!(outward(&v, &t) > 0.99);
        // Wings really spread: the silhouette is wider than the body plus legs would ever be.
        let span = v.iter().map(|x| x.pos[0].abs()).fold(0f32, f32::max); assert!(span > c.girth + c.wings * 0.7, "span {span}");
        assert_eq!(creature(s).1, i, "bit-identical per seed");
        for s in (0..40).filter(|&s| { let c = creature_spec(s); c.antlers || c.fin > 0.0 || c.eyes == 4 }).take(3) {
            let (v, i) = creature(s); let t = tris_u32(&i); assert_watertight(&t); assert!(outward(&v, &t) > 0.99, "seed {s}"); }
    }
    #[test]
    fn wings_are_thin_cambered_membranes_and_stay_manifold() {
        let s = (0..200).find(|&s| creature_spec(s).wings > 0.5).unwrap(); let c = creature_spec(s);
        let (v, i) = creature(s); let t = tris_u32(&i); assert_watertight(&t); assert!(outward(&v, &t) > 0.99);
        let f = creature_sdf(c); let y = c.leg + c.girth * 0.6; let front = Vec3::new(0.0, y + 0.03, -c.length * 0.5); let back = Vec3::new(0.0, y, c.length * 0.5);
        let sh = front.lerp(back, 0.25) + Vec3::new(c.girth * 0.5, c.girth * 0.6, 0.0);
        let mid = sh.lerp(sh + Vec3::new(c.wings, c.wings * 0.45, c.wings * 0.35), 0.5) + Vec3::new(0.0, -0.03, c.wings * 0.22);
        let probe = mid + Vec3::new(c.wings * 0.25, 0.0, c.wings * 0.05);
        let col: Vec<f32> = (-60..60).map(|k| probe.y + k as f32 * 0.004).filter(|&yy| f(Vec3::new(probe.x, yy, probe.z)) < 0.0).collect();
        assert!(!col.is_empty(), "membrane present");
        let thick = col.last().unwrap() - col[0]; assert!(thick < 0.08, "membrane is thin: {thick}");
    }
    #[test]
    fn face_has_lids_and_an_open_mouth_line() {
        let rig = Rig::humanoid(); let f = humanoid_sdf(&rig); let head = rig.bind_world[2].w_axis.truncate();
        let lip_front = (0..80).map(|k| head + LIPS + Vec3::new(0.0, 0.0, -0.06 + k as f32 * 0.001)).find(|q| f(*q) < 0.0).unwrap();
        let above = (0..80).map(|k| head + LIPS + Vec3::new(0.0, 0.01, -0.06 + k as f32 * 0.001)).find(|q| f(*q) < 0.0).unwrap();
        assert!(lip_front.z > above.z + 0.001, "mouth line is recessed");
        let e = head + EYE + Vec3::new(EYE_X, 0.0, 0.012);
        assert!(f(e + Vec3::new(0.0, 0.014, -0.012)) < 0.0, "upper lid protrudes over the eye");
    }
    #[test]
    fn face_features_are_deep_enough_to_survive_the_mesh_grid() {
        let rig = Rig::humanoid(); let f = humanoid_sdf(&rig); let head = rig.bind_world[2].w_axis.truncate();
        let front = |o: Vec3| (0..120).map(|k| head + o + Vec3::new(0.0, 0.0, -0.08 + k as f32 * 0.001)).find(|q| f(*q) < 0.0).unwrap().z;
        let mouth = front(LIPS); let lip = front(LIPS + Vec3::new(0.0, 0.007, 0.0));
        assert!(mouth - lip > HUMANOID_STEP, "mouth line {:.4} deeper than one cell", mouth - lip);
        let e = head + EYE + Vec3::new(EYE_X, 0.0, 0.012);
        // Surface profile down the lid: the crease is a dip between the lid and the brow, at least half a cell deep.
        let prof: Vec<f32> = (0..30).map(|k| front(e - head + Vec3::new(0.0, 0.01 + k as f32 * 0.001, 0.0))).collect();
        let lid = prof[..10].iter().cloned().fold(f32::MAX, f32::min); let crease = prof[15..25].iter().cloned().fold(f32::MIN, f32::max);
        let brow = prof[25..].iter().cloned().fold(f32::MAX, f32::min);
        println!("lid {lid:.4} crease {crease:.4} brow {brow:.4}");
        assert!(crease - lid > 0.0005 && crease - lid < HUMANOID_STEP * 2.0, "lid crease is a soft dip, not a cavity: {:.4}", crease - lid);
    }
    #[test]
    fn cabin_is_hollow_with_open_windows_and_a_clean_interior() {
        let (v, i) = vehicle_body(); let t = tris_u32(&i); assert_watertight(&t);
        // A ray through the side window at head height meets no bodywork until well inside the cabin.
        let hits = v.iter().filter(|x| x.pos[1] > 0.9 && x.pos[1] < 0.98 && (x.pos[2] - 0.0).abs() < 0.1 && x.pos[0].abs() > 0.3).count();
        assert_eq!(hits, 0, "side window is open");
        let (v, i) = vehicle_interior(); let t = tris_u32(&i); assert_watertight(&t);
        assert!(v.iter().any(|x| x.pos[0] < -0.2 && x.pos[2] < -0.2 && x.pos[1] > 0.88), "steering wheel on the driver side");
        assert!(v.iter().all(|x| x.pos[0].abs() < 0.66 && x.pos[1] < 1.03), "interior fits inside the cabin shell");
    }
    #[test]
    fn car_glass_is_clean_and_wraps_the_cabin() {
        let (v, i) = vehicle_glass(); let t = tris_u32(&i); assert_watertight(&t); assert!(outward(&v, &t) > 0.99);
        let (body, _) = vehicle_body();
        let bx = body.iter().filter(|x| (x.pos[1] - 0.95).abs() < 0.03).map(|x| x.pos[0].abs()).fold(0f32, f32::max);
        let gx = v.iter().map(|x| x.pos[0].abs()).fold(0f32, f32::max);
        assert!(gx > bx - 0.005 && gx < bx + 0.05, "glass {gx} sits on cabin {bx}");
        assert!(v.iter().all(|x| x.pos[1] > 0.8 && x.pos[1] < 1.1), "glass stays in the window band");
    }
}
