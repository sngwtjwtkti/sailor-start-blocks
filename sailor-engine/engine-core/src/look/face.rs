//! Parametric sculpted head: cranium, brow ridge, cheeks, jaw/chin, orbital sockets, nose (bridge, tip, alae, nostrils),
//! lips with a smile-curved mouth seam, ears, and a neck stub, all as one signed-distance function meshed at
//! R/45 resolution (so a 15 cm head resolves ~3 mm). Everything derives from the head size and `stylization`.
use crate::forge::mesher::{gradient, polygonize, Grid};
use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct FaceParams { pub c: Vec3, pub r: f32, pub st: f32, pub neck_a: Vec3, pub neck_b: Vec3, pub neck_r: f32, pub smile: f32, pub female: bool }

fn smin(a: f32, b: f32, k: f32) -> f32 { if k <= 0.0 { return a.min(b); } let h = (k - (a - b).abs()).max(0.0) / k; a.min(b) - h * h * k * 0.25 }
fn smax(a: f32, b: f32, k: f32) -> f32 { -smin(-a, -b, k) }
fn ell(q: Vec3, c: Vec3, r: Vec3) -> f32 { let d = q - c; let k0 = (d / r).length(); let k1 = (d / (r * r)).length(); if k1 < 1e-9 { -r.min_element() } else { k0 * (k0 - 1.0) / k1 } }
fn caps(q: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 { let ba = b - a; let t = ((q - a).dot(ba) / ba.length_squared().max(1e-9)).clamp(0.0, 1.0); (q - (a + ba * t)).length() - (ra + (rb - ra) * t) }

/// Local head coordinates: x lateral (always |x| mirrored), y up, z forward; units of head radius.
pub fn eye_local(st: f32) -> (Vec3, f32) {
    let re = 0.10 + 0.05 * st; let embed = 0.90 - 0.30 * st;
    let (x, y) = (0.38 + 0.04 * st, 0.13 - 0.02 * st);
    let zs = (1.0f32 - x * x - y * y).max(0.05).sqrt();
    (Vec3::new(x, y, zs - re * embed), re)
}

pub fn mouth_y(x: f32, smile: f32) -> f32 { -0.505 + 0.35 * smile * x * x }

/// SDF in head-local units (distance in units of R).
pub fn sdf(p: &FaceParams, q: Vec3) -> f32 {
    let st = p.st; let ax = Vec3::new(q.x.abs(), q.y, q.z);
    let q = ax; // mirror symmetric about x = 0 (ears/eyes sit on +x side)
    let mut d = ell(q, Vec3::new(0.0, 0.06, -0.04), Vec3::new(0.93, 0.98, 1.0));
    // facial mass, tapering to the chin
    d = smin(d, ell(q, Vec3::new(0.0, -0.22, 0.12), Vec3::new(0.86 + 0.06 * st, 0.74, 0.74)), 0.30);
    d = smin(d, ell(q, Vec3::new(0.0, -0.76, 0.40), Vec3::new(0.24 + 0.05 * st, 0.17, 0.22)), 0.16);           // chin
    d = smin(d, ell(q, Vec3::new(0.62, -0.50, 0.05), Vec3::new(0.30, 0.34, 0.42)), 0.2);                       // jaw angle
    d = smin(d, ell(q, Vec3::new(0.50, -0.22, 0.52), Vec3::new(0.32, 0.28, 0.24) * (0.8 + 0.4 * st)), 0.2);  // cheek mass
    d = smin(d, ell(q, Vec3::new(0.45, -0.02, 0.60), Vec3::new(0.2, 0.1, 0.14) * (1.0 - 0.6 * st)), 0.14);   // cheekbone
    d = smin(d, ell(q, Vec3::new(0.0, 0.34, 0.80), Vec3::new(0.62, 0.1, 0.13) * (1.0 - 0.75 * st)), 0.1);    // brow ridge
    d = smin(d, ell(q, Vec3::new(0.0, 0.52, 0.55), Vec3::new(0.58, 0.34, 0.38)), 0.24);                         // forehead
    // eye sockets: orbital rim bulge then carve for the globe
    let (e, re) = eye_local(st); let ec = Vec3::new(e.x, e.y, e.z);
    d = smin(d, ell(q, ec + Vec3::new(0.0, 0.0, -0.02), Vec3::splat(re * 1.45)), 0.09);
    d = smax(d, -(q - ec).length() + re * 1.06, 0.04);
    let cyl = (Vec2::new(q.x - ec.x, q.y - ec.y)).length() - re * 1.02; let g = cyl.max((ec.z - 0.15 * re) - q.z); d = smax(d, -g, 0.03);
    // nose
    let tip = 0.13 - 0.05 * st; let br = 0.07 - 0.03 * st;
    let mut n = caps(q, Vec3::new(0.0, 0.26, 0.82), Vec3::new(0.0, -0.13, 1.0 + 0.02 * (1.0 - st)), br, br + 0.04);
    n = smin(n, (q - Vec3::new(0.0, -0.15, 1.05 + 0.03 * (1.0 - st))).length() - tip, 0.06);
    n = smin(n, (q - Vec3::new(0.13, -0.12, 0.96)).length() - (0.085 - 0.03 * st), 0.05);
    d = smin(d, n, 0.07 + 0.03 * st);
    d = smax(d, -ell(q, Vec3::new(0.065, -0.2, 1.02), Vec3::new(0.04, 0.025, 0.06)), 0.02);
    // lips
    d = smin(d, ell(q, Vec3::new(0.0, -0.455, 0.90), Vec3::new(0.25, 0.055, 0.1)), 0.04);
    d = smin(d, ell(q, Vec3::new(0.0, -0.560, 0.89), Vec3::new(0.21, 0.07, 0.1)), 0.04);
    // mouth seam on a smile curve
    let qb = Vec3::new(q.x, q.y - 0.35 * p.smile * q.x * q.x, q.z);
    d = smax(d, -ell(qb, Vec3::new(0.0, -0.505, 0.93), Vec3::new(0.27, 0.014, 0.12)), 0.018);
    // ears
    let ear = smax(ell(q, Vec3::new(0.97, -0.02, -0.05), Vec3::new(0.1, 0.27, 0.17) * (1.0 + 0.2 * st)), -ell(q, Vec3::new(1.0, -0.02, -0.01), Vec3::new(0.06, 0.14, 0.07)), 0.04);
    d = smin(d, ear, 0.1);
    d
}

pub struct HeadMesh { pub positions: Vec<Vec3>, pub normals: Vec<Vec3>, pub indices: Vec<u32>, pub hair_w: Vec<f32> }

/// World-space SDF (forward is -Z in world; local forward is +z).
pub fn world_sdf<'a>(p: &'a FaceParams) -> impl Fn(Vec3) -> f32 + 'a {
    move |w: Vec3| {
        let l = (w - p.c) / p.r; let q = Vec3::new(l.x, l.y, -l.z);
        let mut d = sdf(p, q) * p.r;
        // neck stub, smoothly merged under the chin
        let nd = caps(w, p.neck_b, p.neck_a, p.neck_r * 1.04, p.neck_r * 1.04);
        d = smin(d, nd, p.r * 0.22); d
    }
}

