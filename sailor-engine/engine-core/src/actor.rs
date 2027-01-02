//! Game-ready actors: one skinned mesh holding body, sewn garments, hair, brows, lashes, eyes and shoes (baked by `tools/actors/bake_actor.py`).
//! This is the bridge between the character lab and the games: a project names an actor (`player.character`), the renderer uploads it, and and
//! `actormotion` moves its 53 bones with captured human motion.
use crate::mesh::Vertex;
use glam::{Mat4, Quat, Vec3};
use std::sync::{atomic::{AtomicU32, Ordering}, Arc, Mutex};

#[derive(Clone, Debug, serde::Deserialize)]
struct BoneDef { name: String, parent: Option<usize>, head: [f32; 3], tail: [f32; 3], /// Face bones only: the full turn about the left-right axis, and the full shift.
    #[serde(default)] turn: f32, #[serde(default)] shift: [f32; 3] }
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Part { pub name: String, pub verts: usize, pub tris: usize, /// Hair: vertices per ribbon.
    #[serde(default)] pub ribbon: usize }
#[derive(Clone, Debug, serde::Deserialize)]
struct Image { name: String, bytes: usize }
#[derive(Clone, Debug, serde::Deserialize)]
struct Header { name: String, bones: Vec<BoneDef>, verts: usize, tris: usize, parts: Vec<Part>, images: Vec<Image> }

#[derive(Clone, Debug)]
pub struct Actor { /// Pendulums: hair, beards and hems, and how each hangs at rest.
    pub swings: Vec<(usize, Vec3)>, pub name: String, pub vertices: Vec<Vertex>, pub indices: Vec<u32>, pub parts: Vec<Part>, /// Encoded pictures by name: skin, skin_normal, outfit, outfit_normal, atlas, atlas_normal, atlas_alpha.
    pub images: Vec<(String, Vec<u8>)>, root_of: Vec<Option<(usize, Vec3, f32)>>, names: Vec<String>, parent: Vec<Option<usize>>, head: Vec<Vec3>, curl: Vec<Quat>, /// Closed round a handle.
    fist: Vec<Quat>, hip: usize, thigh: [usize; 2], calf: [usize; 2], foot: [usize; 2], leg: f32, moves: Vec<(f32, Vec3)>, /// Eyelids, eyes, jaw, mouth corners and brows, if this file has them.
    pub face: Option<crate::face::Bones> }

/// Actors that ship with the engine.
pub const BUILT_IN: [&str; 13] = ["ava", "victor", "kofi", "mei", "walt", "nia", "leo", "bjorn", "freya", "ulf", "hakon", "sten", "monk"];
const STRIDE: usize = 36;
/// uv.y marker for surfaces that read the actor's pictures: TEXTURED + 1 = skin, + 2 = outfit, + 3 = atlas. tangent = (u, v, roughness, occlusion).
pub const TEXTURED: f32 = 4.0;
/// Pictures per actor in the texture array.
pub const LAYERS: usize = 3;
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
        if b.get(..4) != Some(b"SACT") || u(4)? != 2 { return Err("not a version 2 .actor file".into()); }
        let hl = u(8)?; let h: Header = serde_json::from_slice(b.get(12..12usize.saturating_add(hl)).ok_or("actor header is cut short")?).map_err(|e| format!("actor header: {e}"))?;
        if h.verts == 0 || h.verts > MAX_VERTS || h.tris == 0 || h.tris > MAX_VERTS * 3 || h.bones.is_empty() || h.bones.len() > 255 { return Err("actor size is out of range".into()); }
        let vo = 12 + hl; let io = vo + h.verts * STRIDE; let po = io + h.tris * 12; let total = h.images.iter().try_fold(po, |a, x| a.checked_add(x.bytes)).ok_or("actor pictures are out of range")?; if b.len() != total { return Err(format!("actor file is {} bytes, its header says {total}", b.len())); }
        if h.bones.iter().enumerate().any(|(i, x)| x.parent.is_some_and(|p| p >= i)) { return Err("actor bones are out of order".into()); }
        let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap()); let s = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]) as f32 / 32767.0;
        let mut vertices = Vec::with_capacity(h.verts);
        for k in 0..h.verts { let o = vo + k * STRIDE;
            let pos = [f(o), f(o + 4), f(o + 8)]; let j = [0, 1, 2, 3].map(|i| b[o + 28 + i] as u32);
            if pos.iter().any(|x| !x.is_finite()) || j.iter().any(|x| *x as usize >= h.bones.len()) { return Err(format!("actor vertex {k} is invalid")); }
            let region = b[o + 18] as i8 as f32;
            vertices.push(Vertex { pos, normal: [s(o + 12), s(o + 14), s(o + 16)], uv: [region, match b[o + 19] { 0 if region < 0.0 => 0.0, 0 => crate::character::PAINTED, l => TEXTURED + l.min(LAYERS as u8) as f32 }], tangent: [s(o + 20), s(o + 22), s(o + 24), s(o + 26)],
                joints: j, weights: [0, 1, 2, 3].map(|i| b[o + 32 + i] as f32 / 255.0) }); }
        let indices: Vec<u32> = b[io..po].chunks_exact(4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).collect();
        if indices.iter().any(|i| *i as usize >= h.verts) { return Err("actor triangle points outside the mesh".into()); }
        let names: Vec<String> = h.bones.iter().map(|x| x.name.clone()).collect(); let head: Vec<Vec3> = h.bones.iter().map(|x| x.head.into()).collect(); let tail: Vec<Vec3> = h.bones.iter().map(|x| x.tail.into()).collect();
        let at = |n: &str| names.iter().position(|x| x == n).ok_or(format!("actor has no bone `{n}`"));
        let pair = |n: &str| Ok::<_, String>([at(&format!("{n}_l"))?, at(&format!("{n}_r"))?]); let (thigh, calf, foot) = (pair("thigh")?, pair("calf")?, pair("foot")?);
        let leg = head[thigh[0]].distance(head[calf[0]]) + head[calf[0]].distance(head[foot[0]]);
        // Relaxed hands: every finger joint bends a little toward the palm, more toward the little finger. The bend axis is the knuckle line.
        let mut curl = vec![Quat::IDENTITY; names.len()]; let mut fist = curl.clone();
        for s in ["l", "r"] { if let (Ok(a), Ok(z), Ok(tip), Ok(th)) = (at(&format!("index_01_{s}")), at(&format!("pinky_01_{s}")), at(&format!("middle_02_{s}")), at(&format!("thumb_02_{s}"))) {
            let knuckles = (head[z] - head[a]).normalize_or(Vec3::Z); let along = (head[tip] - head[at(&format!("middle_01_{s}"))?]).normalize_or(Vec3::NEG_Y); let palm = { let n = knuckles.cross(along); if n.dot(tail[th] - head[a]) < 0.0 { -n } else { n } };
            let axis = along.cross(palm).normalize_or(Vec3::X);
            for (f, more) in [("index", 0.8f32), ("middle", 1.0), ("ring", 1.15), ("pinky", 1.3)] { for (j, deg) in [("01", 22.0f32), ("02", 30.0), ("03", 20.0)] { if let Ok(b) = at(&format!("{f}_{j}_{s}")) { curl[b] = Quat::from_axis_angle(axis, (deg * more).to_radians()); } } }
            for j in ["02", "03"] { if let Ok(b) = at(&format!("thumb_{j}_{s}")) { curl[b] = Quat::from_axis_angle(axis, 0.22); } }
            for (k, c) in curl.iter().enumerate() { if names[k].ends_with(&format!("_{s}")) { fist[k] = Quat::from_scaled_axis(c.to_scaled_axis() * 2.9); } }
            // The body is modelled with its fingers fanned out. At rest they lie almost side by side, and the thumb hangs next to the index finger.
            for f in ["index", "ring", "pinky"] { if let (Ok(b), Ok(n)) = (at(&format!("{f}_01_{s}")), at(&format!("{f}_02_{s}"))) { let d = head[n] - head[b]; let flat = (d - palm * d.dot(palm)).normalize_or(along); let close = Quat::IDENTITY.slerp(Quat::from_rotation_arc(flat, along), 0.72); curl[b] *= close; fist[b] *= close; } }
            if let (Ok(b), Ok(n)) = (at(&format!("thumb_01_{s}")), at(&format!("thumb_02_{s}"))) { let d = (head[n] - head[b]).normalize_or(along); curl[b] = Quat::IDENTITY.slerp(Quat::from_rotation_arc(d, (along * 0.9 + palm * 0.35 + d * 0.3).normalize_or(along)), 0.62); }
            // The thumb goes the other way round the handle, across the fingers.
            let handle = -knuckles; let way = { let d = (head[th] - head[a]).normalize_or(Vec3::X); if handle.cross(d).dot(along) < 0.0 { -handle } else { handle } }; for (j, r) in [("01", 0.25f32), ("02", 0.75), ("03", 0.85)] { if let Ok(b) = at(&format!("thumb_{j}_{s}")) { fist[b] = Quat::from_axis_angle(way, r); } } } }
        let ends = |b: &str| match &b[..b.len().saturating_sub(2)] { "upperarm" => Some(("lowerarm", 0.75f32)), "thigh" => Some(("calf", 0.8)), _ => None };
        let root_of = names.iter().map(|n| { let b = n.strip_suffix("_root")?; let (e, share) = ends(b)?; let i = at(b).ok()?; let c = at(&format!("{e}{}", &b[b.len() - 2..])).ok()?; Some((i, (head[c] - head[i]).try_normalize()?, share)) }).collect();
        let moves = h.bones.iter().map(|x| (x.turn, x.shift.into())).collect(); let face = crate::face::Bones::find(&|n| at(n).ok());
        let swings = (0..names.len()).filter(|b| names[*b].starts_with("swing_") && head[*b].distance(tail[*b]) > 0.01).map(|b| (b, tail[b] - head[b])).collect();
        Ok(Self { swings, moves, face, name: h.name, root_of, vertices, indices, parts: h.parts, images: { let mut o = po; h.images.into_iter().map(|x| { let d = b[o..o + x.bytes].to_vec(); o += x.bytes; (x.name, d) }).collect() }, parent: h.bones.iter().map(|x| x.parent).collect(), hip: at("pelvis")?, names, head, curl, fist, thigh, calf, foot, leg })
    }
    pub fn level(&self, l: usize) -> Vec<u32> {
        let pos: Vec<[f32; 3]> = self.vertices.iter().map(|v| v.pos).collect(); let (mut vo, mut to, mut out) = (0u32, 0usize, vec![]);
        for p in &self.parts { let tri = &self.indices[to..to + p.tris * 3]; let fine = matches!(p.name.as_str(), "teeth" | "eyelashes"); // behind closed lips, finer than a pixel
            if p.ribbon > 0 { let keep = if l == 1 { 2 } else { 4 }; out.extend(tri.chunks_exact(3).filter(|t| (t[0] - vo) as usize / p.ribbon % keep == 0).flatten().copied()); }
            else if !(fine && l == 2) { out.extend(crate::cull::cluster_lod(&pos, tri, if p.name == "eyes" { 0.002 } else if l == 1 { 0.008 } else { 0.022 })); }
            vo += p.verts as u32; to += p.tris * 3; }
        out
    }
    /// A face bone's full move: turn about the left-right axis (radians) and shift (metres).
    pub fn face_move(&self, b: usize) -> (f32, Vec3) { self.moves[b] }
    /// Height of the eyes above the floor.
    pub fn eye_height(&self) -> f32 { self.face.map_or_else(|| self.bone("head").map_or(1.6, |b| self.head[b].y + 0.08), |f| self.head[f.eye[0]].y) }
    pub fn bones(&self) -> usize { self.names.len() }
    pub fn bone_name(&self, b: usize) -> &str { &self.names[b] }
    pub fn bone(&self, n: &str) -> Option<usize> { self.names.iter().position(|x| x == n) }
    pub fn motion_name(&self) -> &str { "human" }
    pub fn foot(&self, k: usize) -> usize { self.foot[k] }
    pub fn head(&self, b: usize) -> Vec3 { self.head[b] }
    pub fn parent_of(&self, b: usize) -> Option<usize> { self.parent[b] }
    pub fn pelvis(&self) -> usize { self.hip }
    pub fn leg(&self) -> f32 { self.leg }
    pub fn head_at(&self, at: &[Vec3], k: usize) -> Vec3 { at[self.thigh[k]] }
    /// Spreads the captured bones' global rotations over the whole skeleton (fingers ride on the hand, relaxed). Also returns the pelvis rest position.
    pub fn global(&self, bones: &[String], q: &[Quat], grip: [f32; 2]) -> (Vec<Quat>, Vec3) {
        let mut rot = vec![Quat::IDENTITY; self.names.len()];
        for i in 0..rot.len() { rot[i] = match bones.iter().position(|b| *b == self.names[i]) { Some(k) => q[k], None => { let g = if self.names[i].ends_with("_l") { grip[0] } else { grip[1] }; let c = self.curl[i]; self.parent[i].map_or(Quat::IDENTITY, |p| rot[p]) * if g > 0.0 && c != Quat::IDENTITY { c.slerp(self.fist[i], g) } else if g > 0.0 { self.fist[i] } else { c } } }; }
        (rot, self.head[self.hip])
    }
    /// Where a handle sits in hand `k` (0 left, 1 right) in the rest pose: the hand bone, the middle of the grip, the way out past the thumb, and the way the knuckles point.
    pub fn grip(&self, k: usize) -> Option<(usize, Vec3, Vec3, Vec3)> {
        let s = ["l", "r"][k]; let h = |n: &str| self.bone(&format!("{n}_{s}")).map(|b| self.head[b]); let (hand, index, middle, tip, pinky, thumb) = (self.bone(&format!("hand_{s}"))?, h("index_01")?, h("middle_01")?, h("middle_02")?, h("pinky_01")?, h("thumb_03")?);
        let out = (index - pinky).normalize_or(Vec3::NEG_Z); let along = (tip - middle).normalize_or(Vec3::NEG_Y); let along = (along - out * along.dot(out)).normalize_or(Vec3::NEG_Y); let mut palm = out.cross(along); if palm.dot(thumb - index) < 0.0 { palm = -palm; }
        Some((hand, (index + pinky) * 0.5 + palm * 0.024 - along * 0.002, out, along))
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
/// Skinning palette. Helper bones (`upperarm_l_root`, ...) take three quarters of the limb's swing and none of its twist, so a lowered or turned arm
    /// does not wring the shoulder the way plain linear skinning does.
    pub fn skin(&self, rot: &[Quat], at: &[Vec3]) -> Vec<Mat4> {
        (0..rot.len()).map(|i| {
            let (r, p) = match self.root_of[i] { None => (rot[i], at[i]), Some((b, axis, share)) => { let base = self.parent[b].map_or(Quat::IDENTITY, |p| rot[p]); (base * swing(base.inverse() * rot[b], axis, share), at[b]) } };
            Mat4::from_rotation_translation(r, p) * Mat4::from_translation(-self.head[i]) }).collect()
    }
}

