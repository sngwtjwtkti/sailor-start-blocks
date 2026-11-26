//! Feature-aligned quad cage for a whole head: a closed quad shell whose samples are pulled toward the eyes and mouth,
//! projected onto any head SDF, refined with Catmull-Clark and re-projected. Works for any head shape the SDF describes.
use crate::character_topology::QuadMesh;
use glam::Vec3;

pub struct Features { pub centre: Vec3, pub points: Vec<(Vec3, f32)> } // (feature point, pull strength 0..1)

fn march(sdf: &dyn Fn(Vec3) -> f32, c: Vec3, d: Vec3, far: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, far);
    if sdf(c) > 0.0 { return 0.0; }
    // Outermost crossing: step in from outside, then bisect.
    let mut t = far; let mut prev = far;
    for _ in 0..600 { let v = sdf(c + d * t); if v < 0.0 { break; } prev = t; t -= (v * 0.8).max(0.0003); if t <= 0.0 { return 0.0; } }
    lo = lo.max(t); hi = hi.min(prev);
    for _ in 0..30 { let m = (lo + hi) * 0.5; if sdf(c + d * m) < 0.0 { lo = m } else { hi = m } }
    (lo + hi) * 0.5
}

fn warp(f: &Features, d: Vec3) -> Vec3 {
    let mut out = d;
    for (p, s) in &f.points {
        // Shrink the angular distance to the feature (monotonic for s < 0.75), concentrating loops around it.
        let fd = (*p - f.centre).normalize(); let a = out.dot(fd).clamp(-1.0, 1.0).acos(); if a < 1e-5 { continue; }
        let a2 = a * (1.0 - s.min(0.75) * (-(a / 0.30).powi(2)).exp());
        let ax = fd.cross(out); if ax.length_squared() < 1e-12 { continue; }
        out = glam::Quat::from_axis_angle(ax.normalize(), a2) * fd;
    }
    out.normalize()
}

/// Build the cage. `rings` latitude loops of `sides` quads (multiple of four), `levels` subdivisions.
pub fn head_cage(sdf: &dyn Fn(Vec3) -> f32, f: &Features, rings: usize, sides: usize, levels: u32, far: f32) -> Result<QuadMesh, String> {
    if rings < 3 { return Err("need at least three rings".into()); }
    let dirs: Vec<Vec<Vec3>> = (0..rings).map(|r| {
        let phi = std::f32::consts::PI * (0.12 + 0.76 * r as f32 / (rings - 1) as f32);
        (0..sides).map(|k| { let th = k as f32 * std::f32::consts::TAU / sides as f32;
            warp(f, Vec3::new(phi.sin() * th.sin(), phi.cos(), phi.sin() * th.cos())) }).collect()
    }).collect();
    let shell: Vec<Vec<Vec3>> = dirs.iter().map(|r| r.iter().map(|d| *d).collect()).collect();
    let mut m = QuadMesh::ring_shell(&shell)?; // unit directions (caps are interpolated directions)
    for _ in 0..levels { m = m.subdivide()?; }
    for q in &mut m.positions { let d = q.normalize_or(Vec3::Y); *q = f.centre + d * march(sdf, f.centre, d, far); }
    // Laplacian relax along the surface then re-project, to even out spacing without losing feature density.
    let mut nb = vec![Vec::new(); m.positions.len()];
    for fc in &m.faces { for k in 0..4 { nb[fc[k] as usize].push(fc[(k + 1) % 4]); nb[fc[(k + 1) % 4] as usize].push(fc[k]); } }
    for _ in 0..1 {
        let old = m.positions.clone();
        for (i, q) in m.positions.iter_mut().enumerate() {
            let avg = nb[i].iter().map(|j| old[*j as usize]).sum::<Vec3>() / nb[i].len().max(1) as f32;
            let d = (old[i] * 0.8 + avg * 0.2 - f.centre).normalize_or(Vec3::Y);
            *q = f.centre + d * march(sdf, f.centre, d, far);
        }
    }
    m.validate()?; Ok(m)
}

/// Average edge length of quads touching points within `r` of `p`.
pub fn local_edge(m: &QuadMesh, p: Vec3, r: f32) -> f32 {
    let (mut s, mut n) = (0.0, 0);
    for f in &m.faces { let c = f.iter().map(|i| m.positions[*i as usize]).sum::<Vec3>() / 4.0;
        if (c - p).length() < r { for k in 0..4 { s += (m.positions[f[k] as usize] - m.positions[f[(k + 1) % 4] as usize]).length(); n += 1; } } }
    if n == 0 { f32::INFINITY } else { s / n as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::{CharacterParams, Head};
    fn cage() -> (Head, QuadMesh, Features) {
        let h = Head::new(CharacterParams::STYLIZED);
        let f = Features { centre: Vec3::new(0.0, 0.11, 0.005), points: vec![(h.eyes[0], 0.6), (h.eyes[1], 0.6), (h.mouth(), 0.75)] };
        let m = head_cage(&|q| h.sdf(q), &f, 24, 32, 2, 0.3).unwrap(); (h, m, f)
    }
    #[test] fn whole_head_cage_is_closed_and_on_the_surface() {
        let (h, m, _) = cage();
        assert!(m.faces.len() > 10_000);
        let worst = m.positions.iter().map(|q| h.sdf(*q).abs()).fold(0.0, f32::max);
        assert!(worst < 0.002, "off surface by {worst}");
    }
    #[test] fn feature_loops_concentrate_edges_at_eyes_and_mouth() {
        let (h, m, f) = cage();
        let plain = head_cage(&|q| h.sdf(q), &Features { centre: f.centre, points: vec![] }, 24, 32, 2, 0.3).unwrap();
        for (p, r) in [(h.eyes[0], 0.02), (h.eyes[1], 0.02), (h.mouth(), 0.02)] {
            assert!(local_edge(&m, p, r) < local_edge(&plain, p, r) * 0.8, "no concentration at {p}"); }
    }
    #[test] fn cage_is_deterministic() { assert_eq!(cage().1, cage().1); }
}
