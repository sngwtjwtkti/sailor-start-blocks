//! Pitched roofs for houses (see building.rs): slates laid one by one in overlapping courses, ridge tiles, stone gables, bargeboards, gutters, dormers
//! with lit or dark windows, and a brick chimney. Everything is a mesh made once per house from its floor plan.
use crate::{building::HouseSpec, game::{Project, Surface}, mesh::Vertex, terrain::hash};
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};

/// What covers a house.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoofStyle { /// Grey-blue slate.
    #[default] Slate, /// Red clay tiles.
    Clay, /// Wooden shingles.
    Shingle, /// Straw, thick and shaggy.
    Thatch, /// A flat roof with a parapet.
    Flat }

/// One mesh of a roof with one look. Positions are in the world, before any lift from the land.
pub struct Part { pub surface: Surface, pub color: [f32; 4], pub glow: bool, pub mesh: (Vec<Vertex>, Vec<u32>) }
/// Looks per house: three slate shades, outside wall, trim, chimney brick, dark panes, lit panes, dressed stone.
const LOOKS: usize = 9;
const OVERHANG: f32 = 0.42;

#[derive(Default)]
struct Mesh { v: Vec<Vertex>, i: Vec<u32> }
impl Mesh {
    fn quad(&mut self, q: [Vec3; 4]) { let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Y); let b = self.v.len() as u32; let t = (q[1] - q[0]).normalize_or(Vec3::X);
        for p in q { self.v.push(Vertex { pos: p.into(), normal: n.into(), uv: [0.0; 2], tangent: t.extend(1.0).into(), joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }); } self.i.extend([b, b + 1, b + 2, b, b + 2, b + 3]); }
    /// A box turned by `r`; `skip` leaves out its underside, which nobody can see on a laid slate.
    fn block(&mut self, c: Vec3, half: Vec3, r: Mat3, skip: bool) {
        for (n, u) in [(Vec3::Y, Vec3::X), (Vec3::X, Vec3::Y), (-Vec3::X, Vec3::Y), (Vec3::Z, Vec3::Y), (-Vec3::Z, Vec3::Y), (-Vec3::Y, Vec3::X)] { if skip && n.y < -0.5 { continue; } let w = n.cross(u);
            self.quad([(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| c + r * ((n + u * a + w * b) * half))); } }
    fn prism(&mut self, a: [Vec3; 3], d: Vec3) { let b = a.map(|p| p + d); self.quad([a[0], a[1], a[2], a[2]]); self.quad([b[0], b[2], b[1], b[1]]); for k in 0..3 { let j = (k + 1) % 3; self.quad([a[k], b[k], b[j], a[j]]); } }
}
/// Right-handed frame of a roof: `l` along the ridge, `s` across it.
struct Frame { c: Vec3, along_x: bool }
impl Frame { fn at(&self, l: f32, y: f32, s: f32) -> Vec3 { self.c + self.dir(Vec3::new(l, y, s)) } fn dir(&self, d: Vec3) -> Vec3 { if self.along_x { d } else { Vec3::new(d.z, d.y, -d.x) } } fn turn(&self, m: Mat3) -> Mat3 { Mat3::from_cols(self.dir(m.x_axis), self.dir(m.y_axis), self.dir(m.z_axis)) } }

/// How steep: steep for small houses, flatter where a wide one would end up all roof.
fn rise(half_span: f32, height: f32) -> f32 { (half_span * 0.84).min(height * 1.45).max(half_span * 0.45) }