/// The part of `q` that swings `axis` somewhere else, scaled by `share`; the turn about `axis` itself is dropped.
fn swing(q: Quat, axis: Vec3, share: f32) -> Quat { Quat::IDENTITY.slerp(Quat::from_rotation_arc(axis, (q * axis).normalize_or(axis)), share) }

/// Reads `<name>.<ext>` from SAILOR_ACTORS or the engine's own actor folder (native builds; the browser hands files over with `provide`).
pub fn file(name: &str, ext: &str) -> Result<Vec<u8>, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return Err(format!("`{name}` is not an actor name")); }
    #[cfg(not(target_arch = "wasm32"))] {
        let dir = crate::envx::var("SAILOR_ACTORS").ok(); let dirs = [dir.as_deref().unwrap_or("assets/actors"), "assets/actors", "sailor-engine/engine-core/assets/actors", concat!(env!("CARGO_MANIFEST_DIR"), "/assets/actors"), "assets/props", concat!(env!("CARGO_MANIFEST_DIR"), "/assets/props")];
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
    let mut m = crate::sdfmodel::game_meshes(&p.models); m.extend(crate::roof::meshes(p)); let mut names = vec![]; FIRST.store(crate::sdfmodel::FIRST_MODEL_MESH + m.len() as u32, Ordering::Relaxed);
    for n in cast(p) { match load(&n) { Ok(a) => { m.push((a.vertices.clone(), a.indices.clone())); names.push(n); } Err(e) => eprintln!("{e}; using the plain shape") } }
    COUNT.store(names.len() as u32, Ordering::Relaxed); *CAST.lock().unwrap() = names;
    let first = crate::sdfmodel::FIRST_MODEL_MESH + m.len() as u32; m.extend(crate::physworld::piece_meshes(p, first));
    let first = crate::sdfmodel::FIRST_MODEL_MESH + m.len() as u32; m.extend(crate::gamecloth::slots(p, first));
    crate::prop::prepare(p, crate::sdfmodel::FIRST_MODEL_MESH + m.len() as u32); m
}
/// Simpler versions of an actor for the middle distance and for far away: joined-up skin and cloth, and every second or fourth ribbon of hair.
pub fn lods_of(mesh: u32) -> Option<Vec<Vec<u32>>> { if !is_actor_mesh(mesh) { return None; } let n = CAST.lock().unwrap().get((mesh - FIRST.load(Ordering::Relaxed)) as usize)?.clone(); load(&n).ok().map(|a| vec![a.level(1), a.level(2)]) }
/// One RGBA picture pair for the texture array: colour (alpha cuts hair into strands) and surface normal.
pub struct Picture { pub albedo: Vec<u8>, pub normal: Vec<u8> }
/// Every picture of every actor in the game, LAYERS per actor in cast order: whose, and which.
pub fn layers() -> Vec<(std::sync::Arc<Actor>, &'static str)> { CAST.lock().unwrap().clone().iter().filter_map(|n| load(n).ok()).flat_map(|a| ["skin", "outfit", "atlas"].map(|l| (a.clone(), l))).collect() }
/// One of an actor's pictures, `size` square.
pub fn picture(a: &Actor, l: &str, size: u32) -> Picture {
    let dec = |n: &str| -> Option<image::DynamicImage> { let d = &a.images.iter().find(|x| x.0 == n)?.1; image::load_from_memory(d).ok().map(|i| if i.width() == size && i.height() == size { i } else { i.resize_exact(size, size, image::imageops::FilterType::Triangle) }) };
    let n = (size * size) as usize;
    let mut albedo = dec(l).map_or_else(|| [128u8, 128, 128, 255].repeat(n), |i| i.to_rgba8().into_raw()); let normal = dec(&format!("{l}_normal")).map_or_else(|| [128u8, 128, 255, 255].repeat(n), |i| i.to_rgba8().into_raw());
    if let Some(m) = dec(&format!("{l}_alpha")) { for (p, m) in albedo.chunks_exact_mut(4).zip(m.to_luma8().into_raw()) { p[3] = m; } }
    Picture { albedo, normal }
}
/// First picture layer of a loaded actor.
pub fn layer_of(mesh: u32) -> u32 { mesh.saturating_sub(FIRST.load(Ordering::Relaxed)) * LAYERS as u32 }
/// GPU mesh slot of a loaded actor.
pub fn mesh_of(name: &str) -> Option<u32> { CAST.lock().unwrap().iter().position(|n| n == name).map(|i| FIRST.load(Ordering::Relaxed) + i as u32) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn far_away_people_are_simpler_but_whole() { for n in ["ava", "victor", "nia"] { let a = load(n).unwrap(); let (full, near, far) = (a.indices.len(), a.level(1), a.level(2)); assert!(near.len() * 2 < full && far.len() * 5 < full, "{n}: {full} {} {}", near.len(), far.len());
        for l in [near, far] { let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for i in l { let p = Vec3::from(a.vertices[i as usize].pos); lo = lo.min(p); hi = hi.max(p); } let all = a.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |m, v| (m.0.min(v.pos.into()), m.1.max(v.pos.into()))); assert!((lo - all.0).abs().max_element() < 0.03 && (hi - all.1).abs().max_element() < 0.03, "{n}: {lo} {hi} {all:?}"); } } }
    fn ava() -> Arc<Actor> { load("ava").expect("the built-in actor loads") }
    #[test] fn the_actor_is_a_dressed_person() {
        let a = ava(); let (lo, hi) = a.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), v| (l.min(v.pos.into()), h.max(v.pos.into())));
        assert!(lo.y.abs() < 0.01, "stands on the ground: {lo}"); assert!((1.6..1.95).contains(&hi.y), "height {hi}"); assert_eq!(a.bones(), 68 + a.swings.len());
        for n in ["body", "hair", "eyes", "eyebrows", "shoes", "female_casualsuit01"] { assert!(a.parts.iter().any(|p| p.name == n), "missing {n}"); }
        assert!(a.vertices.iter().all(|v| (v.weights.iter().sum::<f32>() - 1.0).abs() < 1e-4));
    }
    #[test] fn broken_files_are_refused_not_crashed_on() {
        let good = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/actors/ava.actor")).unwrap();
        assert!(Actor::parse(&good[..good.len() - 7]).is_err()); assert!(Actor::parse(b"SACT").is_err()); assert!(Actor::parse(&[]).is_err());
        let pictures: usize = { let a = Actor::parse(&good).unwrap(); a.images.iter().map(|i| i.1.len()).sum() };
        let mut bad = good.clone(); let n = bad.len() - pictures; bad[n - 1] = 0xff; assert!(Actor::parse(&bad).is_err(), "index out of range"); assert!(load("../secret").is_err());
    }
}
