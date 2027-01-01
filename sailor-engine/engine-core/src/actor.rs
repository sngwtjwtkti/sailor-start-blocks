//! Game-ready actors: one skinned mesh holding body, sewn garments, hair, brows, lashes, eyes and shoes (baked by `tools/actors/bake_actor.py`).
//! This is the bridge between the character lab and the games: a project names an actor (`player.character`), the renderer uploads it, and and
//! `actormotion` moves its 53 bones with captured human motion.
use crate::mesh::Vertex;
use glam::{Mat4, Quat, Vec3};
use std::sync::{atomic::{AtomicU32, Ordering}, Arc, Mutex};

#[derive(Clone, Debug, serde::Deserialize)]
struct BoneDef { name: String, parent: Option<usize>, head: [f32; 3], tail: [f32; 3] }
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Part { pub name: String, pub verts: usize, pub tris: usize }
#[derive(Clone, Debug, serde::Deserialize)]
struct Header { name: String, bones: Vec<BoneDef>, verts: usize, tris: usize, parts: Vec<Part> }

#[derive(Clone, Debug)]
pub struct Actor { pub name: String, pub vertices: Vec<Vertex>, pub indices: Vec<u32>, pub parts: Vec<Part>, names: Vec<String>, parent: Vec<Option<usize>>, head: Vec<Vec3>, curl: Vec<Quat>, hip: usize, thigh: [usize; 2], calf: [usize; 2], foot: [usize; 2], leg: f32 }

/// Actors that ship with the engine.
pub const BUILT_IN: [&str; 1] = ["ava"];
const STRIDE: usize = 36;
const MAX_VERTS: usize = 400_000;
/// Mesh slots of the actors a game uses: first slot and how many (0 = none). They sit right after the game's own shape recipes.
static FIRST: AtomicU32 = AtomicU32::new(0);
static COUNT: AtomicU32 = AtomicU32::new(0);
static CAST: Mutex<Vec<String>> = Mutex::new(vec![]);
static STORE: Mutex<Vec<(String, Arc<Actor>)>> = Mutex::new(vec![]);
pub fn is_actor_mesh(id: u32) -> bool { let f = FIRST.load(Ordering::Relaxed); id >= f && id < f + COUNT.load(Ordering::Relaxed) }

