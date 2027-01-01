//! Game-ready actors: one skinned mesh holding body, sewn garments, hair, brows, lashes, eyes and shoes (baked by `tools/actors/bake_actor.py`).
//! This is the bridge between the character lab and the games: a project names an actor (`player.character`), the renderer uploads it, and the
//! sim's own animation rig (walk, run, jump, IK, foot lock) drives the actor's 53 bones every frame.
use crate::{animation::Rig, mesh::Vertex};
use glam::{Mat4, Quat, Vec3};
use std::sync::{atomic::{AtomicU32, Ordering}, Arc, Mutex};

#[derive(Clone, Debug, serde::Deserialize)]
struct BoneDef { name: String, parent: Option<usize>, head: [f32; 3], tail: [f32; 3] }
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Part { pub name: String, pub verts: usize, pub tris: usize }
#[derive(Clone, Debug, serde::Deserialize)]
struct Header { name: String, bones: Vec<BoneDef>, verts: usize, tris: usize, parts: Vec<Part> }

/// Which runtime joint(s) turn a bone: blend from joint `a` to joint `b` by `t`; `aim` = bring the bone's rest direction onto this direction first (the lab's A-pose -> the rig's relaxed arms).
#[derive(Clone, Copy, Debug)]
struct Drive { a: usize, b: usize, t: f32, align: Quat }
#[derive(Clone, Debug)]
pub struct Actor { pub name: String, pub vertices: Vec<Vertex>, pub indices: Vec<u32>, pub parts: Vec<Part>, names: Vec<String>, parent: Vec<Option<usize>>, head: Vec<Vec3>, drive: Vec<Drive>, feet: [usize; 2], leg: f32 }

const STRIDE: usize = 36;
const MAX_VERTS: usize = 400_000;
/// Mesh slot of the loaded actor (0 = none): it sits right after the game's own shape recipes.
static MESH: AtomicU32 = AtomicU32::new(0);
static STORE: Mutex<Vec<(String, Arc<Actor>)>> = Mutex::new(vec![]);
pub fn is_actor_mesh(id: u32) -> bool { id != 0 && id == MESH.load(Ordering::Relaxed) }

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
        let rest = Rig::body(); let dir = |a: usize, b: usize| (rest.bind_world[b].w_axis - rest.bind_world[a].w_axis).truncate().normalize();
        let mut drive: Vec<Drive> = vec![Drive { a: 0, b: 0, t: 0.0, align: Quat::IDENTITY }; names.len()];
        for (i, n) in names.iter().enumerate() {
            let left = n.ends_with("_l"); let (sh, hip) = if left { (3, 9) } else { (6, 12) }; let stem = n.trim_end_matches("_l").trim_end_matches("_r");
            let aim = |from: Vec3, to: Vec3| Quat::from_rotation_arc(from.normalize_or(to), to); let side = if left { -1.0 } else { 1.0 };
            let d = match stem {
                "Root" | "pelvis" => (0, 0, 0.0, Quat::IDENTITY), "spine_01" => (0, 1, 0.33, Quat::IDENTITY), "spine_02" => (0, 1, 0.66, Quat::IDENTITY), "spine_03" | "clavicle" => (1, 1, 0.0, Quat::IDENTITY),
                "neck_01" => (1, 2, 0.5, Quat::IDENTITY), "head" => (2, 2, 0.0, Quat::IDENTITY),
                "upperarm" => (sh, sh, 0.0, aim(tail[i] - head[i], dir(sh, sh + 1))),
                "lowerarm" | "hand" => { let fore = at(if left { "lowerarm_l" } else { "lowerarm_r" })?; (sh + 1, sh + 1, 0.0, aim(tail[fore] - head[fore], Vec3::new(side * 0.10, -1.0, 0.0).normalize())) }
                "thigh" | "calf" => (hip + (stem == "calf") as usize, hip + (stem == "calf") as usize, 0.0, aim(tail[i] - head[i], Vec3::NEG_Y)), "foot" | "ball" => (hip + 2, hip + 2, 0.0, Quat::IDENTITY),
                _ => { let p = h.bones[i].parent.unwrap_or(0); let q = drive[p]; (q.a, q.b, q.t, q.align) } // fingers ride on the hand
            };
            drive[i] = Drive { a: d.0, b: d.1, t: d.2, align: d.3 };
        }
        let (fl, fr, tl) = (at("foot_l")?, at("foot_r")?, at("thigh_l")?); let leg = (head[tl] - head[fl]).length() / 0.84;
        Ok(Self { name: h.name, vertices, indices, parts: h.parts, parent: h.bones.iter().map(|x| x.parent).collect(), names, head, drive, feet: [fl, fr], leg })
    }
    pub fn bones(&self) -> usize { self.names.len() }
    /// Skin palette for the rig's current pose: same rotations as the runtime rig, the actor's own bone lengths, feet kept at the height the rig put them.
    pub fn palette(&self, rig: &Rig) -> Vec<Mat4> {
        if rig.world.len() < 15 { return vec![Mat4::IDENTITY; self.names.len()]; }
        let r = |j: usize| Quat::from_mat4(&rig.world[j]).normalize(); let drop = |j: usize| (rig.world[j].w_axis - rig.bind_world[j].w_axis).truncate();
        let rot: Vec<Quat> = self.drive.iter().map(|d| (if d.a == d.b { r(d.a) } else { r(d.a).slerp(r(d.b), d.t) } * d.align).normalize()).collect();
        let mut at = vec![Vec3::ZERO; rot.len()];
        for i in 0..rot.len() { at[i] = match self.parent[i] { None => self.head[i] + drop(0) * self.leg, Some(p) => at[p] + rot[p] * (self.head[i] - self.head[p]) }; }
        // The actor's legs start wider and straighter than the rig's: settle the whole body so its lower foot is exactly as high as the rig's lower foot.
        let want = drop(11).y.min(drop(14).y); let have = self.feet.iter().map(|&f| at[f].y - self.head[f].y).fold(f32::MAX, f32::min); let lift = Vec3::Y * (want - have);
        (0..rot.len()).map(|i| Mat4::from_rotation_translation(rot[i], at[i] + lift) * Mat4::from_translation(-self.head[i])).collect()
    }
}