pub fn parts(h: &HouseSpec, seed: i32, night: bool) -> Vec<Part> {
    let mut m: [Mesh; LOOKS] = Default::default(); if h.timber { framing(&mut m, h); } else { dressings(&mut m[8], h); } if !h.roof { return finish(h, m); } let top = h.at[1] + h.height + 0.16; let rooms = h.rooms();
    for (k, (a, b)) in rooms.iter().enumerate() { let (c, hf) = ((*a + *b) * 0.5, (*b - *a) * 0.5); if hf.x.min(hf.z) < 0.6 { continue; } let along_x = hf.x >= hf.z; let (half_l, half_s) = if along_x { (hf.x, hf.z) } else { (hf.z, hf.x) }; let f = Frame { c: Vec3::new(c.x, 0.0, c.z), along_x }; let (wall_l, wall_s) = (half_l + 0.2, half_s + 0.2);
        if h.covering == RoofStyle::Flat { for d in [-1.0, 1.0] { m[3].block(f.at(0.0, top + 0.22, d * (wall_s - 0.1)), Vec3::new(wall_l, 0.38, 0.1), f.turn(Mat3::IDENTITY), false); m[3].block(f.at(d * (wall_l - 0.1), top + 0.22, 0.0), Vec3::new(0.1, 0.38, wall_s), f.turn(Mat3::IDENTITY), false); m[4].block(f.at(0.0, top + 0.63, d * (wall_s - 0.1)), Vec3::new(wall_l + 0.04, 0.035, 0.15), f.turn(Mat3::IDENTITY), false); m[4].block(f.at(d * (wall_l - 0.1), top + 0.63, 0.0), Vec3::new(0.15, 0.035, wall_s + 0.04), f.turn(Mat3::IDENTITY), false); } continue; }
        let up = rise(wall_s, h.height); gable_roof(&mut m, &f, top, wall_l, wall_s, up, seed * 31 + k as i32, h.covering, OVERHANG);
        // The stone triangle at each end, its bargeboards, and a small round-ish vent of dark glass high up.
        for d in [-1.0f32, 1.0] { let x = d * (wall_l - 0.16); let t = [f.at(x, top - 0.05, -wall_s), f.at(x, top - 0.05, wall_s), f.at(x, top + up - 0.03, 0.0)]; let t = if d > 0.0 { [t[1], t[0], t[2]] } else { t }; m[3].prism(t, f.dir(Vec3::X * d * 0.16));
            if up > 1.6 { let lit = night && hash(seed, k as i32, 91) > 0.55; window(&mut m, &f, Vec3::new(d * (wall_l + 0.01), top + up * 0.34, 0.0), true, d, 0.34, 0.52, lit); } }
        // Dormers on both slopes of a big roof.
        let n = if half_s > 3.4 && half_l > 4.0 { (half_l * 2.0 / 5.0) as i32 } else { 0 };
        for i in 0..n { for d in [-1.0f32, 1.0] { let l = ((i as f32 + 0.5) / n as f32 * 2.0 - 1.0) * (half_l - 0.4); let (w, hh) = (0.78, 1.25); let front = wall_s * 0.72; let base = top + up * (1.0 - front / wall_s) - 0.1; let back = (wall_s * (1.0 - (base + hh - top) / up)).max(0.2); let depth = (front - back) * 0.5 + 0.35;
            m[3].block(f.at(l, base + hh * 0.5, d * (front - depth)), Vec3::new(w, hh * 0.5, depth), f.turn(Mat3::IDENTITY), false); let lit = night && hash(i * 7 + seed, d as i32, 93) > 0.5; window(&mut m, &f, Vec3::new(l, base + hh * 0.55, d * (front + 0.01)), false, d, 0.46, 0.48, lit);
            // Its own little gable roof, ridge pointing out of the slope.
            let g = Frame { c: f.at(l, 0.0, d * (front - depth)), along_x: !along_x }; let u = 0.62; gable_roof(&mut m, &g, base + hh, depth, w, u, seed * 17 + i * 2 + d as i32, h.covering, 0.16); let s = d * if along_x { -1.0 } else { 1.0 }; let x = s * (depth - 0.06); let t = [g.at(x, base + hh - 0.02, -w), g.at(x, base + hh - 0.02, w), g.at(x, base + hh + u - 0.02, 0.0)]; let t = if s > 0.0 { [t[1], t[0], t[2]] } else { t }; m[3].prism(t, g.dir(Vec3::X * s * 0.06)); } }
        // A chimney beside the ridge of the largest part of the house.
        if k == 0 && half_l > 2.0 { let (l, s) = (half_l * 0.52, half_s * 0.16); let y = top + up + 0.95; m[5].block(f.at(l, (top + y) * 0.5, s), Vec3::new(0.58, (y - top) * 0.5, 0.40), f.turn(Mat3::IDENTITY), false); for (o, g) in [(0.0, 0.07), (0.13, 0.13)] { m[5].block(f.at(l, y + 0.05 + o, s), Vec3::new(0.58 + g, 0.07, 0.40 + g), f.turn(Mat3::IDENTITY), false); } for o in [-0.27, 0.27] { for q in 0..4 { let r = Mat3::from_rotation_y(q as f32 * std::f32::consts::FRAC_PI_8); m[1].block(f.at(l + o, y + 0.45, s), Vec3::new(0.125, 0.25, 0.052), f.turn(r), false); m[1].block(f.at(l + o, y + 0.45, s), Vec3::new(0.052, 0.25, 0.125), f.turn(r), false); } } }
    }
    finish(h, m)
}
/// Two slopes of slates from eaves to ridge with the boards under and around them. `f.at(l, y, s)`: eaves at `top`, ridge at `top + up`.
fn gable_roof(m: &mut [Mesh; LOOKS], f: &Frame, top: f32, wall_l: f32, wall_s: f32, up: f32, seed: i32, style: RoofStyle, over: f32) {
    if style == RoofStyle::Thatch { return thatch(m, f, top, wall_l, wall_s, up, seed, over); }
    let small = wall_s < 1.2; let (show, wide, thick) = match style { RoofStyle::Clay => (0.27, 0.22, 0.020), RoofStyle::Shingle => (0.22, 0.17, 0.011), _ => if small { (0.20, 0.24, 0.009) } else { (0.33, 0.34, 0.011) } };
    let run = wall_s.hypot(up); let (co, si) = (wall_s / run, up / run); let long = run + over; let end = wall_l + over * 0.8;
    for d in [-1.0f32, 1.0] { // `down` runs from the ridge to the eaves, `out` is the slope's normal
        let down = Vec3::new(0.0, -si, d * co); let out = Vec3::new(0.0, co, d * si); let base = Mat3::from_cols(out.cross(down), out, down); let p = |l: f32, t: f32, o: f32| f.at(l, top + up + down.y * t + out.y * o, down.z * t + out.z * o);
        m[4].block(p(0.0, long * 0.5, -0.055), Vec3::new(end - 0.02, 0.05, long * 0.5), f.turn(base), false); // boarding
        for e in [-1.0, 1.0] { m[4].block(p(e * (end - 0.01), long * 0.5, -0.06), Vec3::new(0.028, 0.10, long * 0.5), f.turn(base), false); }
        if !small { let g = p(0.0, long + 0.05, -0.08); m[4].block(g, Vec3::new(end, 0.055, 0.06), f.turn(Mat3::IDENTITY), false); }
        let rows = (long / show).ceil() as i32; let n = (end * 2.0 / wide).ceil() as i32; let lean = (thick * 2.3 / show).min(0.2); let tilt = base * Mat3::from_rotation_x(lean);
        for r in 0..rows { let t = long + 0.03 - show * 0.5 - r as f32 * show; if t < show * 0.3 { continue; } let s = if r % 2 == 0 { 0.0 } else { 0.5 };
            for q in 0..=n { let (j, j2, j3) = (hash(q + seed * 13, r, 301), hash(q, r + seed * 7, 307), hash(q, r, 311 + seed as u32 as u32 % 97)); let (x0, x1) = ((-end + (q as f32 - s) * wide).max(-end), (-end + (q as f32 + 1.0 - s) * wide).min(end)); if x1 - x0 < 0.05 { continue; }
                let slip = (j - 0.5) * 0.018 + if j2 > 0.985 { 0.06 } else { 0.0 }; let look = if j3 < 0.55 { 0 } else if j3 < 0.84 { 1 } else { 2 }; let turn = tilt * Mat3::from_rotation_y((j2 - 0.5) * 0.018) * Mat3::from_rotation_x((j - 0.5) * 0.02);
                if style == RoofStyle::Clay { // a barrel tile: three staves over a rounded back
                    for (o, z, w) in [(-0.33, 0.0, 0.5), (0.0, 0.035, 0.0), (0.33, 0.0, -0.5)] { m[look].block(p((x0 + x1) * 0.5 + o * (x1 - x0), t + slip, thick * 1.4 + z), Vec3::new((x1 - x0) * 0.19, thick * 0.6, show * 0.56), f.turn(turn * Mat3::from_rotation_z(w)), true); } }
                else { m[look].block(p((x0 + x1) * 0.5, t + slip, thick * 1.5 + 0.004 * j2), Vec3::new((x1 - x0) * 0.5 - 0.0035, thick, show * 0.58), f.turn(turn), true); } } } }
    let cap = if small { 0.30 } else { 0.42 }; let n = (end * 2.0 / cap).round().max(1.0) as i32; let cap = end * 2.0 / n as f32; let a = up.atan2(wall_s);
    for q in 0..n { let x = -end + (q as f32 + 0.5) * cap; let lift = (q % 2) as f32 * 0.008; for d in [-1.0f32, 1.0] { let w = if small { 0.085 } else { 0.13 }; let r = Mat3::from_rotation_x(d * a); let c = Vec3::new(0.0, top + up + thick * 3.0 + 0.012 + lift, 0.0) + r * Vec3::new(0.0, 0.0, d * w); m[1 + (q % 2) as usize].block(f.at(x, c.y, c.z), Vec3::new(cap * 0.5 + 0.012, 0.016, w + 0.01), f.turn(r), false); } }
}
/// The outside of a timber house: a stone foot, oak posts at every corner and opening, rails at sill and lintel height, and slanting braces.
fn framing(m: &mut [Mesh; LOOKS], h: &HouseSpec) {
    let g: Vec<Vec<char>> = { let w = h.plan.iter().map(|r| r.chars().count()).max().unwrap_or(0); h.plan.iter().map(|r| { let mut v: Vec<char> = r.chars().collect(); v.resize(w, ' '); v }).collect() }; if g.is_empty() || g[0].is_empty() { return; } let (rows, cols) = (g.len() as i32, g[0].len() as i32); let k = |r: i32, c: i32| if r < 0 || c < 0 || r >= rows || c >= cols { ' ' } else { g[r as usize][c as usize] }; let wall = |r: i32, c: i32| matches!(k(r, c), '#' | 'W' | 'D');
    let at = |r: f32, c: f32, y: f32| Vec3::new(h.at[0] + (c - (cols as f32 - 1.0) * 0.5) * h.cell, h.at[1] + y, h.at[2] + (r - (rows as f32 - 1.0) * 0.5) * h.cell); let (face, top, cell) = (0.20, h.height + 0.1, h.cell);
    for r in 0..rows { for c in 0..cols { if !wall(r, c) { continue; } for (dr, dc) in [(1, 0), (-1, 0), (0, 1), (0, -1)] { if k(r + dr, c + dc) != ' ' { continue; } let (ur, uc) = (dc * dc, dr * dr); let (a, b) = (wall(r - ur, c - uc), wall(r + ur, c + uc)); if !(a || b) { continue; } let o = Vec3::new(dc as f32, 0.0, dr as f32); let l = Vec3::new(uc as f32, 0.0, ur as f32); let p = at(r as f32, c as f32, 0.0) + o * face; let kind = k(r, c);
        let mut post = |x: f32, lo: f32, hi: f32, w: f32| m[4].block(p + l * x + Vec3::Y * (lo + hi) * 0.5, l * w + Vec3::Y * (hi - lo) * 0.5 + o.abs() * 0.045, Mat3::IDENTITY, false);
        let (x0, x1) = (if a { -0.5 * cell } else { -face }, if b { 0.5 * cell } else { face }); let j = hash(r * 7 + dr, c * 5 + dc, 421) - 0.5;
        if !a { post(x0 + 0.06, 0.2, top, 0.11); } if !b { post(x1 - 0.06, 0.2, top, 0.11); } else { post(x1, 0.2, top, 0.075 + 0.01 * j); } // corners and every cell
        let mut rail = |y: f32, t: f32, lo: f32, hi: f32| m[4].block(p + l * (lo + hi) * 0.5 + Vec3::Y * y, l * (hi - lo) * 0.5 + Vec3::Y * t + o.abs() * 0.038, Mat3::IDENTITY, false);
        rail(top - 0.09, 0.09, x0, x1); rail(2.30, 0.07, x0, x1); if kind != 'D' { rail(0.30, 0.09, x0, x1); rail(1.05 - if kind == 'W' { 0.27 } else { 0.0 }, 0.06, x0, x1); }
        if kind == '#' && a && b { let (lo, hi) = (1.11f32, 2.23f32); let (hw, hh) = (cell * 0.5 - 0.07, (hi - lo) * 0.5); let way = if (r + c) % 2 == 0 { 1.0 } else { -1.0 }; if (r * 3 + c) % 3 != 1 { let ang = hh.atan2(hw) * way; let q = Mat3::from_axis_angle(l.cross(Vec3::Y).normalize(), ang); m[4].block(p + Vec3::Y * (lo + hi) * 0.5 - o * 0.004, l * (hh.hypot(hw) - 0.03) + Vec3::Y * 0.05 + o.abs() * 0.034, q, false); } }
        if kind != 'D' { m[8].block(p + l * (x0 + x1) * 0.5 - Vec3::Y * 0.02, l * ((x1 - x0) * 0.5) + Vec3::Y * 0.23 + o.abs() * 0.065, Mat3::IDENTITY, false); } else { m[8].block(p + o * 0.18 + Vec3::Y * 0.02, l * (cell * 0.5 + 0.1) + Vec3::Y * 0.06 + o.abs() * 0.30, Mat3::IDENTITY, false); }
        if kind == 'W' { m[4].block(p + o * 0.05 + Vec3::Y * 0.80, l * (cell * 0.5 + 0.02) + Vec3::Y * 0.035 + o.abs() * 0.10, Mat3::IDENTITY, false); for s in [-1.0, 1.0] { m[4].block(p + l * s * (cell * 0.5 - 0.14) + Vec3::Y * 1.53, l * 0.10 + Vec3::Y * 0.66 + o.abs() * 0.05, Mat3::IDENTITY, false); } }
    } } }
}
/// Dressed stone on the outside: blocks up every outer corner, a plinth along the ground, lintels and sills around doors and windows.
fn dressings(m: &mut Mesh, h: &HouseSpec) {
    let g: Vec<Vec<char>> = { let w = h.plan.iter().map(|r| r.chars().count()).max().unwrap_or(0); h.plan.iter().map(|r| { let mut v: Vec<char> = r.chars().collect(); v.resize(w, ' '); v }).collect() }; if g.is_empty() || g[0].is_empty() { return; } let (rows, cols) = (g.len() as i32, g[0].len() as i32);
    let k = |r: i32, c: i32| if r < 0 || c < 0 || r >= rows || c >= cols { ' ' } else { g[r as usize][c as usize] }; let wall = |r: i32, c: i32| matches!(k(r, c), '#' | 'W' | 'D'); let at = |r: f32, c: f32, y: f32| Vec3::new(h.at[0] + (c - (cols as f32 - 1.0) * 0.5) * h.cell, h.at[1] + y, h.at[2] + (r - (rows as f32 - 1.0) * 0.5) * h.cell); let face = 0.20; let top = h.height + 0.1;
    for r in 0..rows { for c in 0..cols { if !wall(r, c) { continue; }
        for (dr, dc) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] { if k(r + dr, c) == ' ' && k(r, c + dc) == ' ' && wall(r - dr, c) && wall(r, c - dc) { // an outer corner
            let n = (top / 0.30).round() as i32; for q in 0..n { let y = (q as f32 + 0.5) * top / n as f32; let long = 0.29 + 0.04 * hash(r * 9 + q, c, 331); let (lx, lz) = if q % 2 == 0 { (long, 0.15) } else { (0.15, long) }; /* thin enough to stay inside the wall, never showing in the room */ let p = at(r as f32, c as f32, y) + Vec3::new(dc as f32 * (face + 0.018 - lx), 0.0, dr as f32 * (face + 0.018 - lz)); m.block(p, Vec3::new(lx, top / n as f32 * 0.5 - 0.006, lz), Mat3::IDENTITY, false); } } }
        for (dr, dc) in [(1, 0), (-1, 0), (0, 1), (0, -1)] { if k(r + dr, c + dc) != ' ' || !(wall(r + dc, c + dr) || wall(r - dc, c - dr)) { continue; } let o = Vec3::new(dc as f32, 0.0, dr as f32); let along = |l: f32, y: f32, t: f32| if dr != 0 { Vec3::new(l, y, t) } else { Vec3::new(t, y, l) }; let (a, b) = (wall(r - dc.abs(), c - dr.abs()), wall(r + dc.abs(), c + dr.abs())); let (x0, x1) = (if a { -0.5 * h.cell } else { -face }, if b { 0.5 * h.cell } else { face }); let mid = along((x0 + x1) * 0.5, 0.0, 0.0); let half = (x1 - x0) * 0.5; let p = at(r as f32, c as f32, 0.0); let open = a && b;
            if !(open && k(r, c) == 'D') { m.block(p + mid + o * face + Vec3::Y * 0.12, along(half, 0.28, 0.05), Mat3::IDENTITY, false); m.block(p + mid + o * (face + 0.01) + Vec3::Y * 0.415, along(half, 0.02, 0.055), Mat3::IDENTITY, false); }
            if open && k(r, c) != '#' { let (lo, hi) = if k(r, c) == 'D' { (0.0, 2.22) } else { (0.80, 2.27) }; let w = h.cell * 0.5; for q in 0..5 { let u = (q as f32 - 2.0) / 5.0 * 2.0 * (w + 0.14); m.block(p + along(u, hi + if q == 2 { 0.13 } else { 0.11 }, 0.0) + o * (face + if q == 2 { 0.02 } else { 0.0 }), along((w + 0.14) / 5.0 - 0.005, if q == 2 { 0.15 } else { 0.12 }, 0.05), Mat3::IDENTITY, false); }
                for s in [-1.0, 1.0] { let n = ((hi - lo) / 0.26).round() as i32; for q in 0..n { let l = if q % 2 == 0 { 0.13 } else { 0.08 }; m.block(p + along(s * (w + l - 0.02), lo + (q as f32 + 0.5) * (hi - lo) / n as f32, 0.0) + o * (face - 0.005), along(l, (hi - lo) / n as f32 * 0.5 - 0.005, 0.045), Mat3::IDENTITY, false); } }
                if k(r, c) == 'W' { m.block(p + Vec3::Y * 0.79 + o * (face + 0.05), along(w + 0.16, 0.045, 0.10), Mat3::IDENTITY, false); } else { m.block(p + Vec3::Y * 0.02 + o * (face + 0.18), along(w + 0.25, 0.06, 0.30), Mat3::IDENTITY, false); } } } } }
}
/// Bundles of straw in thick overlapping courses, trimmed at the eaves, with a pegged ridge.
fn thatch(m: &mut [Mesh; LOOKS], f: &Frame, top: f32, wall_l: f32, wall_s: f32, up: f32, seed: i32, over: f32) {
    let small = wall_s < 1.2; let run = wall_s.hypot(up); let (co, si) = (wall_s / run, up / run); let long = run + over * 1.15; let end = wall_l + over * 0.7; let body = if small { 0.05 } else { 0.11 };
    for d in [-1.0f32, 1.0] { let down = Vec3::new(0.0, -si, d * co); let out = Vec3::new(0.0, co, d * si); let base = Mat3::from_cols(out.cross(down), out, down); let p = |l: f32, t: f32, o: f32| f.at(l, top + up + down.y * t + out.y * o, down.z * t + out.z * o);
        m[1].block(p(0.0, long * 0.5, body - 0.06), Vec3::new(end - 0.03, body, long * 0.5), f.turn(base), false); // the mass of it
        let show = if small { 0.24 } else { 0.36 }; let wide = if small { 0.045 } else { 0.055 }; let rows = (long / show).ceil() as i32; let n = (end * 2.0 / wide).ceil() as i32;
        for r in 0..rows { let t = long - show * 0.45 - r as f32 * show; if t < 0.05 { continue; } let sag = (hash(r, seed, 401) - 0.5) * 0.03;
            for q in 0..n { let (j, j2, j3) = (hash(q + seed * 13, r, 403), hash(q, r + seed * 7, 407), hash(q + r, seed, 409)); let x = -end + (q as f32 + 0.5 + (j2 - 0.5) * 0.5) * wide; let look = if j3 < 0.5 { 0 } else if j3 < 0.8 { 1 } else { 2 }; let fat = 0.016 + 0.014 * j;
                let turn = base * Mat3::from_rotation_x(0.10 + 0.07 * j2) * Mat3::from_rotation_y((j - 0.5) * 0.16) * Mat3::from_rotation_z((j2 - 0.5) * 0.9); m[look].block(p(x, t + (j - 0.5) * 0.10 + sag, body * 2.0 - 0.045 + 0.018 * j2), Vec3::new(wide * 0.62, fat, show * (0.62 + 0.18 * j)), f.turn(turn), true); } } }
    if small { m[1].block(f.at(0.0, top + up + body * 2.0, 0.0), Vec3::new(end, 0.035, 0.10), f.turn(Mat3::IDENTITY), false); return; }
    let a = up.atan2(wall_s); let n = (end * 2.0 / 0.11) as i32; for q in 0..n { for d in [-1.0f32, 1.0] { let j = hash(q, seed + d as i32, 411); let r = Mat3::from_rotation_x(d * a); let c = Vec3::new(0.0, top + up + body * 2.0 + 0.085, 0.0) + r * Vec3::new(0.0, 0.0, d * 0.26); m[(q % 3) as usize].block(f.at(-end + (q as f32 + 0.5) * end * 2.0 / n as f32, c.y, c.z), Vec3::new(0.068, 0.03 + 0.012 * j, 0.29 + 0.05 * j), f.turn(r * Mat3::from_rotation_y((j - 0.5) * 0.12)), false); } }
    for d in [-1.0f32, 1.0] { let r = Mat3::from_rotation_x(d * a); for o in [0.14, 0.44] { let c = Vec3::new(0.0, top + up + body * 2.0 + 0.135, 0.0) + r * Vec3::new(0.0, 0.0, d * o); m[4].block(f.at(0.0, c.y, c.z), Vec3::new(end, 0.014, 0.016), f.turn(r), false); }
        let k = (end * 2.0 / 0.42) as i32; for q in 0..k { let c = Vec3::new(0.0, top + up + body * 2.0 + 0.145, 0.0) + r * Vec3::new(0.0, 0.0, d * 0.29); m[4].block(f.at(-end + (q as f32 + 0.5) * end * 2.0 / k as f32, c.y, c.z), Vec3::new(0.013, 0.012, 0.20), f.turn(r * Mat3::from_rotation_y(if q % 2 == 0 { 0.75 } else { -0.75 })), false); } }
}
/// A framed window on a wall: on a gable end (`end`) or on the long side, facing `d`.
fn window(m: &mut [Mesh; LOOKS], f: &Frame, at: Vec3, end: bool, d: f32, w: f32, h: f32, lit: bool) {
    let mut b = |k: usize, along: f32, y: f32, out: f32, hw: f32, hh: f32, t: f32| { let (c, half) = if end { (Vec3::new(at.x + out * d, at.y + y, at.z + along), Vec3::new(t, hh, hw)) } else { (Vec3::new(at.x + along, at.y + y, at.z + out * d), Vec3::new(hw, hh, t)) }; m[k].block(f.at(c.x, c.y, c.z), half, f.turn(Mat3::IDENTITY), false); };
    b(if lit { 7 } else { 6 }, 0.0, 0.0, 0.0, w, h, 0.02); for s in [-1.0, 1.0] { b(4, s * w, 0.0, 0.03, 0.045, h + 0.045, 0.05); b(4, 0.0, s * h, 0.03, w + 0.045, 0.045, 0.05); } b(4, 0.0, 0.0, 0.03, 0.018, h, 0.022); b(4, 0.0, h * 0.18, 0.03, w, 0.018, 0.022); b(4, 0.0, -h - 0.06, 0.06, w + 0.10, 0.025, 0.09);
}
/// What each mesh of a roof looks like: surface, colour, and whether it shines.
fn looks(h: &HouseSpec) -> [(Surface, [f32; 4], bool); LOOKS] {
    let c = |r: f32, g: f32, b: f32| [r, g, b, 1.0]; let (s, a, b2, c2) = match h.covering { RoofStyle::Clay => (Surface::Plaster, c(0.72, 0.38, 0.26), c(0.63, 0.31, 0.21), c(0.79, 0.47, 0.33)), RoofStyle::Thatch => (Surface::Plaster, c(0.66, 0.56, 0.38), c(0.52, 0.43, 0.29), c(0.76, 0.67, 0.47)), RoofStyle::Shingle => (Surface::Wood, c(0.62, 0.54, 0.46), c(0.50, 0.44, 0.38), c(0.72, 0.62, 0.52)), _ => (Surface::Concrete, c(0.36, 0.39, 0.44), c(0.29, 0.31, 0.36), c(0.43, 0.43, 0.45)) };
    let o = h.outside_color; let t = h.trim; [(s, a, false), (s, b2, false), (s, c2, false), (h.outside, c(o[0], o[1], o[2]), false), (Surface::Wood, c(t[0], t[1], t[2]), false), (Surface::Brick, c(0.80, 0.72, 0.68), false), (Surface::Glossy, c(0.05, 0.06, 0.08), false), (Surface::Glossy, c(1.35, 0.82, 0.36), true), (Surface::Concrete, c(0.80, 0.77, 0.70), false)]
}
fn finish(h: &HouseSpec, m: [Mesh; LOOKS]) -> Vec<Part> { m.into_iter().zip(looks(h)).map(|(m, (surface, color, glow))| Part { surface, color, glow, mesh: if m.i.is_empty() { speck() } else { (m.v, m.i) } }).collect() }
/// Empty buffers are not allowed; an unused look is a triangle too small to see.
fn speck() -> (Vec<Vertex>, Vec<u32>) { let mut m = Mesh::default(); m.quad([Vec3::Y * -50.0, Vec3::new(1e-4, -50.0, 0.0), Vec3::new(1e-4, -50.0, 1e-4), Vec3::new(0.0, -50.0, 1e-4)]); (m.v, m.i) }

