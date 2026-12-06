//! Shape recipes: any object as a small tree of primitives and operations, meshed by the engine (surface nets, so every
//! model is a closed 2-manifold). The Horizon model writes these in the project JSON (`models`), so a game can contain a
//! skyscraper, a robot, an ice spire or a frozen waterfall without the engine knowing any of them in advance.
//!
//! A model lives in a build volume: x and z from -half to +half, y from 0 (the ground) up to `height`. Everything is in metres.
//! Distances are approximate for the stretchy operations (taper, twist, noise): the mesh is the zero set, which is exactly what is wanted.
use crate::mesh::Vertex;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Where custom models start in the renderer's mesh list (after the built-in meshes, ending with the log at 19). Each model takes two ids: body, then lights.
pub const FIRST_MODEL_MESH: u32 = 20;
pub const MAX_NODES: usize = 400;
pub const MAX_DEPTH: usize = 24;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Detail { Low, #[default] Normal, High }

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Axis { X, Z }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSpec {
    /// Half-size of the build volume on x and z, in metres (max 60).
    pub half: [f32; 2],
    /// Height of the build volume above the ground, in metres (max 120).
    pub height: f32,
    pub shape: Node,
    /// How finely to sample: low (small, blocky), normal, high (smooth, heavy). The triangle cap still applies.
    #[serde(default)] pub detail: Detail,
    /// Triangle cap (default 14000, max 60000): the sampling is coarsened until the mesh fits.
    #[serde(default)] pub max_tris: Option<u32>,
    /// Sampling step in metres (0.008..2) for fine detail such as window panes; features should be at least two steps thick. Overrides `detail`.
    #[serde(default)] pub step: Option<f32>,
    /// Parts of the same object that give off light (lit windows, neon tubes, robot eyes, lava cracks), drawn emissive in their own colour.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub lights: Option<Lights>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lights {
    pub shape: Node,
    /// Light colour 0..1 per channel.
    pub color: [f32; 3],
    /// Brightness, 0.2..20 (1 = bright paint, 4+ = neon that blooms).
    #[serde(default = "d_glow")] pub glow: f32,
}
fn d_glow() -> f32 { 4.0 }

/// One node of a shape recipe. Primitives are centred on the origin; wrap them in `move` to place them.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
pub enum Node {
    /// Box with half-extents; `round` softens the edges.
    Box { half: [f32; 3], #[serde(default)] round: f32 },
    Sphere { r: f32 },
    Ellipsoid { radii: [f32; 3] },
    /// Upright cylinder (axis Y) of radius `r` and half-height `half_h`.
    Cylinder { r: f32, half_h: f32 },
    /// Upright cone: radius `r` at the bottom, a point at the top.
    Cone { r: f32, half_h: f32 },
    Capsule { a: [f32; 3], b: [f32; 3], r: f32 },
    /// Ring lying flat (axis Y): `big` is the ring radius, `small` the tube radius.
    Torus { big: f32, small: f32 },
    /// Everything in `of`, optionally blended smoothly (`smooth` = blend distance in metres).
    Union { of: Vec<Node>, #[serde(default)] smooth: f32 },
    /// `from` with every shape in `cut` carved out of it (windows, doorways, hollows).
    Subtract { from: Box<Node>, cut: Vec<Node>, #[serde(default)] smooth: f32 },
    Intersect { of: Vec<Node> },
    Move { by: [f32; 3], of: Box<Node> },
    /// Euler rotation in degrees (x, then y, then z).
    Rotate { deg: [f32; 3], of: Box<Node> },
    Scale { by: f32, of: Box<Node> },
    /// Reflect across the plane x = 0 (or z = 0): write one half, get a symmetric whole.
    Mirror { axis: Axis, of: Box<Node> },
    /// Tile `of` on a grid: `count` copies spaced `step` metres apart, centred on the origin (windows, pillars, fins).
    Repeat { of: Box<Node>, step: [f32; 3], count: [u32; 3] },
    /// Narrow (or widen) toward the top: the footprint scales from 1 at the ground to `top` at the model's height.
    Taper { of: Box<Node>, top: f32 },
    /// Twist around the vertical axis by `deg_per_m` degrees per metre of height.
    Twist { of: Box<Node>, deg_per_m: f32 },
    /// Scattered patches filling roughly `keep` (0..1) of space, as blobs of about 1/freq metres: intersect with it to light some windows, patch ice, scatter rust.
    Blotch { freq: [f32; 3], keep: f32, #[serde(default)] seed: u32 },
    /// Rough surface: displace by value-noise of `amp` metres at `freq` cycles per metre (rock, ice, bark, damage).
    Noise { of: Box<Node>, amp: f32, freq: f32, #[serde(default)] seed: u32 },
}

fn v3(a: [f32; 3]) -> Vec3 { Vec3::from_array(a) }
fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ (z as u32).wrapping_mul(2246822519) ^ seed.wrapping_mul(3266489917);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177); ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}
fn vnoise(p: Vec3, seed: u32) -> f32 {
    let (i, f) = (p.floor(), p - p.floor()); let (x, y, z) = (i.x as i32, i.y as i32, i.z as i32);
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f); let h = |dx, dy, dz| hash3(x + dx, y + dy, z + dz, seed);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(l(h(0, 0, 0), h(1, 0, 0), u.x), l(h(0, 1, 0), h(1, 1, 0), u.x), u.y), l(l(h(0, 0, 1), h(1, 0, 1), u.x), l(h(0, 1, 1), h(1, 1, 1), u.x), u.y), u.z)
}

impl Node {
    /// Signed distance (approximate) from `p` to this shape; `h` is the model height, which `taper` needs.
    pub fn d(&self, p: Vec3, h: f32) -> f32 {
        match self {
            Node::Box { half, round } => { let r = round.min(half[0].min(half[1]).min(half[2])); let q = p.abs() - v3(*half) + r; q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - r }
            Node::Sphere { r } => p.length() - r,
            Node::Ellipsoid { radii } => { let r = v3(*radii); let k0 = (p / r).length(); let k1 = (p / (r * r)).length(); if k1 < 1e-9 { -r.min_element() } else { k0 * (k0 - 1.0) / k1 } }
            Node::Cylinder { r, half_h } => { let d = Vec2::new(Vec2::new(p.x, p.z).length() - r, p.y.abs() - half_h); d.x.max(d.y).min(0.0) + d.max(Vec2::ZERO).length() }
            Node::Cone { r, half_h } => { let rad = (0.5 - p.y / (2.0 * half_h)).clamp(0.0, 1.0) * r; ((Vec2::new(p.x, p.z).length() - rad) * 0.9).max(p.y.abs() - half_h) }
            Node::Capsule { a, b, r } => { let (a, b) = (v3(*a), v3(*b)); let pa = p - a; let ba = b - a; let t = (pa.dot(ba) / ba.dot(ba).max(1e-9)).clamp(0.0, 1.0); (pa - ba * t).length() - r }
            Node::Torus { big, small } => (Vec2::new(Vec2::new(p.x, p.z).length() - big, p.y)).length() - small,
            Node::Union { of, smooth } => { let mut d = f32::MAX; for n in of { let x = n.d(p, h); d = if *smooth > 1e-4 && d < f32::MAX { crate::mesh_gen::smin(d, x, *smooth) } else { d.min(x) }; } d }
            Node::Subtract { from, cut, smooth } => { let mut d = from.d(p, h); for c in cut { let x = -c.d(p, h); d = if *smooth > 1e-4 { -crate::mesh_gen::smin(-d, -x, *smooth) } else { d.max(x) }; } d }
            Node::Intersect { of } => of.iter().map(|n| n.d(p, h)).fold(f32::MIN, f32::max),
            Node::Move { by, of } => of.d(p - v3(*by), h),
            Node::Rotate { deg, of } => { let q = Quat::from_euler(glam::EulerRot::XYZ, deg[0].to_radians(), deg[1].to_radians(), deg[2].to_radians()); of.d(q.inverse() * p, h) }
            Node::Scale { by, of } => { let s = by.max(1e-3); of.d(p / s, h) * s }
            Node::Mirror { axis, of } => of.d(match axis { Axis::X => Vec3::new(p.x.abs(), p.y, p.z), Axis::Z => Vec3::new(p.x, p.y, p.z.abs()) }, h),
            Node::Repeat { of, step, count } => {
                let q = |v: f32, s: f32, n: u32| { if n <= 1 || s <= 1e-4 { v } else { let half = (n - 1) as f32 * 0.5; let c = (v / s + half).round().clamp(0.0, (n - 1) as f32); v - (c - half) * s } };
                of.d(Vec3::new(q(p.x, step[0], count[0]), q(p.y, step[1], count[1]), q(p.z, step[2], count[2])), h)
            }
            Node::Taper { of, top } => { let s = (1.0 + (top - 1.0) * (p.y / h.max(1e-3)).clamp(0.0, 1.0)).max(0.05); of.d(Vec3::new(p.x / s, p.y, p.z / s), h) * s.min(1.0) }
            Node::Twist { of, deg_per_m } => { let a = (deg_per_m * p.y).to_radians(); let (s, c) = a.sin_cos(); of.d(Vec3::new(p.x * c - p.z * s, p.y, p.x * s + p.z * c), h) }
            Node::Blotch { freq, keep, seed } => { let f = v3(*freq); let n = vnoise(p * f, *seed); (1.0 - keep.clamp(0.0, 1.0) - n) / f.max_element().max(1e-3) }
            Node::Noise { of, amp, freq, seed } => of.d(p, h) + (vnoise(p * *freq, *seed) - 0.5) * 2.0 * amp,
        }
    }
    fn walk(&self, depth: usize, count: &mut usize, deepest: &mut usize, issues: &mut Vec<String>) {
        *count += 1; *deepest = (*deepest).max(depth);
        let bad = |x: f32| !x.is_finite() || x.abs() > 500.0;
        let mut check = |ok: bool, what: &str| if !ok { issues.push(what.to_string()); };
        match self {
            Node::Box { half, round } => { check(half.iter().all(|x| *x > 0.0 && !bad(*x)) && *round >= 0.0, "box: half must be positive numbers, round >= 0"); }
            Node::Sphere { r } => check(*r > 0.0 && !bad(*r), "sphere: r must be positive"),
            Node::Ellipsoid { radii } => check(radii.iter().all(|x| *x > 0.0 && !bad(*x)), "ellipsoid: radii must be positive"),
            Node::Cylinder { r, half_h } | Node::Cone { r, half_h } => check(*r > 0.0 && *half_h > 0.0 && !bad(*r) && !bad(*half_h), "cylinder/cone: r and half_h must be positive"),
            Node::Capsule { a, b, r } => check(*r > 0.0 && a.iter().chain(b.iter()).all(|x| !bad(*x)), "capsule: r must be positive, points finite"),
            Node::Torus { big, small } => check(*big > 0.0 && *small > 0.0 && !bad(*big), "torus: big and small must be positive"),
            Node::Union { of, smooth } => { check(!of.is_empty() && *smooth >= 0.0, "union: needs at least one shape, smooth >= 0"); for n in of { n.walk(depth + 1, count, deepest, issues); } }
            Node::Subtract { from, cut, smooth } => { check(*smooth >= 0.0, "subtract: smooth >= 0"); from.walk(depth + 1, count, deepest, issues); for n in cut { n.walk(depth + 1, count, deepest, issues); } }
            Node::Intersect { of } => { check(!of.is_empty(), "intersect: needs at least one shape"); for n in of { n.walk(depth + 1, count, deepest, issues); } }
            Node::Move { by, of } => { check(by.iter().all(|x| !bad(*x)), "move: finite numbers"); of.walk(depth + 1, count, deepest, issues); }
            Node::Rotate { deg, of } => { check(deg.iter().all(|x| x.is_finite()), "rotate: finite degrees"); of.walk(depth + 1, count, deepest, issues); }
            Node::Scale { by, of } => { check(*by > 0.0 && *by < 100.0, "scale: by must be between 0 and 100"); of.walk(depth + 1, count, deepest, issues); }
            Node::Mirror { of, .. } => of.walk(depth + 1, count, deepest, issues),
            Node::Repeat { of, step, count: n } => { check(n.iter().all(|c| *c >= 1) && n.iter().map(|c| *c as u64).product::<u64>() <= 4096 && step.iter().all(|s| s.is_finite() && *s >= 0.0), "repeat: counts >= 1 (at most 4096 copies), steps >= 0"); of.walk(depth + 1, count, deepest, issues); }
            Node::Taper { of, top } => { check(*top > 0.0 && *top < 20.0, "taper: top must be between 0 and 20"); of.walk(depth + 1, count, deepest, issues); }
            Node::Twist { of, deg_per_m } => { check(deg_per_m.is_finite() && deg_per_m.abs() <= 720.0, "twist: deg_per_m within +-720"); of.walk(depth + 1, count, deepest, issues); }
            Node::Blotch { freq, keep, .. } => check(freq.iter().all(|f| *f > 0.0 && *f < 20.0) && (0.0..=1.0).contains(keep), "blotch: freq 0..20, keep 0..1"),
            Node::Noise { of, amp, freq, .. } => { check(*amp >= 0.0 && *amp < 20.0 && *freq > 0.0 && *freq < 100.0, "noise: amp in 0..20, freq in 0..100"); of.walk(depth + 1, count, deepest, issues); }
        }
    }
}

impl ModelSpec {
    /// Problems that would make this recipe unusable (empty = fine).
    pub fn issues(&self) -> Vec<String> {
        let mut out = vec![];
        if !(self.half[0] > 0.0 && self.half[1] > 0.0 && self.half[0] <= 60.0 && self.half[1] <= 60.0) { out.push("half must be 0..60 metres on both axes".into()); }
        if !(self.height > 0.0 && self.height <= 120.0) { out.push("height must be 0..120 metres".into()); }
        if let Some(s) = self.step { if !(0.008..=2.0).contains(&s) { out.push("step must be 0.008..2 metres".into()); } else if 2.0 * self.half[0] * 2.0 * self.half[1] * self.height / (s * s * s) > 8.0e6 { out.push("this step is too fine for the build volume (over 8 million samples): raise the step or shrink the volume".into()); } }
        if let Some(t) = self.max_tris { if !(500..=60000).contains(&t) { out.push("max_tris must be 500..60000".into()); } }
        let (mut count, mut deepest) = (0, 0); self.shape.walk(1, &mut count, &mut deepest, &mut out);
        if let Some(l) = &self.lights { l.shape.walk(1, &mut count, &mut deepest, &mut out); if !(0.2..=20.0).contains(&l.glow) || l.color.iter().any(|c| !(0.0..=1.0).contains(c)) { out.push("lights: glow 0.2..20, colour 0..1 per channel".into()); } }
        if count > MAX_NODES { out.push(format!("shape has {count} nodes; the limit is {MAX_NODES}")); }
        if deepest > MAX_DEPTH { out.push(format!("shape is {deepest} levels deep; the limit is {MAX_DEPTH}")); }
        out.sort(); out.dedup(); out
    }

    /// Meshes the recipe: a closed surface with smooth normals. Sampling is coarsened until it fits the triangle cap.
    pub fn build(&self) -> (Vec<Vertex>, Vec<u32>) { self.build_node(&self.shape) }
    pub fn build_node(&self, shape: &Node) -> (Vec<Vertex>, Vec<u32>) {
        let (hx, hz, h) = (self.half[0], self.half[1], self.height);
        let budget = match self.detail { Detail::Low => 40_000.0, Detail::Normal => 120_000.0, Detail::High => 300_000.0 };
        let cap = self.max_tris.unwrap_or(14_000).min(60_000) as usize;
        let mut step = self.step.unwrap_or_else(|| ((2.0 * hx * 2.0 * hz * h) / budget).cbrt()).max(0.008);
        for _ in 0..8 {
            let pad = step * 1.37; // keeps sample points off the clip planes, which would otherwise pinch the surface
            // The clip box keeps the surface off the sampling bounds, so the mesh is always closed.
            let f = |p: Vec3| shape.d(p, h).max(-p.y + 0.0037).max(p.y - h + 0.0013).max(p.x.abs() - hx + 0.0021).max(p.z.abs() - hz + 0.0017);
            let (pos, _, tris) = crate::mesh_gen::surface_nets_par(&f, Vec3::new(-hx - pad, -pad, -hz - pad), Vec3::new(hx + pad, h + pad, hz + pad), step);
            if tris.len() <= cap || step > 4.0 { let n = crate::mesh_gen::smooth_normals(&pos, &tris); return crate::mesh_gen::pack(&pos, &n, &tris); }
            step *= (tris.len() as f32 / cap as f32).sqrt().clamp(1.1, 2.0);
        }
        (vec![], vec![])
    }
}

/// Every model of a game, meshed in name order and re-centred vertically (origin at mid-height) so a collider box and its model line up.
/// Two meshes per model: the body at `FIRST_MODEL_MESH + 2i` and its lights at `+1` (a speck when it has none). Also registers the light colours.
pub fn game_meshes(models: &std::collections::BTreeMap<String, ModelSpec>) -> Vec<(Vec<Vertex>, Vec<u32>)> {
    let mut out = vec![]; let mut table = std::collections::BTreeMap::new();
    for (k, m) in models.values().enumerate() {
        let mut shift = |(mut v, i): (Vec<Vertex>, Vec<u32>)| { for x in &mut v { x.pos[1] -= m.height * 0.5; } (v, i) };
        let body = shift(m.build()); out.push(if body.1.is_empty() { speck() } else { body }); // a recipe thinner than its sampling step meshes to nothing: draw a speck, never an empty buffer
        match &m.lights {
            Some(l) => { let (v, i) = shift(m.build_node(&l.shape)); if i.is_empty() { out.push(speck()); } else { out.push((v, i)); }
                let g = l.glow.powf(1.0 / 2.2); table.insert(FIRST_MODEL_MESH + 2 * k as u32 + 1, [l.color[0] * g, l.color[1] * g, l.color[2] * g, 1.0]); }
            None => out.push(speck()),
        }
    }
    *LIGHTS.lock().unwrap() = table; out
}
fn speck() -> (Vec<Vertex>, Vec<u32>) { let p = [Vec3::ZERO, Vec3::new(1e-3, 0.0, 0.0), Vec3::new(0.0, 1e-3, 0.0)]; crate::mesh_gen::pack(&p, &[Vec3::Y; 3], &[[0, 1, 2]]) }
static LIGHTS: std::sync::Mutex<std::collections::BTreeMap<u32, [f32; 4]>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
/// If this mesh id is a model body with lights, the id and emissive colour of its light mesh.
pub fn lights_of(body_mesh: u32) -> Option<(u32, [f32; 4])> {
    if body_mesh < FIRST_MODEL_MESH || (body_mesh - FIRST_MODEL_MESH) % 2 != 0 { return None; }
    LIGHTS.lock().unwrap().get(&(body_mesh + 1)).map(|c| (body_mesh + 1, *c))
}

/// The mesh id a named model gets: models are numbered in name order after the built-in meshes, so the game rules and the renderer agree without talking.
pub fn mesh_id(models: &std::collections::BTreeMap<String, ModelSpec>, name: &str) -> Option<u32> {
    models.keys().position(|k| k == name).map(|i| FIRST_MODEL_MESH + 2 * i as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(json: &str) -> ModelSpec { serde_json::from_str(json).unwrap() }
    fn watertight(i: &[u32]) { let mut e = std::collections::HashMap::<(u32, u32), u32>::new(); for t in i.chunks(3) { for k in 0..3 { *e.entry((t[k], t[(k + 1) % 3])).or_default() += 1; } }
        let bad = e.iter().filter(|((a, b), c)| **c != 1 || e.get(&(*b, *a)) != Some(&1)).count(); assert_eq!(bad, 0, "{bad} open or non-manifold edges"); }
    const TOWER: &str = r#"{"half":[5,5],"height":30,"shape":{"t":"subtract","from":{"t":"taper","top":0.7,"of":{"t":"move","by":[0,15,0],"of":{"t":"box","half":[4,15,4],"round":0.3}}},
        "cut":[{"t":"repeat","step":[1.6,2.2,0],"count":[4,10,1],"of":{"t":"move","by":[0,3,4],"of":{"t":"box","half":[0.5,0.7,1.2]}}}]}}"#;
    #[test]
    fn a_tower_recipe_validates_meshes_and_is_watertight() {
        let m = spec(TOWER); assert!(m.issues().is_empty(), "{:?}", m.issues());
        let (v, i) = m.build(); assert!(v.len() > 500 && i.len() / 3 <= 14_000, "{} verts {} tris", v.len(), i.len() / 3);
        assert!(v.iter().all(|x| x.pos[1] >= -0.01 && x.pos[1] <= 30.01 && x.pos[0].abs() <= 5.0 && x.pos[2].abs() <= 5.0), "stays inside its volume");
        watertight(&i);
    }
    #[test]
    fn building_is_deterministic() { let m = spec(TOWER); assert_eq!(m.build().1, m.build().1); }
    #[test]
    fn bad_recipes_are_reported_in_plain_words() {
        let m = spec(r#"{"half":[5,5],"height":10,"shape":{"t":"union","of":[{"t":"sphere","r":-1},{"t":"repeat","step":[1,1,1],"count":[100,100,100],"of":{"t":"sphere","r":1}}]}}"#);
        let issues = m.issues(); assert!(issues.iter().any(|s| s.contains("sphere")) && issues.iter().any(|s| s.contains("repeat")), "{issues:?}");
        assert!(serde_json::from_str::<ModelSpec>(r#"{"half":[1,1],"height":1,"shape":{"t":"teapot"}}"#).is_err(), "unknown shape names are rejected");
        assert!(!spec(r#"{"half":[1,1],"height":999,"shape":{"t":"sphere","r":1}}"#).issues().is_empty());
    }
    #[test]
    fn the_triangle_cap_is_respected_by_coarsening() {
        let m = spec(r#"{"half":[3,3],"height":6,"max_tris":2000,"detail":"high","shape":{"t":"noise","amp":0.2,"freq":2.0,"of":{"t":"move","by":[0,3,0],"of":{"t":"sphere","r":2.5}}}}"#);
        let (_, i) = m.build(); assert!(i.len() / 3 <= 2000 && i.len() > 0, "{} tris", i.len() / 3); watertight(&i);
    }
    #[test]
    fn mirror_twist_and_torus_work() {
        let m = spec(r#"{"half":[4,4],"height":8,"shape":{"t":"union","smooth":0.3,"of":[{"t":"twist","deg_per_m":25,"of":{"t":"move","by":[0,4,0],"of":{"t":"box","half":[0.8,4,0.8]}}},{"t":"mirror","axis":"x","of":{"t":"move","by":[2,1,0],"of":{"t":"torus","big":1.0,"small":0.3}}}]}}"#);
        assert!(m.issues().is_empty()); let (v, i) = m.build(); assert!(v.len() > 200); watertight(&i);
        assert!(v.iter().any(|x| x.pos[0] < -1.0) && v.iter().any(|x| x.pos[0] > 1.0), "mirror produced both sides");
    }
    #[test]
    fn model_ids_follow_name_order() {
        let mut ms = std::collections::BTreeMap::new(); let s = spec(r#"{"half":[1,1],"height":1,"shape":{"t":"sphere","r":0.5}}"#);
        ms.insert("zeta".to_string(), s.clone()); ms.insert("alpha".to_string(), s);
        assert_eq!(mesh_id(&ms, "alpha"), Some(FIRST_MODEL_MESH)); assert_eq!(mesh_id(&ms, "zeta"), Some(FIRST_MODEL_MESH + 2)); assert_eq!(mesh_id(&ms, "nope"), None);
    }
}