/// Registers an actor from bytes (the web player fetches the file; tests pass it directly).
pub fn provide(name: &str, bytes: &[u8]) -> Result<Arc<Actor>, String> {
    let a = Arc::new(Actor::parse(bytes)?); let mut s = STORE.lock().unwrap(); s.retain(|x| x.0 != name); s.push((name.into(), a.clone())); Ok(a)
}
/// A registered actor, or `<SAILOR_ACTORS or assets/actors>/<name>.actor` on native builds.
pub fn load(name: &str) -> Result<Arc<Actor>, String> {
    if let Some(a) = STORE.lock().unwrap().iter().find(|x| x.0 == name) { return Ok(a.1.clone()); }
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return Err(format!("`{name}` is not an actor name")); }
    #[cfg(not(target_arch = "wasm32"))] {
        let dir = crate::envx::var("SAILOR_ACTORS").ok(); let dirs = [dir.as_deref().unwrap_or("assets/actors"), "assets/actors", "sailor-engine/engine-core/assets/actors", concat!(env!("CARGO_MANIFEST_DIR"), "/assets/actors")];
        for d in dirs { if let Ok(b) = std::fs::read(format!("{d}/{name}.actor")) { return provide(name, &b); } }
    }
    Err(format!("no actor called `{name}`"))
}
/// The game's own meshes: its shape recipes, then its player actor. Call once before the renderer is built.
pub fn game_meshes(p: &crate::game::Project) -> Vec<(Vec<Vertex>, Vec<u32>)> {
    let mut m = crate::sdfmodel::game_meshes(&p.models); MESH.store(0, Ordering::Relaxed);
    if let Some(n) = &p.player.character { match load(n) {
        Ok(a) => { MESH.store(crate::sdfmodel::FIRST_MODEL_MESH + m.len() as u32, Ordering::Relaxed); m.push((a.vertices.clone(), a.indices.clone())); }
        Err(e) => eprintln!("{e}; using the built-in character") } }
    m
}
/// Redirects the player's draw to the actor once its mesh is on the GPU.
pub fn dress(actor: &Actor, rig: &Rig, d: &mut crate::sim::DrawItem) {
    let id = MESH.load(Ordering::Relaxed); if id == 0 { return; }
    d.mesh_id = id; d.skin = actor.palette(rig);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ava() -> Arc<Actor> { load("ava").expect("the built-in actor loads") }
    fn posed(a: &Actor, rig: &Rig) -> Vec<Vec3> { let m = a.palette(rig);
        a.vertices.iter().map(|v| (0..4).map(|k| m[v.joints[k] as usize].transform_point3(v.pos.into()) * v.weights[k]).sum()).collect() }
    #[test] fn the_actor_is_a_dressed_person() {
        let a = ava(); let (lo, hi) = a.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), v| (l.min(v.pos.into()), h.max(v.pos.into())));
        assert!(lo.y.abs() < 0.01, "stands on the ground: {lo}"); assert!((1.6..1.95).contains(&hi.y), "height {hi}"); assert_eq!(a.bones(), 53);
        for n in ["body", "hair", "eyes", "eyebrows", "shoes", "slim_pants"] { assert!(a.parts.iter().any(|p| p.name == n), "missing {n}"); }
        assert!(a.vertices.iter().all(|v| (v.weights.iter().sum::<f32>() - 1.0).abs() < 1e-4));
    }
    #[test] fn walking_keeps_the_feet_on_the_ground_and_the_mesh_whole() {
        let a = ava(); let mut rig = Rig::humanoid(); let rest: Vec<f32> = a.indices.chunks(3).map(|t| (Vec3::from(a.vertices[t[0] as usize].pos) - Vec3::from(a.vertices[t[1] as usize].pos)).length()).collect();
        for speed in [0.0f32, 1.5, 6.0] { for _ in 0..90 { rig.step(1.0 / 60.0, speed, true, 0.0); }
            let p = posed(&a, &rig); let low = p.iter().map(|v| v.y).fold(f32::MAX, f32::min); assert!((-0.06..0.06).contains(&low), "speed {speed}: lowest point {low}");
            let far = a.indices.chunks(3).zip(&rest).map(|(t, r)| (p[t[0] as usize] - p[t[1] as usize]).length() - r).fold(0.0, f32::max); assert!(far < 0.12, "speed {speed}: an edge tore by {far} m"); }
        // arms hang down instead of staying in the lab's A-pose
        let hand = a.names.iter().position(|n| n == "hand_l").unwrap(); let m = a.palette(&Rig::humanoid())[hand].transform_point3(a.head[hand]); assert!(m.x.abs() < 0.42 && m.y < 0.95, "hand at {m}");
    }
    #[test] fn broken_files_are_refused_not_crashed_on() {
        let good = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/actors/ava.actor")).unwrap();
        assert!(Actor::parse(&good[..good.len() - 7]).is_err()); assert!(Actor::parse(b"SACT").is_err()); assert!(Actor::parse(&[]).is_err());
        let mut bad = good.clone(); let n = bad.len(); bad[n - 1] = 0xff; assert!(Actor::parse(&bad).is_err(), "index out of range"); assert!(load("../secret").is_err());
    }
}