impl Actor {
    pub fn parse(b: &[u8]) -> Result<Self, String> {
        let u = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize).ok_or("actor file is cut short".to_string());
        if b.get(..4) != Some(b"SACT") || u(4)? != 1 { return Err("not a version 1 .actor file".into()); }
        let hl = u(8)?; let h: Header = serde_json::from_slice(b.get(12..12usize.saturating_add(hl)).ok_or("actor header is cut short")?).map_err(|e| format!("actor header: {e}"))?;
        if h.verts == 0 || h.verts > MAX_VERTS || h.tris == 0 || h.tris > MAX_VERTS * 3 || h.bones.is_empty() || h.bones.len() > 255 { return Err("actor size is out of range".into()); }
        let vo = 12 + hl; let io = vo + h.verts * STRIDE; if b.len() != io + h.tris * 12 { return Err(format!("actor file is {} bytes, its header says {}", b.len(), io + h.tris * 12)); }
        if h.bones.iter().enumerate().any(|(i, x)| x.parent.is_some_and(|p| p >= i)) { return Err("actor bones are out of order".into()); }
        let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap()); let s = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]) as f32 / 32767.0;
        let mut vertices = Vec::with_capacity(h.verts);
        for k in 0..h.verts { let o = vo + k * STRIDE;
            let pos = [f(o), f(o + 4), f(o + 8)]; let j = [0, 1, 2, 3].map(|i| b[o + 28 + i] as u32);
            if pos.iter().any(|x| !x.is_finite()) || j.iter().any(|x| *x as usize >= h.bones.len()) { return Err(format!("actor vertex {k} is invalid")); }
            let region = b[o + 18] as i8 as f32;
            vertices.push(Vertex { pos, normal: [s(o + 12), s(o + 14), s(o + 16)], uv: [region, if region < 0.0 { 0.0 } else { crate::character::PAINTED }], tangent: [s(o + 20), s(o + 22), s(o + 24), s(o + 26)],
                joints: j, weights: [0, 1, 2, 3].map(|i| b[o + 32 + i] as f32 / 255.0) }); }
        let indices: Vec<u32> = b[io..].chunks_exact(4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).collect();
        if indices.iter().any(|i| *i as usize >= h.verts) { return Err("actor triangle points outside the mesh".into()); }
        let names: Vec<String> = h.bones.iter().map(|x| x.name.clone()).collect(); let head: Vec<Vec3> = h.bones.iter().map(|x| x.head.into()).collect(); let tail: Vec<Vec3> = h.bones.iter().map(|x| x.tail.into()).collect();
        let at = |n: &str| names.iter().position(|x| x == n).ok_or(format!("actor has no bone `{n}`"));
        let pair = |n: &str| Ok::<_, String>([at(&format!("{n}_l"))?, at(&format!("{n}_r"))?]); let (thigh, calf, foot) = (pair("thigh")?, pair("calf")?, pair("foot")?);
        let leg = head[thigh[0]].distance(head[calf[0]]) + head[calf[0]].distance(head[foot[0]]);
        // Relaxed hands: every finger joint bends a little toward the palm, more toward the little finger. The bend axis is the knuckle line.
        let mut curl = vec![Quat::IDENTITY; names.len()];
        for s in ["l", "r"] { if let (Ok(a), Ok(z), Ok(tip), Ok(th)) = (at(&format!("index_01_{s}")), at(&format!("pinky_01_{s}")), at(&format!("middle_02_{s}")), at(&format!("thumb_02_{s}"))) {
            let knuckles = (head[z] - head[a]).normalize_or(Vec3::Z); let along = (head[tip] - head[at(&format!("middle_01_{s}"))?]).normalize_or(Vec3::NEG_Y); let palm = { let n = knuckles.cross(along); if n.dot(tail[th] - head[a]) < 0.0 { -n } else { n } };
            let axis = along.cross(palm).normalize_or(Vec3::X);
            for (f, more) in [("index", 0.8f32), ("middle", 1.0), ("ring", 1.15), ("pinky", 1.3)] { for (j, deg) in [("01", 22.0f32), ("02", 30.0), ("03", 20.0)] { if let Ok(b) = at(&format!("{f}_{j}_{s}")) { curl[b] = Quat::from_axis_angle(axis, (deg * more).to_radians()); } } }
            for j in ["02", "03"] { if let Ok(b) = at(&format!("thumb_{j}_{s}")) { curl[b] = Quat::from_axis_angle(axis, 0.22); } } } }
        Ok(Self { name: h.name, vertices, indices, parts: h.parts, parent: h.bones.iter().map(|x| x.parent).collect(), hip: at("pelvis")?, names, head, curl, thigh, calf, foot, leg })
    }
    pub fn bones(&self) -> usize { self.names.len() }
    pub fn bone(&self, n: &str) -> Option<usize> { self.names.iter().position(|x| x == n) }
    pub fn motion_name(&self) -> &str { "human" }
    pub fn foot(&self, k: usize) -> usize { self.foot[k] }
    pub fn head(&self, b: usize) -> Vec3 { self.head[b] }
    pub fn pelvis(&self) -> usize { self.hip }
    pub fn leg(&self) -> f32 { self.leg }
    pub fn head_at(&self, at: &[Vec3], k: usize) -> Vec3 { at[self.thigh[k]] }
    /// Spreads the captured bones' global rotations over the whole skeleton (fingers ride on the hand, relaxed). Also returns the pelvis rest position.
    pub fn global(&self, bones: &[String], q: &[Quat]) -> (Vec<Quat>, Vec3) {
        let mut rot = vec![Quat::IDENTITY; self.names.len()];
        for i in 0..rot.len() { rot[i] = match bones.iter().position(|b| *b == self.names[i]) { Some(k) => q[k], None => self.parent[i].map_or(Quat::IDENTITY, |p| rot[p]) * self.curl[i] }; }
        (rot, self.head[self.hip])
    }
    /// Bone positions for these rotations, with the pelvis at `hip`.
    pub fn place(&self, rot: &[Quat], hip: Vec3) -> Vec<Vec3> {
        let mut at = vec![Vec3::ZERO; rot.len()];
        for i in 0..rot.len() { at[i] = if i == self.hip { hip } else { match self.parent[i] { None => self.head[i], Some(p) => at[p] + rot[p] * (self.head[i] - self.head[p]) } }; }
        at
    }
    /// Two-bone leg solve: the ankle goes to `goal`, the knee keeps bending the way it already does, the foot keeps its own rotation.
    pub fn solve_leg(&self, rot: &mut [Quat], at: &[Vec3], k: usize, goal: Vec3) {
        let (t, c, f) = (self.thigh[k], self.calf[k], self.foot[k]); let (h, kn, an) = (at[t], at[c], at[f]); let (l1, l2) = (self.head[t].distance(self.head[c]), self.head[c].distance(self.head[f]));
        let v = goal - h; let d = v.length().clamp((l1 - l2).abs() + 0.02, (l1 + l2) * 0.9985); let u = v.normalize_or(Vec3::NEG_Y);
        let b = kn - h; let fwd = rot[self.hip] * Vec3::NEG_Z; let bend = (b - u * b.dot(u)) + fwd * 0.03; let bend = (bend - u * bend.dot(u)).normalize_or(fwd); // a straight leg still knows which way the knee goes
        let x = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d); let y = (l1 * l1 - x * x).max(0.0).sqrt(); let k2 = h + u * x + bend * y; let a2 = h + u * d;
        rot[t] = (Quat::from_rotation_arc((kn - h).normalize_or(Vec3::NEG_Y), (k2 - h).normalize_or(Vec3::NEG_Y)) * rot[t]).normalize();
        rot[c] = (Quat::from_rotation_arc((an - kn).normalize_or(Vec3::NEG_Y), (a2 - k2).normalize_or(Vec3::NEG_Y)) * rot[c]).normalize();
    }
    pub fn skin(&self, rot: &[Quat], at: &[Vec3]) -> Vec<Mat4> { (0..rot.len()).map(|i| Mat4::from_rotation_translation(rot[i], at[i]) * Mat4::from_translation(-self.head[i])).collect() }
}