pub fn build(p: &FaceParams) -> HeadMesh {
    let f = world_sdf(p);
    let lo = Vec3::new(p.c.x - 1.15 * p.r, p.neck_a.y.min(p.c.y - 1.6 * p.r), p.c.z - 1.25 * p.r);
    let hi = Vec3::new(p.c.x + 1.15 * p.r, p.c.y + 1.15 * p.r, p.c.z + 1.2 * p.r);
    let ext = (hi - lo).max_element(); let cells = (ext / (p.r / 45.0)).ceil() as u32;
    let g = Grid::sample(lo, hi, cells, &f);
    let m = polygonize(&g);
    let positions: Vec<Vec3> = m.positions.iter().map(|a| Vec3::from(*a)).collect();
    let normals: Vec<Vec3> = positions.iter().map(|q| gradient(&f, *q, g.h * 0.6)).collect();
    // hair weight (smooth hairline in head-local coords): top and back of the skull, lowering at the sides/nape
    let hair_w = positions.iter().map(|q| hair_weight(p, *q)).collect();
    HeadMesh { positions, normals, indices: m.indices, hair_w }
}

pub fn hair_weight(p: &FaceParams, q: Vec3) -> f32 { let l = (q - p.c) / p.r; let fwd = -l.z; let yline = -0.30 + 0.92 * smooth(-0.25, 0.62, fwd) - 0.08 * (l.x.abs() - 0.5).max(0.0); smooth(yline - 0.05, yline + 0.05, l.y) }

fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Newton-project a world point onto the sculpt surface.
pub fn project(p: &FaceParams, mut w: Vec3) -> Vec3 { let f = world_sdf(p); for _ in 0..10 { let d = f(w); let g = gradient(&f, w, p.r * 0.01); w -= g * d; } w }