/// The meshes of every roof in the game, `LOOKS` per house.
pub fn meshes(p: &Project) -> Vec<(Vec<Vertex>, Vec<u32>)> { *RANGE.lock().unwrap() = (first_mesh(p), (p.world.houses.len() * LOOKS) as u32); let night = p.environment.as_ref().is_some_and(|e| crate::environment::nightness(e) > 0.3); p.world.houses.iter().enumerate().flat_map(|(k, h)| parts(h, k as i32 + 1, night)).map(|x| x.mesh).collect() }
/// Things to put in the world for them: where the land lifts them to, and how they are drawn.
pub fn things(p: &Project) -> Vec<(f32, crate::ecs::Renderable)> { let first = first_mesh(p); p.world.houses.iter().enumerate().flat_map(|(k, h)| { let lift = if p.world.open { crate::terrain::height(h.at[0], h.at[2]) } else { 0.0 };
    looks(h).into_iter().enumerate().map(move |(j, (s, color, glow))| (lift, crate::ecs::Renderable { mesh_id: first + (k * LOOKS + j) as u32, material_id: if glow { crate::material::GLOW_MATERIAL } else { s.material() }, color })) }).collect() }
static RANGE: std::sync::Mutex<(u32, u32)> = std::sync::Mutex::new((0, 0));
/// Roofs are never simplified: merging neighbouring slates would leave holes.
pub fn is_roof(mesh: u32) -> bool { let (a, n) = *RANGE.lock().unwrap(); mesh >= a && mesh < a + n }
/// Number of the first roof mesh: roofs follow the game's shape recipes, so the number depends on the project alone.
pub fn first_mesh(p: &Project) -> u32 { crate::sdfmodel::FIRST_MODEL_MESH + 2 * p.models.len() as u32 }