/// Reads `<name>.<ext>` from SAILOR_ACTORS or the engine's own actor folder (native builds; the browser hands files over with `provide`).
pub fn file(name: &str, ext: &str) -> Result<Vec<u8>, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return Err(format!("`{name}` is not an actor name")); }
    #[cfg(not(target_arch = "wasm32"))] {
        let dir = crate::envx::var("SAILOR_ACTORS").ok(); let dirs = [dir.as_deref().unwrap_or("assets/actors"), "assets/actors", "sailor-engine/engine-core/assets/actors", concat!(env!("CARGO_MANIFEST_DIR"), "/assets/actors")];
        for d in dirs { if let Ok(b) = std::fs::read(format!("{d}/{name}.{ext}")) { return Ok(b); } }
    }
    Err(format!("no {ext} file called `{name}`"))
}
/// Registers an actor from bytes (the web player fetches the file; tests pass it directly).
pub fn provide(name: &str, bytes: &[u8]) -> Result<Arc<Actor>, String> {
    let a = Arc::new(Actor::parse(bytes)?); let mut s = STORE.lock().unwrap(); s.retain(|x| x.0 != name); s.push((name.into(), a.clone())); Ok(a)
}
/// A registered actor, or `<name>.actor` from disk on native builds.
pub fn load(name: &str) -> Result<Arc<Actor>, String> {
    if let Some(a) = STORE.lock().unwrap().iter().find(|x| x.0 == name) { return Ok(a.1.clone()); }
    provide(name, &file(name, "actor")?)
}
/// Every actor a project names, each once: the player first, then templates in name order.
pub fn cast(p: &crate::game::Project) -> Vec<String> {
    let mut v: Vec<String> = vec![]; for n in p.player.character.iter().chain(p.templates.values().filter_map(|t| t.character.as_ref())) { if !v.contains(n) { v.push(n.clone()); } } v
}
/// The game's own meshes: its shape recipes, then its actors. Call once before the renderer is built.
pub fn game_meshes(p: &crate::game::Project) -> Vec<(Vec<Vertex>, Vec<u32>)> {
    let mut m = crate::sdfmodel::game_meshes(&p.models); let mut names = vec![]; FIRST.store(crate::sdfmodel::FIRST_MODEL_MESH + m.len() as u32, Ordering::Relaxed);
    for n in cast(p) { match load(&n) { Ok(a) => { m.push((a.vertices.clone(), a.indices.clone())); names.push(n); } Err(e) => eprintln!("{e}; using the plain shape") } }
    COUNT.store(names.len() as u32, Ordering::Relaxed); *CAST.lock().unwrap() = names; m
}
/// GPU mesh slot of a loaded actor.
pub fn mesh_of(name: &str) -> Option<u32> { CAST.lock().unwrap().iter().position(|n| n == name).map(|i| FIRST.load(Ordering::Relaxed) + i as u32) }

#[cfg(test)]
mod tests {
    use super::*;
    fn ava() -> Arc<Actor> { load("ava").expect("the built-in actor loads") }
    #[test] fn the_actor_is_a_dressed_person() {
        let a = ava(); let (lo, hi) = a.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), v| (l.min(v.pos.into()), h.max(v.pos.into())));
        assert!(lo.y.abs() < 0.01, "stands on the ground: {lo}"); assert!((1.6..1.95).contains(&hi.y), "height {hi}"); assert_eq!(a.bones(), 53);
        for n in ["body", "hair", "eyes", "eyebrows", "shoes", "slim_pants"] { assert!(a.parts.iter().any(|p| p.name == n), "missing {n}"); }
        assert!(a.vertices.iter().all(|v| (v.weights.iter().sum::<f32>() - 1.0).abs() < 1e-4));
    }
    #[test] fn broken_files_are_refused_not_crashed_on() {
        let good = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/actors/ava.actor")).unwrap();
        assert!(Actor::parse(&good[..good.len() - 7]).is_err()); assert!(Actor::parse(b"SACT").is_err()); assert!(Actor::parse(&[]).is_err());
        let mut bad = good.clone(); let n = bad.len(); bad[n - 1] = 0xff; assert!(Actor::parse(&bad).is_err(), "index out of range"); assert!(load("../secret").is_err());
    }
}
