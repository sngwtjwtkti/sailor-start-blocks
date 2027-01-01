//! Cloth in the running game: flags on poles, curtains and banners, capes on people. Position-based dynamics (XPBD) on a grid, stepped with the game's fixed tick so it
//! replays exactly; wind, gravity, the ground, and every person nearby push it. Each piece owns one GPU mesh whose vertices are rewritten every frame.
use crate::mesh::Vertex;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::{atomic::{AtomicU32, Ordering}, Mutex};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClothSpec {
    /// flag: held along one side edge (a pole); curtain: held along its top edge (banners, awnings, laundry).
    pub kind: Kind,
    /// Width and height in metres, up to 8.
    pub size: [f32; 2],
    #[serde(default = "d_white")] pub color: [f32; 3],
    /// Second colour for stripes. Omit for plain cloth.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub stripe: Option<[f32; 3]>,
    /// Silk 0.3, cotton 1, canvas 3: heavier cloth answers the wind less.
    #[serde(default = "d_one")] pub weight: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum Kind { Flag, Curtain, Cape }
fn d_white() -> [f32; 3] { [0.9, 0.9, 0.88] }
fn d_one() -> f32 { 1.0 }

/// How many pieces a game may show at once; each has a mesh slot of its own.
pub const MAX_PIECES: usize = 16; const N: usize = 15; // grid points per side
static FIRST: AtomicU32 = AtomicU32::new(u32::MAX);
static FRAMES: Mutex<Vec<(u32, Vec<Vertex>)>> = Mutex::new(Vec::new());
/// Empty meshes the cloth is written into. `first` is the slot of the first one.
pub fn slots(p: &crate::game::Project, first: u32) -> Vec<(Vec<Vertex>, Vec<u32>)> {
    let used = p.templates.values().any(|t| t.cloth.is_some()) || p.player.cape.is_some(); FIRST.store(if used { first } else { u32::MAX }, Ordering::Relaxed); if !used { return vec![]; }
    let v = vec![Vertex { pos: [0.0; 3], normal: [0.0, 1.0, 0.0], uv: [0.0; 2], tangent: [1.0, 0.0, 0.0, 1.0], joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }; N * N * 2]; let mut i: Vec<u32> = vec![];
    for s in 0..2u32 { for y in 0..N as u32 - 1 { for x in 0..N as u32 - 1 { let a = s * (N * N) as u32 + y * N as u32 + x; let b = a + N as u32; if s == 0 { i.extend([a, b, a + 1, a + 1, b, b + 1]); } else { i.extend([a, a + 1, b, a + 1, b + 1, b]); } } } }
    (0..MAX_PIECES).map(|_| (v.clone(), i.clone())).collect()
}
pub fn mesh_of(slot: usize) -> Option<u32> { let f = FIRST.load(Ordering::Relaxed); (f != u32::MAX && slot < MAX_PIECES).then(|| f + slot as u32) }
/// Vertices written since the last frame, for the renderer to upload.
pub fn take_frames() -> Vec<(u32, Vec<Vertex>)> { std::mem::take(&mut *FRAMES.lock().unwrap()) }

/// A round obstacle: a capsule from `a` to `b`.
#[derive(Clone, Copy, Debug)] pub struct Body { pub a: Vec3, pub b: Vec3, pub r: f32 }
#[derive(Clone, Debug)]
pub struct Cloth { pub spec: ClothSpec, p: Vec<Vec3>, q: Vec<Vec3>, links: Vec<(u16, u16, f32, f32)>, pins: Vec<(u16, Vec3)>, t: f32, pub slot: usize, /// A cape stays on this side of the back: (a point on it, outward direction).
    pub behind: Option<(Vec3, Vec3)> }

impl Cloth {
    /// `rest` maps cloth coordinates (0..1 across, 0..1 down) to where the cloth starts.
    pub fn new(spec: ClothSpec, slot: usize, rest: &dyn Fn(f32, f32) -> Vec3) -> Self {
        let p: Vec<Vec3> = (0..N * N).map(|i| rest((i % N) as f32 / (N - 1) as f32, (i / N) as f32 / (N - 1) as f32)).collect(); let (w, h) = (spec.size[0], spec.size[1]); let at = |x: usize, y: usize| (y * N + x) as u16; let mut links = vec![];
        let len = |a: (usize, usize), b: (usize, usize)| { let d = ((a.0 as f32 - b.0 as f32) * w, (a.1 as f32 - b.1 as f32) * h); (d.0 * d.0 + d.1 * d.1).sqrt() / (N - 1) as f32 };
        // A light flag droops along the diagonal; a cape or banner is cut and lined to keep its width.
        let (shear, across) = if spec.kind == Kind::Flag { (4e-4, 1.5e-3) } else { (3e-5, 5e-5) };
        for y in 0..N { for x in 0..N { for (dx, dy, soft) in [(1i32, 0i32, 0.0f32), (0, 1, 0.0), (1, 1, shear), (-1, 1, shear), (2, 0, across), (0, 2, 1.5e-3)] { let (u, v) = (x as i32 + dx, y as i32 + dy); if u < 0 || u >= N as i32 || v >= N as i32 { continue; } let b = (u as usize, v as usize); links.push((at(x, y), at(b.0, b.1), len((x, y), b), soft)); } } }
        let pins = match spec.kind { Kind::Flag => (0..N).map(|y| at(0, y)).collect::<Vec<_>>(), Kind::Curtain | Kind::Cape => (0..N).map(|x| at(x, 0)).collect() }.into_iter().map(|i| (i, p[i as usize])).collect();
        Self { spec, q: p.clone(), p, links, pins, t: slot as f32 * 1.7, slot, behind: None }
    }
    /// Moves the held edge: `f(k)` for k in 0..1 along it.
    pub fn hold(&mut self, f: &dyn Fn(f32) -> Vec3) { let n = self.pins.len() as f32 - 1.0; for (k, pin) in self.pins.iter_mut().enumerate() { pin.1 = f(k as f32 / n); } let far = self.p[self.pins[0].0 as usize].distance(self.pins[0].1); if far > 2.0 { let d = self.pins[0].1 - self.p[self.pins[0].0 as usize]; for x in self.p.iter_mut().chain(self.q.iter_mut()) { *x += d; } } }
    pub fn step(&mut self, dt: f32, wind: Vec3, bodies: &[Body], ground: &dyn Fn(f32, f32) -> f32) {
        if !(dt > 0.0) { return; } self.t += dt; const SUB: usize = 3; let h = dt / SUB as f32; let mass = self.spec.weight.clamp(0.1, 10.0); let n = N * N;
        for _ in 0..SUB {
            // Wind acts on each cell by how squarely it faces the flow; slow gusts plus a travelling ripple keep it alive.
            let mut push = vec![Vec3::ZERO; n];
            for y in 0..N - 1 { for x in 0..N - 1 { let (a, b, c) = (y * N + x, y * N + x + 1, (y + 1) * N + x); let m = (self.p[b] - self.p[a]).cross(self.p[c] - self.p[a]); let area = m.length(); if area < 1e-9 { continue; } let m = m / area; let gust = 1.0 + 0.45 * (self.t * 1.3 + self.p[a].x * 0.4).sin() + 0.3 * (self.t * 4.7 + self.p[a].x * 1.9 + self.p[a].z * 1.3 + self.p[a].y * 0.9).sin();
                let v = (self.p[a] - self.q[a]) / h; let rel = wind * gust - v; let f = m * rel.dot(m) * 0.9 / mass; for k in [a, b, c, (y + 1) * N + x + 1] { push[k] += f * 0.25; } } }
            for i in 0..n { let v = (self.p[i] - self.q[i]) * (1.0 - 0.9 * h); self.q[i] = self.p[i]; self.p[i] += v.clamp_length_max(0.25) + (Vec3::Y * -9.81 + push[i] * 14.0) * h * h; }
            for (i, at) in &self.pins { self.p[*i as usize] = *at; } let pinned = |i: u16| self.pins.iter().any(|p| p.0 == i); let w: Vec<f32> = (0..n as u16).map(|i| if pinned(i) { 0.0 } else { 1.0 }).collect();
            for _ in 0..5 { for &(a, b, l, soft) in &self.links { let (a, b) = (a as usize, b as usize); let d = self.p[b] - self.p[a]; let len = d.length(); let ws = w[a] + w[b]; if len < 1e-6 || ws == 0.0 { continue; } let s = d * ((len - l) / (len * (ws + soft / (h * h)))); self.p[a] += s * w[a]; self.p[b] -= s * w[b]; } }
            for i in 0..n { if w[i] == 0.0 { continue; } let mut p = self.p[i];
                for b in bodies { let ab = b.b - b.a; let t = ((p - b.a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0); let c = b.a + ab * t; let d = p - c; let l = d.length(); if l < b.r { p = c + d / l.max(1e-5) * b.r; self.q[i] = self.q[i].lerp(p, 0.35); } }
                if let Some((c, out)) = self.behind { let d = (p - c).dot(out); if d < 0.0 { p -= out * d; self.q[i] = self.q[i].lerp(p, 0.5); } }
                let g = ground(p.x, p.z) + 0.012; if p.y < g { p.y = g; self.q[i] = self.q[i].lerp(p, 0.6); } self.p[i] = p; }
        }
        if self.p.iter().any(|x| !x.is_finite()) { self.p = self.pins.iter().cycle().take(n).map(|p| p.1).collect(); self.q = self.p.clone(); }
    }
    pub fn points(&self) -> &[Vec3] { &self.p }
    /// Hands this frame's surface (both sides, a little apart) to the renderer. Painted vertices: colour travels with the cloth.
    pub fn publish(&self) -> Option<u32> {
        let id = mesh_of(self.slot)?; let mut nrm = vec![Vec3::ZERO; N * N]; for y in 0..N - 1 { for x in 0..N - 1 { let (a, b, c, d) = (y * N + x, y * N + x + 1, (y + 1) * N + x, (y + 1) * N + x + 1); let m = (self.p[d] - self.p[a]).cross(self.p[c] - self.p[b]); for k in [a, b, c, d] { nrm[k] -= m; } } }
        let lin = |c: [f32; 3]| c.map(|x| x.max(0.0).powf(2.2)); let (base, alt) = (lin(self.spec.color), lin(self.spec.stripe.unwrap_or(self.spec.color))); let mut v = Vec::with_capacity(N * N * 2);
        for s in [1.0f32, -1.0] { for i in 0..N * N { let m = nrm[i].normalize_or(Vec3::Z) * s; let band = (i / N) * 7 / N; let c = if band % 2 == 1 { alt } else { base }; v.push(Vertex { pos: (self.p[i] + m * 0.003).into(), normal: m.into(), uv: [1.0, crate::character::PAINTED], tangent: [c[0], c[1], c[2], 0.85], joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }); } }
        let mut f = FRAMES.lock().unwrap(); f.retain(|x| x.0 != id); f.push((id, v)); Some(id)
    }
    pub fn item(&self) -> Option<crate::sim::DrawItem> { self.publish().map(|id| crate::sim::DrawItem { mesh_id: id, material_id: 1, model: Mat4::IDENTITY, color: [1.0; 4], skin: vec![] }) }
}
pub fn is_cloth_mesh(id: u32) -> bool { let f = FIRST.load(Ordering::Relaxed); f != u32::MAX && id >= f && id < f + MAX_PIECES as u32 }

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(kind: Kind) -> ClothSpec { ClothSpec { kind, size: [1.6, 1.0], color: [0.8, 0.1, 0.1], stripe: None, weight: 1.0 } }
    fn flag() -> Cloth { Cloth::new(spec(Kind::Flag), 0, &|u, v| Vec3::new(u * 1.6, 3.0 - v, 0.02 * (u * 9.0).sin())) }
    const DT: f32 = 1.0 / 60.0;
    #[test] fn a_flag_hangs_without_wind_and_flies_with_it() {
        let tip = |w: Vec3| { let mut c = flag(); for _ in 0..300 { c.step(DT, w, &[], &|_, _| 0.0); } c.points()[N * (N / 2) + N - 1] }; let (still, blown) = (tip(Vec3::ZERO), tip(Vec3::new(9.0, 0.0, 1.0)));
        assert!(still.x < 0.9 && still.y < 2.2, "hangs: {still}"); assert!(blown.x > 1.2 && blown.y > still.y + 0.3, "flies: {blown}");
    }
    #[test] fn cloth_keeps_its_size_and_never_enters_a_body_or_the_ground() {
        let mut c = Cloth::new(spec(Kind::Curtain), 0, &|u, v| Vec3::new(u * 1.6 - 0.8, 1.2 - v, 0.0)); let mut lowest = 9.0f32; for i in 0..400 { let x = -2.0 + i as f32 * 0.01; let b = Body { a: Vec3::new(0.0, 0.3, x), b: Vec3::new(0.0, 1.5, x), r: 0.25 }; c.step(DT, Vec3::new(0.0, 0.0, 2.0), &[b], &|_, _| 0.4);
            for p in c.points() { let d = Vec3::new(p.x, 0.0, p.z - x).length(); if p.y < 1.1 { assert!(d > 0.20 || p.y > 1.19, "step {i}: inside the body by {}", 0.25 - d); } lowest = lowest.min(p.y); } } assert!(lowest > 0.35, "through the floor: {lowest}");
        for &(a, b, l, soft) in &c.links { if soft == 0.0 { let d = c.p[a as usize].distance(c.p[b as usize]); assert!(d < l * 1.12 + 0.01, "stretched {d} from {l}"); } }
    }
    #[test] fn cloth_replays_exactly() { let go = || { let mut c = flag(); for _ in 0..200 { c.step(DT, Vec3::new(5.0, 0.0, 2.0), &[], &|_, _| 0.0); } c.p.iter().map(|p| p.x.to_bits()).collect::<Vec<_>>() }; assert_eq!(go(), go()); }
}
