//! The game's one physical world (Rapier). Loose things, debris and fallen people live here; walls and movers are mirrored into it every step.
//! Walking characters keep their own hand-tuned controller (that is what makes a game feel responsive), but they stand on, bump into, push and are
//! pushed by everything in this world. Nothing is created until a game has something loose, so a game without physics props pays nothing and replays the same.
use crate::ecs::{BodyType, Collider, EntityId};
use glam::{Quat, Vec3};
use rapier3d::math::{Pose, Rotation, Vector};
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// How a loose thing behaves. All optional: a bare `"physics": "dynamic"` weighs what a wooden thing of its size would.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodySpec {
    /// Kilograms. Default: its volume in light wood (150 kg per cubic metre), 0.5 to 2000.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mass: Option<f32>,
    /// 0 = ice, 0.6 = wood, 1 = rubber.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub friction: Option<f32>,
    /// 0 = dead drop, 1 = superball.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub bounce: Option<f32>,
    /// What keeps it from simply falling.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub hold: Option<Hold>,
    /// Shatters into real pieces when it dies or is struck hard enough.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub breaks: Option<Breaks>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Hold {
    /// Hangs from a fixed point `above` metres over its centre: swings, lamps, wrecking balls.
    Rope { above: f32 },
    /// Turns about `axis` through `at` (an offset from its centre, metres): doors, seesaws, spinning bars. `limit` = [min, max] degrees; `spring` pulls it back shut.
    Hinge { at: [f32; 3], axis: [f32; 3], #[serde(default)] limit: Option<[f32; 2]>, #[serde(default)] spring: f32 },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Breaks { /// 4 to 40 pieces.
    pub pieces: u32, /// Impact speed (m/s) that shatters it. Omit: only damage does.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub at_speed: Option<f32> }

fn v(p: Vec3) -> Vector { Vector::new(p.x, p.y, p.z) }
fn g(p: Vector) -> Vec3 { Vec3::new(p.x, p.y, p.z) }
fn rot(q: Quat) -> Rotation { Rotation::from_xyzw(q.x, q.y, q.z, q.w) }
fn quat(r: &Rotation) -> Quat { Quat::from_xyzw(r.x, r.y, r.z, r.w).normalize() }
fn pose(p: Vec3, q: Quat) -> Pose { Pose::from_parts(v(p), rot(q)) }

struct Slot { h: RigidBodyHandle, c: ColliderHandle, pos: Vec3, rot: Quat, vel: Vec3, loose: bool, seen: u64 }
/// A hit hard enough to hear: what was struck, where, and how fast it was going.
#[derive(Clone, Copy, Debug)]
pub struct Impact { pub who: EntityId, pub at: Vec3, pub speed: f32, pub mass: f32, /// What it ran into, if that was not the ground.
    pub hit: Option<EntityId> }
/// What the simulation hands over each step for one entity.
pub struct Item { pub e: EntityId, pub pos: Vec3, pub rot: Quat, pub vel: Vec3, pub ang: Vec3, pub col: Collider, pub body: BodyType, pub loose: bool }
/// A walking character, treated as an upright capsule. `solid` ones are stopped by heavy things; the rest only push.
pub struct Walker { pub pos: Vec3, pub vel: Vec3, pub half: Vec3, pub mass: f32, pub solid: bool, pub grounded: bool }

pub struct PhysWorld { w: PhysicsWorld, slots: BTreeMap<(u32, u32), Slot>, specs: HashMap<EntityId, BodySpec>, hulls: HashMap<EntityId, Vec<Vec3>>, pub impacts: Vec<Impact>, tick: u64, anchor: RigidBodyHandle, /// Terrain under the player in open worlds: where its tile is centred.
    ground: Option<(Vec3, ColliderHandle)> }
impl Default for PhysWorld { fn default() -> Self { Self::new() } }

impl PhysWorld {
    pub fn new() -> Self {
        let mut w = PhysicsWorld::new(); w.integration_parameters.num_solver_iterations = 6;
        let anchor = w.insert_body(RigidBodyBuilder::fixed());
        Self { w, slots: BTreeMap::new(), specs: HashMap::new(), hulls: HashMap::new(), impacts: vec![], tick: 0, anchor, ground: None }
    }
    pub fn specify(&mut self, e: EntityId, s: BodySpec) { self.specs.insert(e, s); }
    pub fn spec(&self, e: EntityId) -> Option<&BodySpec> { self.specs.get(&e) }
    /// Collide as this convex shape (points about the centre) instead of a box.
    pub fn hull(&mut self, e: EntityId, pts: Vec<Vec3>) { self.hulls.insert(e, pts); }
    pub fn forget(&mut self, e: EntityId) { self.specs.remove(&e); self.hulls.remove(&e); if let Some(s) = self.slots.remove(&(e.index, e.generation)) { self.w.remove_body(s.h); } }
    pub fn count(&self) -> usize { self.slots.values().filter(|s| s.loose).count() }
    pub fn mass(&self, e: EntityId) -> Option<f32> { self.slots.get(&(e.index, e.generation)).and_then(|s| self.w.bodies.get(s.h)).map(|b| b.mass()) }

    /// Keeps a tile of real terrain under `focus` (open worlds). It is rebuilt when the player nears its edge; things are only awake well inside it.
    pub fn terrain(&mut self, focus: Vec3) {
        const N: usize = 97; const CELL: f32 = 1.25; let size = (N - 1) as f32 * CELL; if self.ground.is_some_and(|(c, _)| (focus.x - c.x).abs().max((focus.z - c.z).abs()) < 12.0) { return; }
        let c = Vec3::new((focus.x / CELL).round() * CELL, 0.0, (focus.z / CELL).round() * CELL); if let Some((_, h)) = self.ground.take() { self.w.remove_collider(h); }
        let at = |i: usize, j: usize| crate::terrain::height(c.x - size * 0.5 + j as f32 * CELL, c.z - size * 0.5 + i as f32 * CELL); // rows run along z, columns along x
        let hs = rapier3d::parry::utils::Array2::from_fn(N, N, at); let h = self.w.insert_collider(ColliderBuilder::heightfield(hs, Vector::new(size, 1.0, size)).translation(v(c)).friction(0.85), None); self.ground = Some((c, h));
    }
    fn add(&mut self, it: &Item) -> Slot {
        let spec = self.specs.get(&it.e).cloned().unwrap_or_default();
        let (shape, vol) = match (self.hulls.get(&it.e), it.col) {
            (Some(p), _) => { let pts: Vec<Vector> = p.iter().map(|x| v(*x)).collect(); let c = ColliderBuilder::convex_hull(&pts).unwrap_or_else(|| ColliderBuilder::ball(0.05)); let m = c.clone().density(1.0).build().mass(); (c, m) }
            (_, Collider::Aabb { half_extents: h }) => { let r = (h.min_element() * 0.06).min(0.02); let k = h - Vec3::splat(r); (ColliderBuilder::round_cuboid(k.x, k.y, k.z, r), 8.0 * h.x * h.y * h.z) }
            (_, Collider::Sphere { radius: r }) => (ColliderBuilder::ball(r), 4.18879 * r * r * r),
        };
        let (own, bounce, fric) = match it.body { BodyType::Dynamic { restitution, friction, .. } => (true, restitution, friction), _ => (false, 0.0, 0.8) };
        let b = if it.loose { RigidBodyBuilder::dynamic().linvel(v(it.vel)).angvel(v(it.ang)).angular_damping(0.35).ccd_enabled(true) }
            else if matches!(it.body, BodyType::Static) { RigidBodyBuilder::fixed() } else { RigidBodyBuilder::kinematic_position_based() };
        let h = self.w.insert_body(b.pose(pose(it.pos, it.rot)));
        let m = spec.mass.unwrap_or((vol * 150.0).clamp(0.5, 2000.0)); let mut c = shape.user_data((it.e.index as u128) << 32 | it.e.generation as u128).friction(spec.friction.unwrap_or(fric)).restitution(spec.bounce.unwrap_or(bounce)); if own { c = c.mass(m); }
        let c = self.w.insert_collider(c, Some(h));
        if it.loose { match spec.hold {
            Some(Hold::Rope { above }) => { let j = SphericalJointBuilder::new().local_anchor1(v(it.pos + Vec3::Y * above)).local_anchor2(v(it.rot.inverse() * (Vec3::Y * above))); self.w.insert_impulse_joint(self.anchor, h, j.build()); }
            Some(Hold::Hinge { at, axis, limit, spring }) => { let (at, axis) = (Vec3::from_array(at), Vec3::from_array(axis).normalize_or(Vec3::Y));
                let mut j = RevoluteJointBuilder::new(v(axis)).local_anchor1(v(it.pos + it.rot * at)).local_anchor2(v(at));
                if let Some([a, b]) = limit { j = j.limits([a.to_radians(), b.to_radians()]); } if spring > 0.0 { j = j.motor_position(0.0, spring, spring * 0.25); }
                self.w.insert_impulse_joint(self.anchor, h, j.build()); }
            None => {} } }
        Slot { h, c, pos: it.pos, rot: it.rot, vel: it.vel, loose: it.loose, seen: self.tick }
    }

    /// One step. `items` is everything with a collider, in entity order; loose ones come back moved. Walkers come back stood on, slowed or shoved.
    pub fn step(&mut self, dt: f32, gravity: f32, items: &mut [Item], walkers: &mut [Walker]) {
        self.tick += 1; self.impacts.clear(); self.w.gravity = Vector::new(0.0, gravity, 0.0); self.w.integration_parameters.dt = dt;
        for it in items.iter() {
            let key = (it.e.index, it.e.generation);
            if self.slots.get(&key).is_some_and(|s| s.loose != it.loose) { let s = self.slots.remove(&key).unwrap(); self.w.remove_body(s.h); }
            if !self.slots.contains_key(&key) { let s = self.add(it); self.slots.insert(key, s); continue; }
            let s = self.slots.get_mut(&key).unwrap(); s.seen = self.tick; let Some(b) = self.w.bodies.get_mut(s.h) else { continue };
            if it.loose { // somebody else (a rule, a script, a restore) moved it since our last step
                if it.pos.distance_squared(s.pos) > 1e-8 || it.rot.dot(s.rot).abs() < 0.99999 { b.set_position(pose(it.pos, it.rot), true); }
                if it.vel.distance_squared(s.vel) > 1e-8 { b.set_linvel(v(it.vel), true); }
            } else if it.pos != s.pos || it.rot != s.rot { if b.is_kinematic() { b.set_next_kinematic_position(pose(it.pos, it.rot)); } else { b.set_position(pose(it.pos, it.rot), true); } s.pos = it.pos; s.rot = it.rot; }
        }
        let gone: Vec<_> = self.slots.iter().filter(|(_, s)| s.seen != self.tick).map(|(k, _)| *k).collect();
        for k in gone { let s = self.slots.remove(&k).unwrap(); self.w.remove_body(s.h); let e = EntityId { index: k.0, generation: k.1 }; self.specs.remove(&e); self.hulls.remove(&e); }
        for w in walkers.iter_mut() { self.walk(w, items, dt); }
        self.w.step();
        for it in items.iter_mut().filter(|i| i.loose) {
            let s = self.slots.get_mut(&(it.e.index, it.e.generation)).unwrap(); let Some(b) = self.w.bodies.get(s.h) else { continue };
            let before = s.vel + Vec3::Y * gravity * dt; s.pos = g(b.translation()); s.rot = quat(b.rotation()); s.vel = g(b.linvel());
            if !(s.pos.is_finite() && s.vel.is_finite()) { s.vel = Vec3::ZERO; continue; }
            let jolt = before.distance(s.vel); if jolt > 1.6 && !b.is_sleeping() { 
                let hit = self.w.narrow_phase.contact_pairs_with(s.c).filter(|p| p.has_any_active_contact()).filter_map(|p| { let o = if p.collider1 == s.c { p.collider2 } else { p.collider1 }; self.w.colliders.get(o).map(|c| c.user_data) }).map(|u| EntityId { index: (u >> 32) as u32, generation: u as u32 }).find(|e| self.specs.contains_key(e));
                self.impacts.push(Impact { who: it.e, at: s.pos, speed: jolt, mass: b.mass(), hit }); }
            it.pos = s.pos; it.rot = s.rot; it.vel = s.vel; it.ang = g(b.angvel());
            if let BodyType::Dynamic { grounded, .. } = &mut it.body { *grounded = self.w.narrow_phase.contact_pairs_with(s.c).any(|p| p.has_any_active_contact() && { let m = p.manifolds().first().map_or(0.0, |m| m.data.normal.y); m.abs() > 0.7 }); }
        }
    }

    /// A walker against the loose things around it: stands on them, is stopped by heavy ones, shoves light ones.
    fn walk(&mut self, w: &mut Walker, items: &[Item], dt: f32) {
        let r = w.half.x.min(w.half.y * 0.95); let cap = SharedShape::capsule_y((w.half.y - r).max(0.01), r);
        for it in items.iter().filter(|i| i.loose) {
            let reach = w.half.y + r + match it.col { Collider::Aabb { half_extents } => half_extents.length(), Collider::Sphere { radius } => radius }; if it.pos.distance_squared(w.pos) > reach * reach { continue; }
            let Some(s) = self.slots.get(&(it.e.index, it.e.generation)) else { continue }; let Some(shape) = self.w.colliders.get(s.c).map(|c| c.shared_shape().clone()) else { continue };
            let Some(b) = self.w.bodies.get_mut(s.h) else { continue }; let at = *b.position();
            let Ok(Some(c)) = rapier3d::parry::query::contact(&pose(w.pos, Quat::IDENTITY), &*cap, &at, &*shape, 0.0) else { continue };
            if c.dist >= 0.0 { continue; } let mut n = -g(c.normal1); let depth = -c.dist; let p = g(c.point2); let m = b.mass();
            if n.y > 0.55 { // standing on it
                w.pos.y += depth / n.y; let ride = g(b.velocity_at_point(v(p))); if w.vel.y < ride.y { let hit = (ride.y - w.vel.y).min(12.0); w.vel.y = ride.y; b.apply_impulse_at_point(v(Vec3::NEG_Y * (w.mass * hit).min(m * hit)), v(p), true); }
                b.apply_impulse_at_point(v(Vec3::NEG_Y * w.mass * 9.8 * dt * 0.5), v(p), true); w.pos += Vec3::new(ride.x, 0.0, ride.z) * dt; w.grounded = true; continue;
            }
            if n.y > -0.5 { n.y = 0.0; n = n.normalize_or_zero(); if n == Vec3::ZERO { continue; } }
            let share = if w.solid { m / (m + w.mass) } else { 0.0 }; // a crate gives way, a container does not
            w.pos += n * depth * share; if share < 1.0 { let q = g(b.translation()) - n * depth * (1.0 - share); b.set_translation(v(q), true); }
            let closing = (g(b.velocity_at_point(v(p))) - w.vel).dot(n);
            if closing > 0.0 { let j = closing * m * w.mass / (m + w.mass); let low = Vec3::new(p.x, p.y.min(it.pos.y), p.z); b.apply_impulse_at_point(v(-n * j), v(low), true); if w.solid { w.vel += n * closing * share; } }
        }
    }

    /// Radial blast. Returns how hard each loose thing was hit (0..1).
    pub fn blast(&mut self, at: Vec3, radius: f32, speed: f32) -> Vec<(EntityId, f32)> {
        let mut out = vec![];
        for (k, s) in &self.slots { if !s.loose { continue; } let Some(b) = self.w.bodies.get_mut(s.h) else { continue }; let d = g(b.translation()) - at; let f = 1.0 - d.length() / radius.max(0.01); if f <= 0.0 { continue; }
            let m = b.mass(); let dir = (d.normalize_or(Vec3::Y) + Vec3::Y * 0.45).normalize(); let ease = (60.0 / m).clamp(0.15, 1.0).sqrt(); // the same blast throws a crate across the yard and only rocks a truck
            b.apply_impulse_at_point(v(dir * m * speed * f * ease), v(g(b.translation()) - d.normalize_or_zero() * 0.1 + Vec3::new(0.03, -0.05, 0.02)), true); out.push((EntityId { index: k.0, generation: k.1 }, f)); }
        out
    }
    /// The velocities this world now holds, for callers that changed it between steps.
    pub fn velocity(&mut self, e: EntityId) -> Option<Vec3> { let s = self.slots.get_mut(&(e.index, e.generation))?; let b = self.w.bodies.get(s.h)?; s.vel = g(b.linvel()); Some(s.vel) }
}

// ---- falling people ----
/// A person who has gone limp: eleven capsules joined like a body, carrying the actor's whole skeleton with them.
pub struct Doll { parts: Vec<(usize, RigidBodyHandle, Quat, Vec3)>, rot0: Vec<Quat>, at0: Vec<Vec3> }
/// (bone, bone it reaches to, radius, kilograms, parent part, how far it may swing)
const LIMBS: [(&str, &str, f32, f32, usize, f32); 11] = [("pelvis", "spine_02", 0.13, 14.0, 0, 0.0), ("spine_02", "neck_01", 0.14, 20.0, 0, 0.5), ("neck_01", "", 0.095, 5.5, 1, 0.6),
    ("upperarm_l", "lowerarm_l", 0.048, 2.3, 1, 1.5), ("lowerarm_l", "hand_l", 0.04, 1.8, 3, 1.2), ("upperarm_r", "lowerarm_r", 0.048, 2.3, 1, 1.5), ("lowerarm_r", "hand_r", 0.04, 1.8, 5, 1.2),
    ("thigh_l", "calf_l", 0.075, 8.0, 0, 1.1), ("calf_l", "foot_l", 0.055, 4.0, 7, 1.2), ("thigh_r", "calf_r", 0.075, 8.0, 0, 1.1), ("calf_r", "foot_r", 0.055, 4.0, 9, 1.2)];
impl PhysWorld {
    /// Turns a posed skeleton (world space) into a falling body. `push` is the velocity of the blow, strongest at the height it landed.
    pub fn go_limp(&mut self, actor: &crate::actor::Actor, rot: &[Quat], at: &[Vec3], carry: Vec3, push: Vec3, hit: Vec3) -> Option<Doll> {
        let mut parts = vec![]; let mut heads = vec![];
        for (b, to, r, m, parent, swing) in LIMBS {
            let i = actor.bone(b)?; let a = at[i]; let e = if to.is_empty() { a + rot[i] * Vec3::Y * 0.20 } else { at[actor.bone(to)?] }; let (mid, d) = ((a + e) * 0.5, e - a); let q = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
            let near = (-(mid - hit).length() * 1.6).exp(); let vel = carry + push * (0.35 + 0.9 * near);
            let h = self.w.insert_body(RigidBodyBuilder::dynamic().pose(pose(mid, q)).linvel(v(vel)).angvel(v(d.cross(push) * 0.8 * near)).linear_damping(0.08).angular_damping(1.4).ccd_enabled(true));
            self.w.insert_collider(ColliderBuilder::capsule_y((d.length() * 0.5 - r * 0.5).max(0.02), r).mass(m).friction(0.9).restitution(0.02).collision_groups(InteractionGroups::new(Group::GROUP_2, Group::ALL ^ Group::GROUP_2, InteractionTestMode::And)), Some(h));
            if !parts.is_empty() { let (_, ph, pq, _): (usize, RigidBodyHandle, Quat, Vec3) = parts[parent]; let pm = g(self.w.bodies.get(ph)?.translation());
                let j = SphericalJointBuilder::new().local_anchor1(v(pq.inverse() * (a - pm))).local_anchor2(v(q.inverse() * (a - mid))).contacts_enabled(false).motor_position(JointAxis::AngX, 0.0, 1.5, 1.2).motor_position(JointAxis::AngZ, 0.0, 1.5, 1.2);
                // Limits are measured from the pose the body fell in.
                let mut j: GenericJoint = j.build().into(); let rel = pq.inverse() * q; j.local_frame1.rotation = rot_of(rel); for (ax, k) in [(JointAxis::AngX, 1.0), (JointAxis::AngY, 0.35), (JointAxis::AngZ, 0.8)] { j.set_limits(ax, [-swing * k, swing * k]); }
                self.w.insert_impulse_joint(ph, h, j); }
            parts.push((i, h, q, mid)); heads.push(a);
        }
        Some(Doll { parts, rot0: rot.to_vec(), at0: at.to_vec() })
    }
    /// Where every bone is now (world space).
    pub fn limp_pose(&self, d: &Doll, actor: &crate::actor::Actor) -> Option<(Vec<Quat>, Vec<Vec3>)> {
        let (mut rot, mut at) = (d.rot0.clone(), d.at0.clone()); let mut set = vec![false; rot.len()];
        for (i, h, q0, mid) in &d.parts { let b = self.w.bodies.get(*h)?; let q = quat(b.rotation()); let t = g(b.translation()); if !t.is_finite() { return None; } let turn = q * q0.inverse(); rot[*i] = turn * d.rot0[*i]; at[*i] = t + turn * (d.at0[*i] - *mid); set[*i] = true; }
        for i in 0..rot.len() { if set[i] { continue; } if let Some(p) = actor.parent_of(i) { let turn = rot[p] * d.rot0[p].inverse(); rot[i] = turn * d.rot0[i]; at[i] = at[p] + turn * (d.at0[i] - d.at0[p]); } }
        Some((rot, at))
    }
    pub fn bury(&mut self, d: &Doll) { for (_, h, _, _) in &d.parts { self.w.remove_body(*h); } }
    /// A blast also throws the fallen.
    pub fn kick(&mut self, d: &Doll, at: Vec3, radius: f32, speed: f32) { for (_, h, _, _) in &d.parts { if let Some(b) = self.w.bodies.get_mut(*h) { let r = g(b.translation()) - at; let f = 1.0 - r.length() / radius; if f > 0.0 { let m = b.mass(); b.apply_impulse(v((r.normalize_or(Vec3::Y) + Vec3::Y * 0.4) * m * speed * f), true); } } } }
}
fn rot_of(q: Quat) -> Rotation { rot(q) }

// ---- breaking things ----
/// Pieces of every breakable template of the running game: GPU mesh slot plus the piece itself. Filled by `actor::game_meshes`, in template order.
static PIECES: std::sync::Mutex<BTreeMap<String, Vec<(u32, crate::fracture::Chunk)>>> = std::sync::Mutex::new(BTreeMap::new());
pub fn pieces(template: &str) -> Vec<(u32, crate::fracture::Chunk)> { PIECES.lock().unwrap().get(template).cloned().unwrap_or_default() }
/// Cuts every breakable template into its pieces once, as meshes numbered from `first`.
pub fn piece_meshes(p: &crate::game::Project, first: u32) -> Vec<(Vec<crate::mesh::Vertex>, Vec<u32>)> {
    let mut out = vec![]; let mut all = BTreeMap::new();
    for (name, t) in &p.templates { let Some(b) = t.body.as_ref().and_then(|b| b.breaks.as_ref()) else { continue };
        let half = match t.shape { crate::game::Shape::Box => Vec3::from_array(t.size), crate::game::Shape::Sphere => Vec3::splat(t.size[0] * 0.8) };
        let seed = name.bytes().fold(7u64, |a, c| a.wrapping_mul(31).wrapping_add(c as u64));
        let ch = crate::fracture::fracture_box(half, b.pieces.clamp(4, 40) as usize, Vec3::new(0.0, half.y * 0.2, half.z), 0.45, seed); let mut v = vec![];
        for c in ch { let Some(m) = hull_mesh(&c.verts) else { continue }; v.push((first + out.len() as u32, c)); out.push(m); }
        all.insert(name.clone(), v); }
    *PIECES.lock().unwrap() = all; out
}
/// Flat-shaded mesh of a convex piece.
fn hull_mesh(pts: &[Vec3]) -> Option<(Vec<crate::mesh::Vertex>, Vec<u32>)> {
    let p: Vec<Vector> = pts.iter().map(|x| v(*x)).collect(); let (hp, ht) = rapier3d::parry::transformation::try_convex_hull(&p).ok()?; let (mut vs, mut is) = (vec![], vec![]);
    for t in ht { let q = t.map(|i| g(hp[i as usize])); let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero(); if n == Vec3::ZERO { continue; } let u = n.any_orthonormal_vector(); let w = n.cross(u);
        for x in q { is.push(vs.len() as u32); vs.push(crate::mesh::Vertex { pos: x.into(), normal: n.into(), uv: [x.dot(u), x.dot(w)], tangent: [u.x, u.y, u.z, 1.0], joints: [0; 4], weights: [1.0, 0.0, 0.0, 0.0] }); } }
    (!vs.is_empty()).then_some((vs, is))
}

#[cfg(test)]
mod tests {
    use crate::gamerules::load;
    use glam::Vec3;
    use serde_json::{json, Value};
    fn game(mut templates: Value, objects: Value, rules: Value) -> crate::sim::Sim {
        for (n, t) in templates.as_object_mut().unwrap() { t["tags"] = json!([n]); }
        let g = json!({ "sailor": 1, "name": "t", "world": { "half": [20, 20] }, "player": { "start": [0, 0, 12] }, "vars": { "n": 0 }, "templates": templates, "objects": objects, "rules": rules, "win_when": { "test": "var", "name": "n", "op": ">=", "value": 99 } }).to_string();
        load(&g).unwrap_or_else(|e| panic!("{e:?}")).0
    }
    fn at(s: &crate::sim::Sim, t: &str) -> Vec<Vec3> { s.game.as_ref().unwrap().positions(s, t) }
    fn run(s: &mut crate::sim::Sim, secs: f32) { for _ in 0..(secs * 60.0) as usize { s.step(); } }
    fn crate_(half: f32) -> Value { json!({ "shape": "box", "size": [half, half, half], "physics": "dynamic" }) }

    #[test] fn a_stack_of_crates_stands_still() {
        let mut s = game(json!({ "c": crate_(0.4) }), json!([{ "template": "c", "at": [0, 0.41, 0] }, { "template": "c", "at": [0, 1.22, 0] }, { "template": "c", "at": [0, 2.03, 0] }, { "template": "c", "at": [0, 2.84, 0] }]), json!([]));
        run(&mut s, 5.0); let p = at(&s, "c"); assert!(p.iter().all(|q| q.x.abs() < 0.06 && q.z.abs() < 0.06), "{p:?}"); let top = p.iter().map(|q| q.y).fold(0.0, f32::max); assert!((2.7..2.9).contains(&top), "top at {top}");
    }
    #[test] fn loose_things_hit_each_other() {
        let mut s = game(json!({ "c": crate_(0.3), "ball": { "shape": "sphere", "size": [0.4, 0.4, 0.4], "physics": "dynamic", "body": { "mass": 200.0 } } }), json!([{ "template": "c", "at": [0, 0.3, 0] }, { "template": "ball", "at": [-3, 0.4, 0] }]),
            json!([{ "when": { "on": "start" }, "do": [{ "act": "push", "target": "template:ball", "velocity": [8, 0, 0] }] }]));
        run(&mut s, 1.0); assert!(at(&s, "c")[0].x > 1.0, "the ball knocked the crate away: {:?}", at(&s, "c"));
    }
    #[test] fn the_player_pushes_light_things_and_is_stopped_by_heavy_ones() {
        let walk = |mass: f32| { let mut s = game(json!({ "c": { "shape": "box", "size": [0.5, 0.5, 0.5], "physics": "dynamic", "body": { "mass": mass } } }), json!([{ "template": "c", "at": [0, 0.5, 9] }]), json!([]));
            for _ in 0..150 { s.input.move_input = glam::Vec2::new(0.0, 1.0); s.step(); } (at(&s, "c")[0].z, s.player_pos().z) };
        let (light, me) = walk(15.0); assert!(light < 7.0 && me < 8.5, "pushed a light crate to {light}, player at {me}");
        let (heavy, me) = walk(3000.0); assert!(heavy > 8.7 && me > 9.7, "a 3 t block hardly moves ({heavy}) and stops the player ({me})");
    }
    #[test] fn the_player_can_stand_on_a_crate() {
        let mut s = game(json!({ "c": { "shape": "box", "size": [0.8, 0.5, 0.8], "physics": "dynamic", "body": { "mass": 60.0 } } }), json!([{ "template": "c", "at": [0, 0.5, 12] }]), json!([]));
        let p = s.player.unwrap(); s.ecs.transforms.get_mut(p).unwrap().position.y = 2.4; run(&mut s, 1.5); let y = s.player_pos().y; assert!((1.8..2.0).contains(&y), "feet on a 1 m crate: centre at {y}"); assert!(s.ecs.bodies.get(p).unwrap().grounded());
    }
    #[test] fn a_wrecking_ball_swings_on_its_rope() {
        let mut s = game(json!({ "b": { "shape": "sphere", "size": [0.5, 0.5, 0.5], "physics": "dynamic", "body": { "mass": 300.0, "hold": { "kind": "rope", "above": 4.0 } } } }), json!([{ "template": "b", "at": [0, 2, 0] }]),
            json!([{ "when": { "on": "start" }, "do": [{ "act": "push", "target": "template:b", "velocity": [5, 0, 0] }] }]));
        let (mut lo, mut hi) = (0.0f32, 0.0f32); for _ in 0..400 { s.step(); let q = at(&s, "b")[0]; lo = lo.min(q.x); hi = hi.max(q.x); let r = (q - Vec3::new(0.0, 6.0, 0.0)).length(); assert!((r - 4.0).abs() < 0.08, "the rope keeps its length: {r}"); }
        assert!(hi > 1.5 && lo < -1.5, "it swings both ways: {lo}..{hi}");
    }
    #[test] fn a_barrel_sets_off_the_next_and_a_wall_shatters() {
        let t = json!({ "barrel": { "shape": "box", "size": [0.3, 0.45, 0.3], "physics": "dynamic", "health": 10, "tags": ["barrel"], "on_death": [{ "act": "explode", "radius": 5, "push": 14, "damage": 60 }] },
            "wall": { "shape": "box", "size": [1.5, 1.0, 0.2], "physics": "static", "health": 20, "surface": "concrete", "body": { "breaks": { "pieces": 14 } } } });
        let mut s = game(t, json!([{ "template": "barrel", "at": [0, 0.45, 0] }, { "template": "barrel", "at": [3, 0.45, 0] }, { "template": "wall", "at": [5, 1, 0] }]), json!([{ "when": { "on": "every", "seconds": 0.5 }, "once": true, "do": [{ "act": "damage", "target": "tag:barrel", "amount": 5 }, { "act": "explode", "pos": { "at": [-1, 0.5, 0] }, "radius": 3, "damage": 30 }] }]));
        let _ = crate::actor::game_meshes(&s.game.as_ref().unwrap().p.clone()); run(&mut s, 0.4); assert_eq!(at(&s, "barrel").len(), 2);
        run(&mut s, 0.5); assert!(at(&s, "barrel").is_empty(), "the second barrel was set off by the first"); assert!(at(&s, "wall").is_empty(), "the wall broke");
        assert!(s.phys.as_ref().unwrap().count() >= 10, "pieces are flying: {}", s.phys.as_ref().unwrap().count()); run(&mut s, 4.0);
        assert!(s.ecs.entities().all(|e| s.ecs.transforms.get(e).is_none_or(|t| t.position.is_finite())));
    }
    #[test] fn a_person_struck_down_falls_whole_and_comes_to_rest() {
        let mut s = game(json!({ "p": { "shape": "box", "size": [0.35, 0.9, 0.35], "character": "victor", "health": 5 } }), json!([{ "template": "p", "at": [0, 0.9, 0] }]), json!([{ "when": { "on": "every", "seconds": 0.5 }, "once": true, "do": [{ "act": "explode", "pos": { "at": [-1.5, 0.4, 0] }, "radius": 4, "push": 9, "damage": 50 }] }]));
        run(&mut s, 0.3); let e = s.ecs.entities().find(|&e| s.actors.get(e).is_some()).unwrap(); let bones = |s: &crate::sim::Sim| { let l = s.actors.get(e).unwrap(); (0..l.actor.bones()).map(|b| l.model.transform_point3(l.palette[b].transform_point3(l.actor.head(b)))).collect::<Vec<Vec3>>() };
        let stand = bones(&s); let a = s.actors.get(e).unwrap().actor.clone(); let (hd, pv, hl, fl) = (a.bone("head").unwrap(), a.bone("pelvis").unwrap(), a.bone("hand_l").unwrap(), a.bone("foot_l").unwrap()); assert!(stand[hd].y > 1.4);
        run(&mut s, 5.0); assert!(at(&s, "p").is_empty(), "no longer a living thing in the rules"); let down = bones(&s); assert!(down.iter().all(|p| p.is_finite() && p.y > -0.15 && p.y < 0.9), "lying on the ground: head {} pelvis {}", down[hd], down[pv]);
        for (x, y) in [(hd, pv), (hl, pv), (fl, pv)] { assert!(down[x].distance(down[y]) < stand[x].distance(stand[y]).max(0.75) + 0.25, "no limb came off"); }
        let again = { run(&mut s, 1.0); bones(&s) }; assert!(again[pv].distance(down[pv]) < 0.05, "settled"); run(&mut s, 12.0); assert!(s.actors.get(e).is_none(), "carried off after a while");
    }
    #[test] fn physics_replays_exactly() {
        let go = || { let mut s = game(json!({ "c": crate_(0.3) }), json!([{ "template": "c", "at": [0, 3, 0], "count": 12, "spacing": 0.35 }]), json!([{ "when": { "on": "every", "seconds": 0.7 }, "do": [{ "act": "explode", "pos": { "at": [1, 0.2, 0.3] }, "radius": 4 }] }])); run(&mut s, 4.0); at(&s, "c") };
        assert_eq!(go(), go());
    }
}