#[cfg(test)]
mod tests {
    use super::*;
    fn house(extra: &str) -> HouseSpec { let mut v = serde_json::json!({ "at": [3, 0, -2], "cell": 1.25, "plan": ["###W####W###", "#..........#", "W..........W", "#..........#", "#..........#", "####D#######"] }); v["covering"] = extra.into(); v["timber"] = (extra == "thatch").into(); serde_json::from_value(v).unwrap() }
    fn area_up(x: &Part) -> f32 { x.mesh.1.chunks(3).map(|t| { let p = |k: usize| Vec3::from(x.mesh.0[t[k] as usize].pos); let n = (p(1) - p(0)).cross(p(2) - p(0)); (n.y * 0.5).max(0.0) }).sum() }
    #[test] fn slates_cover_the_whole_house_and_hang_over_its_walls() { for s in ["slate", "clay", "shingle", "thatch"] { let h = house(s); let p = parts(&h, 1, true); assert_eq!(p.len(), LOOKS); let (w, d) = (11.0 * 1.25, 5.0 * 1.25); let got: f32 = p[..3].iter().map(area_up).sum(); assert!(got > w * d, "{s}: {got} m2 of cover over {} m2", w * d);
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for v in p[..3].iter().flat_map(|x| &x.mesh.0).filter(|v| v.pos[1] > -10.0) { lo = lo.min(Vec3::from(v.pos)); hi = hi.max(Vec3::from(v.pos)); } assert!(lo.x < 3.0 - w * 0.5 - 0.3 && hi.x > 3.0 + w * 0.5 + 0.3 && lo.z < -2.0 - d * 0.5 - 0.3 && hi.z > -2.0 + d * 0.5 + 0.3, "{s}: {lo} {hi}"); assert!(hi.y > h.height + 1.0 && hi.y < h.height * 3.0); } }
    #[test] fn faces_point_outwards_and_numbers_are_sane() { for s in ["slate", "clay", "shingle", "thatch", "flat"] { for x in parts(&house(s), 2, false) { assert!(x.mesh.1.len() < 400_000); for t in x.mesh.1.chunks(3) { let v = |k: usize| &x.mesh.0[t[k] as usize]; let (a, b, c) = (Vec3::from(v(0).pos), Vec3::from(v(1).pos), Vec3::from(v(2).pos)); assert!(a.is_finite()); let n = (b - a).cross(c - a); if n.length() > 1e-9 { assert!(n.normalize().dot(Vec3::from(v(0).normal)) > 0.9); } } } }
        // A box's faces look away from its middle, whichever way the house is turned.
        for along_x in [true, false] { let f = Frame { c: Vec3::ZERO, along_x }; let mut m = Mesh::default(); m.block(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0), f.turn(Mat3::from_rotation_x(0.4)), false); for v in &m.v { assert!(Vec3::from(v.pos).dot(Vec3::from(v.normal)) > 0.0); } } }
    #[test] fn the_same_house_is_always_the_same() { let (a, b) = (parts(&house("slate"), 1, true), parts(&house("slate"), 1, true)); for (x, y) in a.iter().zip(&b) { assert_eq!(x.mesh.1, y.mesh.1); assert!(x.mesh.0.iter().zip(&y.mesh.0).all(|(p, q)| p.pos == q.pos)); } }
}
