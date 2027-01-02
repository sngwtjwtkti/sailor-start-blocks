//! Fixed-timestep clock, physics/collision solver and the demo world.
use crate::{ecs::*, animation::Rig, ai::{Brain, Pickup, Trigger, GameEvent}, streaming::{ChunkCoord, Streamer}};
use glam::{Quat, Vec2, Vec3};
use crate::{feel::{Tuning, JumpAssist, Hitstop, Trauma, SampleVariation}, telemetry::{Telemetry, Channel}, script::{ScriptHost, Command, Snapshot}};

pub const STEP: f64 = 1.0 / 60.0;

pub struct Clock { acc: f64, pub ticks: u64 }
impl Clock {
    pub fn new() -> Self { Self { acc: 0.0, ticks: 0 } }
    /// Feed real elapsed seconds; returns how many fixed steps to run (capped to avoid spiral of death).
    pub fn advance(&mut self, dt: f64) -> u32 {
        self.acc += dt.min(0.25);
        let mut n = 0;
        while self.acc >= STEP { self.acc -= STEP; self.ticks += 1; n += 1; }
        n
    }
}

#[derive(Copy, Clone, Debug, Default)]
pub struct Input { pub move_input: Vec2, pub dash_queued: bool, pub jump_queued: bool, pub sprint: bool, /// Guard held up (fighting games).
    pub guard: bool, pub cam_yaw: f32, /// True when the jump button was let go: cuts a rising jump short (variable jump height).
    pub jump_released: bool }

pub struct DrawItem { pub mesh_id: u32, pub material_id: u32, pub model: glam::Mat4, pub color: [f32; 4], pub skin: Vec<glam::Mat4> }

/// Optional movement abilities (all off by default, so older games behave exactly as before).
#[derive(Copy, Clone, Debug, Default)]
pub struct Moves { pub lock: crate::perspective::LockAxis, pub lock_at: f32, pub air_jumps: u32, pub dash_speed: f32, pub dash_secs: f32, pub dash_cooldown: f32, pub air_left: u32, pub dash_t: f32, pub dash_cd: f32, pub dash_dir: Vec2 }

pub struct Sim {
    /// The one physical world: loose props, debris, fallen people. Created when the first loose thing appears.
    pub phys: Option<Box<crate::physworld::PhysWorld>>, /// Open world: half extents. Characters and loose things stand on the terrain.
    pub open: Option<[f32; 2]>, /// Arenas without walls: the player stops here instead of walking off the edge of the floor.
    pub fence: Option<[f32; 2]>, /// Where a mesh's own origin sits relative to the body's centre (scanned props stand on the ground, bodies are centred).
    pub offsets: Storage<(String, Vec3)>, debris: Vec<(EntityId, f32)>, /// Explosions still glowing: where, how big, seconds old.
    flashes: Vec<(Vec3, f32, f32)>, /// People who have fallen and lie where physics left them, with seconds since.
    dolls: Vec<(EntityId, crate::physworld::Doll, f32)>, /// Simulated cloth and the entity that carries it.
    pub cloths: Vec<(EntityId, crate::gamecloth::Cloth)>,
    /// Entities drawn as people: body, clothes and captured motion (visual only: never part of the state hash).
    pub actors: Storage<crate::actormotion::Live>,
    pub anim: Option<crate::animdata::Driver>, pub anim_pending: Vec<String>, pub tick_from: usize, pub moves: Moves, pub ecs: Ecs, pub gravity: f32, pub time_scale: f32, pub input: Input, pub player: Option<EntityId>, pub rigs: Storage<Rig>,
    pub brains: Storage<Brain>, pub pickups: Storage<Pickup>, pub triggers: Storage<Trigger>, pub chunks: Storage<ChunkCoord>,
    pub streamer: Streamer, pub score: u32, pub events: Vec<GameEvent>,
    /// Player vitals for the HUD: health drops when a guard catches you, stamina drains while sprinting.
    pub health: f32, pub stamina: f32, stride: f32,
    /// Fixed-step counter, game-feel state, telemetry and the optional Luau game script.
    pub knock: Option<Vec3>, pub tick: u64, pub tuning: Tuning, pub jump: JumpAssist, pub hitstop: Hitstop, pub trauma: Trauma, pub footsteps: SampleVariation,
    pub telemetry: Telemetry, pub script: Option<Box<ScriptHost>>,
    /// Data-driven game (game.rs / gamerules.rs) and the button presses ("action", "action2") waiting for its rules.
    pub game: Option<Box<crate::gamerules::GameRuntime>>, pub pending_actions: Vec<String>,
    /// Haptic requests raised by game rules (`cue` with channel "haptic"); the platform layer drains them.
    /// Everyone who can fight, the player included (combat.rs). `steer` moves the player's body this tick instead of the stick.
    pub fighters: Vec<crate::combat::Fighter>, pub(crate) pending_cut: bool, pub(crate) pending_roll: bool, pub(crate) steer: Option<Vec3>,
    /// Things on fire and how big the flames are.
    pub fires: Vec<(EntityId, f32)>, /// Lightning: seconds since the stroke, and how close it was (0 to 1.5).
    pub lightning: Option<(f32, f32)>, /// Lamps: brightness and colour.
    pub lamps: Vec<(EntityId, f32, Vec3)>,
    pub haptic_cues: Vec<String>, /// Sounds asked for by name this tick (scripts and rules).
    pub sound_cues: Vec<String>,
    /// Arcade car when the project declares `player.vehicle`; parts that ride along with their parent (car body, monkey limbs).
    pub car: Option<Car>, pub followers: Vec<Follow>, /// Things riding the waves, the hull the player steers, and the foam they leave.
    pub afloat: Storage<crate::ship::Afloat>, pub helm: Option<EntityId>, pub foam: Vec<crate::ship::Foam>,
}

/// Arcade vehicle state. Heading 0 faces -z; positive heading turns left.
#[derive(Copy, Clone, Debug)]
pub struct Car { pub heading: f32, pub speed: f32, pub slip: f32, pub max_speed: f32, pub accel: f32, pub turn: f32, pub grip: f32, pub radius: f32 }
/// A drawn piece attached to a parent entity: offset in the parent's heading frame, measured from the parent's feet.
#[derive(Copy, Clone, Debug)]
pub struct Follow { pub e: EntityId, pub parent: EntityId, pub off: Vec3, pub base: f32, pub swing: f32, pub phase: f32 }
pub const MAX_HEALTH: f32 = 100.0;
pub const MAX_STAMINA: f32 = 100.0;

/// Contact normal (pointing out of `b` toward `a`) and penetration depth.
fn contact(pa: Vec3, ca: Collider, pb: Vec3, cb: Collider) -> Option<(Vec3, f32)> {
    match (ca, cb) {
        (Collider::Aabb { half_extents: ha }, Collider::Aabb { half_extents: hb }) => {
            let d = pa - pb;
            let o = (ha + hb) - d.abs();
            if o.x <= 0.0 || o.y <= 0.0 || o.z <= 0.0 { return None; }
            let s = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
            Some(if o.x < o.y && o.x < o.z { (Vec3::X * s(d.x), o.x) }
                 else if o.y < o.z { (Vec3::Y * s(d.y), o.y) } else { (Vec3::Z * s(d.z), o.z) })
        }
        (Collider::Sphere { radius }, Collider::Aabb { half_extents }) => {
            let closest = pa.clamp(pb - half_extents, pb + half_extents);
            let d = pa - closest;
            let dist = d.length();
            if dist > 1e-5 {
                (dist < radius).then(|| (d / dist, radius - dist))
            } else {
                contact(pa, Collider::Aabb { half_extents: Vec3::splat(radius) }, pb, Collider::Aabb { half_extents })
            }
        }
        (Collider::Aabb { half_extents }, Collider::Sphere { radius }) =>
            contact(pb, Collider::Sphere { radius }, pa, Collider::Aabb { half_extents }).map(|(n, d)| (-n, d)),
        (Collider::Sphere { radius: ra }, Collider::Sphere { radius: rb }) => {
            let d = pa - pb; let dist = d.length();
            (dist < ra + rb).then(|| (if dist > 1e-5 { d / dist } else { Vec3::Y }, ra + rb - dist))
        }
    }
}

const DOLL_SECONDS: f32 = 14.0;
const MAX_DOLLS: usize = 12;
/// Highest ledge a walking person climbs without jumping (metres).
const STEP_UP: f32 = 0.36;
const MAX_DEBRIS: usize = 180;
const DEBRIS_SECONDS: f32 = 25.0;
impl Sim {
    pub fn empty() -> Self {
        Self { anim: None, anim_pending: Vec::new(), tick_from: 0, moves: Moves::default(), ecs: Ecs::new(), gravity: -20.0, time_scale: 1.0, input: Input::default(), player: None, rigs: Storage::default(),
            brains: Storage::default(), pickups: Storage::default(), triggers: Storage::default(), chunks: Storage::default(),
            streamer: Streamer::new(16.0, 2), score: 0, events: Vec::new(),
            health: MAX_HEALTH, stamina: MAX_STAMINA, stride: 0.0,
            tick: 0, tuning: Tuning::default(), jump: JumpAssist::default(), hitstop: Hitstop::default(), trauma: Trauma::default(),
            afloat: Storage::default(), helm: None, foam: vec![], actors: Storage::default(), footsteps: SampleVariation::default(), fires: vec![], lightning: None, lamps: vec![], fighters: vec![], pending_cut: false, pending_roll: false, steer: None, sound_cues: vec![], telemetry: Telemetry::default(), script: None, knock: None, game: None, pending_actions: Vec::new(), haptic_cues: Vec::new(), car: None, followers: Vec::new(), phys: None, open: None, fence: None, offsets: Storage::default(), debris: Vec::new(), flashes: Vec::new(), dolls: Vec::new(), cloths: Vec::new() }
    }

    /// Draw one model part riding on `parent`. `base` is the height of the parent's centre above its feet.
    pub fn attach_part(&mut self, parent: EntityId, base: f32, part: &crate::game::Part) -> EntityId {
        let e = self.ecs.spawn();
        let (mesh, mat) = match part.shape { crate::game::Shape::Box => (0, 1), crate::game::Shape::Sphere => (2, 2) };
        let s = Vec3::from_array(part.size) * 2.0;
        self.ecs.transforms.insert(e, Transform::at(Vec3::ZERO).scaled(s));
        self.ecs.renderables.insert(e, Renderable { mesh_id: mesh, material_id: mat, color: part.color });
        self.followers.push(Follow { e, parent, off: Vec3::from_array(part.at), base, swing: part.swing, phase: (self.followers.len() as f32) * 1.7 });
        e
    }
    /// Hide the parent's own mesh (its collider and gameplay stay) once a part model stands in for it.
    pub fn hide_base(&mut self, e: EntityId) { if let Some(t) = self.ecs.transforms.get_mut(e) { t.scale = Vec3::splat(0.001); } }
    /// Switch the player to an arcade car with the given parts.
    pub fn make_car(&mut self, spec: &crate::game::VehicleSpec) {
        if spec.kind == crate::game::VehicleKind::Ship { return self.make_ship(spec); }
        let Some(pl) = self.player else { return };
        let radius = 1.05;
        self.rigs.remove(pl);
        self.ecs.colliders.insert(pl, Collider::Sphere { radius });
        if let Some(t) = self.ecs.transforms.get_mut(pl) { t.position.y = radius + 0.02; }
        self.hide_base(pl);
        self.car = Some(Car { heading: std::f32::consts::PI * 0.0, speed: 0.0, slip: 0.0, max_speed: spec.max_speed, accel: spec.accel, turn: spec.turn, grip: spec.grip, radius });
        for p in crate::carmodels::parts(spec.kind, spec.color) { self.attach_part(pl, radius, &p); }
    }
    /// Only what happened in the last step: effects, sound and haptics listen to this, never to the whole history.
    pub fn new_events(&self) -> &[GameEvent] { self.events.get(self.tick_from..).unwrap_or(&[]) }
    /// Horizontal speed of the player (the car, or the walker).
    pub fn player_speed(&self) -> f32 { self.player.and_then(|p| self.ecs.velocities.get(p)).map(|v| Vec2::new(v.linear.x, v.linear.z).length()).unwrap_or(0.0) }
    fn drive(&mut self, e: EntityId, dt: f32, inp: Input) {
        let Some(mut c) = self.car else { return };
        let Some(v) = self.ecs.velocities.get_mut(e) else { return };
        let throttle = inp.move_input.y.clamp(-1.0, 1.0); let steer = inp.move_input.x.clamp(-1.0, 1.0);
        let fwd = Vec3::new(-c.heading.sin(), 0.0, -c.heading.cos()); let right = Vec3::new(c.heading.cos(), 0.0, -c.heading.sin());
        let mut vf = v.linear.dot(fwd); let mut vl = v.linear.dot(right);
        let target = if throttle >= 0.0 { throttle * c.max_speed } else { throttle * c.max_speed * 0.35 };
        let braking = throttle.abs() > 0.05 && vf * throttle < 0.0;
        let rate = if throttle.abs() < 0.05 { 3.0 } else if braking { c.accel * 2.4 } else { c.accel * (1.0 - 0.55 * (vf.abs() / c.max_speed).min(1.0)) };
        vf += (target - vf).clamp(-rate * dt, rate * dt);
        let sp = vf.abs();
        let authority = (sp / 4.5).min(1.0) * (1.0 - 0.4 * (sp / c.max_speed).min(1.0));
        c.heading += steer * -1.0 * c.turn * authority * vf.signum() * dt;
        let drift = inp.sprint; let grip = if drift { c.grip * 0.28 } else { c.grip };
        let fwd2 = Vec3::new(-c.heading.sin(), 0.0, -c.heading.cos()); let right2 = Vec3::new(c.heading.cos(), 0.0, -c.heading.sin());
        // Sideways slip: the car's velocity rotates toward the new heading with the lateral part decaying by grip.
        vl *= (1.0 - grip * dt).max(0.0);
        let old_fwd_part = fwd * vf; let _ = old_fwd_part;
        v.linear.x = fwd2.x * vf + right2.x * vl; v.linear.z = fwd2.z * vf + right2.z * vl;
        c.speed = vf; c.slip = vl;
        if let Some(t) = self.ecs.transforms.get_mut(e) { t.rotation = Quat::from_rotation_y(c.heading); }
        self.car = Some(c);
    }
    fn update_followers(&mut self) {
        let time = self.tick as f32 * STEP as f32;
        for f in &self.followers {
            let Some((pp, pr)) = self.ecs.transforms.get(f.parent).map(|t| (t.position, t.rotation)) else { continue };
            let moving = self.ecs.velocities.get(f.parent).map(|v| (Vec2::new(v.linear.x, v.linear.z).length() / 3.0).min(1.0)).unwrap_or(0.0);
            let Some(t) = self.ecs.transforms.get_mut(f.e) else { continue };
            let sw = if f.swing != 0.0 { (time * 9.0 + f.phase).sin() * f.swing * moving } else { 0.0 };
            t.rotation = pr * Quat::from_rotation_x(sw);
            t.position = pp - Vec3::new(0.0, f.base, 0.0) + pr * f.off;
        }
    }
    pub fn despawn(&mut self, e: EntityId) -> bool {
        if let Some(i) = self.dolls.iter().position(|d| d.0 == e) { let d = self.dolls.remove(i); if let Some(p) = self.phys.as_mut() { p.bury(&d.1); } }
        if let Some(p) = self.phys.as_mut() { p.forget(e); }
        self.fires.retain(|f| f.0 != e); self.lamps.retain(|f| f.0 != e); self.fighters.retain(|f| f.who != e); self.afloat.remove(e); self.offsets.remove(e); self.rigs.remove(e); self.actors.remove(e); self.brains.remove(e); self.pickups.remove(e); self.triggers.remove(e); self.chunks.remove(e);
        if self.player == Some(e) { self.player = None; }
        let kids: Vec<EntityId> = self.followers.iter().filter(|f| f.parent == e).map(|f| f.e).collect();
        self.followers.retain(|f| f.parent != e && f.e != e);
        for k in kids { self.ecs.despawn(k); }
        self.ecs.despawn(e)
    }
    /// Entities assigned to a chunk outside the active radius are parked: no simulation, no drawing.
    pub fn parked(&self, e: EntityId) -> bool { self.chunks.get(e).is_some_and(|c| !self.streamer.is_active(*c)) }
    /// Assign an entity to the chunk containing its current position so it streams with the focus.
    pub fn stream(&mut self, e: EntityId) {
        if let Some(t) = self.ecs.transforms.get(e) { let c = self.streamer.chunk_of(t.position); self.chunks.insert(e, c); }
    }
    pub fn spawn_guard(&mut self, pos: Vec3, patrol: Vec<Vec3>) -> EntityId {
        let g = self.spawn_box(pos, Vec3::new(0.4, 0.9, 0.4), BodyType::dynamic(70.0, 0.0, 0.0), [0.6, 0.6, 0.65, 1.0]);
        self.ecs.renderables.insert(g, Renderable { mesh_id: 3, material_id: 3, color: [0.6, 0.6, 0.65, 1.0] });
        self.rigs.insert(g, Rig::humanoid());
        self.brains.insert(g, Brain::guard(patrol));
        g
    }
    pub fn spawn_pickup(&mut self, pos: Vec3, value: u32) -> EntityId {
        let e = self.ecs.spawn();
        self.ecs.transforms.insert(e, Transform::at(pos).scaled(Vec3::splat(0.5)));
        self.ecs.velocities.insert(e, Velocity { linear: Vec3::ZERO, angular: Vec3::new(0.0, 2.5, 0.0) });
        self.ecs.bodies.insert(e, BodyType::Kinematic);
        self.ecs.renderables.insert(e, Renderable { mesh_id: 2, material_id: 2, color: crate::lighting::COIN_GOLD });
        self.pickups.insert(e, Pickup { radius: 0.9, value });
        e
    }
    pub fn spawn_trigger(&mut self, pos: Vec3, half: Vec3) -> EntityId {
        let e = self.ecs.spawn();
        self.ecs.transforms.insert(e, Transform::at(pos).scaled(Vec3::new(half.x * 2.0, 0.05, half.z * 2.0)));
        self.ecs.renderables.insert(e, Renderable { mesh_id: 0, material_id: 0, color: [0.2, 0.8, 1.0, 1.0] });
        self.triggers.insert(e, Trigger::new(half));
        e
    }

    pub fn spawn_box(&mut self, pos: Vec3, half: Vec3, body: BodyType, color: [f32; 4]) -> EntityId {
        let e = self.ecs.spawn();
        self.ecs.transforms.insert(e, Transform::at(pos).scaled(half * 2.0));
        self.ecs.velocities.insert(e, Velocity::default());
        self.ecs.colliders.insert(e, Collider::Aabb { half_extents: half });
        self.ecs.bodies.insert(e, body);
        self.ecs.renderables.insert(e, Renderable { mesh_id: 0, material_id: 1, color });
        e
    }
    pub fn spawn_sphere(&mut self, pos: Vec3, r: f32, body: BodyType, color: [f32; 4]) -> EntityId {
        let e = self.spawn_box(pos, Vec3::splat(r), body, color);
        self.ecs.colliders.insert(e, Collider::Sphere { radius: r });
        self.ecs.renderables.insert(e, Renderable { mesh_id: 2, material_id: 2, color });
        e
    }

    /// Demo level: floor, walls, obstacles, player, falling props and the spinning crossing quads.
    pub fn demo() -> Self {
        let mut s = Self::empty();
        let ground = s.spawn_box(Vec3::new(0.0, -0.5, 0.0), Vec3::new(20.0, 0.5, 20.0), BodyType::Static, [0.36, 0.62, 0.32, 1.0]);
        { let r = s.ecs.renderables.get_mut(ground).unwrap(); r.material_id = crate::terrain::TERRAIN_MATERIAL; r.color = [1.0; 4]; }
        for (p, h) in [(Vec3::new(0.0, 1.0, -20.0), Vec3::new(20.0, 1.0, 0.5)), (Vec3::new(0.0, 1.0, 20.0), Vec3::new(20.0, 1.0, 0.5)),
                       (Vec3::new(-20.0, 1.0, 0.0), Vec3::new(0.5, 1.0, 20.0)), (Vec3::new(20.0, 1.0, 0.0), Vec3::new(0.5, 1.0, 20.0))] {
            s.spawn_box(p, h, BodyType::Static, [0.85, 0.78, 0.62, 1.0]);
        }
        for (i, p) in [Vec3::new(4.0, 0.75, -3.0), Vec3::new(-5.0, 1.25, -6.0), Vec3::new(6.0, 0.5, 5.0), Vec3::new(-3.0, 0.4, 4.0)].iter().enumerate() {
            let h = Vec3::new(1.0 + i as f32 * 0.3, p.y, 1.0);
            s.spawn_box(*p, h, BodyType::Static, [0.78, 0.42, 0.28, 1.0]);
        }
        for i in 0..5 {
            let x = -4.0 + i as f32 * 2.0;
            let prop = s.spawn_box(Vec3::new(x, 6.0 + i as f32 * 1.5, 2.0), Vec3::splat(0.4), BodyType::dynamic(1.0, 0.2, 0.6), [0.95, 0.75, 0.2, 1.0]);
            s.ecs.renderables.get_mut(prop).unwrap().material_id = 2;
        }
        s.spawn_sphere(Vec3::new(2.0, 8.0, -1.0), 0.5, BodyType::dynamic(1.0, 0.6, 0.3), [0.9, 0.9, 0.95, 1.0]);
        let quads = s.ecs.spawn();
        s.ecs.transforms.insert(quads, Transform::at(Vec3::new(0.0, 2.5, -8.0)).scaled(Vec3::splat(2.0)));
        s.ecs.velocities.insert(quads, Velocity { linear: Vec3::ZERO, angular: Vec3::new(0.0, 1.0, 0.0) });
        s.ecs.bodies.insert(quads, BodyType::Kinematic);
        s.ecs.renderables.insert(quads, Renderable { mesh_id: 1, material_id: 0, color: [0.3, 0.6, 1.0, 1.0] });
        let p = s.spawn_box(Vec3::new(0.0, 2.0, 6.0), Vec3::new(0.4, 0.9, 0.4), BodyType::dynamic(70.0, 0.0, 0.0), [0.2, 0.45, 0.95, 1.0]);
        s.ecs.players.insert(p, PlayerController { move_speed: 6.0, jump_speed: 8.5 });
        s.ecs.renderables.insert(p, Renderable { mesh_id: 3, material_id: 3, color: [0.23, 0.55, 0.96, 1.0] });
        s.rigs.insert(p, Rig::humanoid());
        s.player = Some(p);
        s.spawn_guard(Vec3::new(-8.0, 0.9, 0.0), vec![Vec3::new(-8.0, 0.0, -8.0), Vec3::new(-8.0, 0.0, 8.0)]);
        s.spawn_guard(Vec3::new(8.0, 0.9, -8.0), vec![Vec3::new(8.0, 0.0, -8.0), Vec3::new(-2.0, 0.0, -8.0)]);
        s.spawn_guard(Vec3::new(1.5, 0.9, 0.5), vec![]);
        for (i, x) in [-6.0f32, -2.0, 2.0, 6.0].iter().enumerate() { s.spawn_pickup(Vec3::new(*x, 0.8, -12.0 + i as f32), 10); }
        s.spawn_trigger(Vec3::new(0.0, 0.5, -15.0), Vec3::new(3.0, 1.5, 2.0));
        // Streamed outer ring: pillars across a 160 m area that load only near the player.
        for gx in -5i32..=5 { for gz in -5i32..=5 {
            if gx.abs() <= 1 && gz.abs() <= 1 { continue; }
            let pos = Vec3::new(gx as f32 * 16.0 + 4.0, 2.0, gz as f32 * 16.0 + 4.0);
            let e = s.spawn_box(pos, Vec3::new(0.6, 2.0, 0.6), BodyType::Static, [0.55, 0.6, 0.7, 1.0]);
            s.stream(e);
        } }
        // Imported asset slot (mesh 4): SAILOR_GLB model, or the built-in cube when none is given.
        let asset = s.spawn_box(Vec3::new(-10.0, 1.0, -10.0), Vec3::splat(1.0), BodyType::Static, [0.9, 0.9, 0.9, 1.0]);
        { let r = s.ecs.renderables.get_mut(asset).unwrap(); r.mesh_id = 4; r.material_id = 4; }
        let focus = s.player_pos(); s.streamer.update(focus);
        s
    }

    /// Camera shake offset for this tick (apply to the camera position in the renderer).
    pub fn shake_offset(&self) -> Vec3 { self.trauma.offset(self.tick, &self.tuning) }

    /// Attach a Luau game script and run its `on_start` hook.
    pub fn attach_script(&mut self, source: &str, seed: u64) -> Result<(), String> {
        let mut host = ScriptHost::new(source, seed)?;
        let cmds = host.call("on_start", &self.snapshot(0.0), None);
        self.script = Some(Box::new(host));
        self.apply(cmds);
        Ok(())
    }
    fn snapshot(&self, dt: f32) -> Snapshot {
        Snapshot { tick: self.tick, player: self.player_pos().to_array(), score: self.score, health: self.health, stamina: self.stamina, dt }
    }
    fn apply(&mut self, cmds: Vec<Command>) {
        for c in cmds {
            match c {
                Command::SpawnPickup { pos, value } => { if self.ecs.entities().count() < 512 { self.spawn_pickup(Vec3::from_array(pos), value); } }
                Command::Shake(a) => self.trauma.add(a, &self.tuning),
                Command::Hitstop(n) => self.hitstop.trigger(n),
                Command::Heal(a) => if a.is_finite() { self.health = (self.health + a).clamp(0.0, MAX_HEALTH) },
                Command::Emit { channel, cause, name } => self.telemetry.emit(self.tick, channel, &cause, &name),
                Command::Log(_) => {}
            }
        }
    }
    /// Turn this step's game events into feedback on several channels, then let the script react.
    pub(crate) fn react(&mut self, from: usize, dt: f32) {
        let new: Vec<GameEvent> = self.events[from..].to_vec();
        let t = self.tick;
        for ev in &new {
            match ev {
                GameEvent::Shot { .. } => { self.telemetry.emit(t, Channel::Sound, "shot", "explosion"); }
                GameEvent::Clash { .. } => { self.telemetry.emit(t, Channel::Sound, "clash", "clash"); } GameEvent::Struck { .. } => { self.telemetry.emit(t, Channel::Sound, "struck", "struck"); }
                GameEvent::Splash { .. } => { self.telemetry.emit(t, Channel::Sound, "splash", "splash"); }
                GameEvent::Jumped => { self.telemetry.emit(t, Channel::Motion, "jump", "squash_stretch"); self.telemetry.emit(t, Channel::Sound, "jump", "jump_sfx"); }
                GameEvent::Dashed => { self.telemetry.emit(t, Channel::Motion, "dash", "stretch"); self.telemetry.emit(t, Channel::Sound, "dash", "dash_sfx"); }
                GameEvent::Footstep => { let i = self.footsteps.pick(4, t); self.telemetry.emit(t, Channel::Sound, "footstep", &format!("footstep_{i}")); }
                GameEvent::Caught => {
                    self.trauma.add(self.tuning.caught_trauma, &self.tuning); self.hitstop.trigger(self.tuning.hitstop_frames);
                    self.telemetry.emit(t, Channel::Visual, "caught", "screen_shake"); self.telemetry.emit(t, Channel::Motion, "caught", "hitstop");
                    self.telemetry.emit(t, Channel::Sound, "caught", "hit_sfx"); self.telemetry.emit(t, Channel::Ui, "caught", "health_flash");
                }
                GameEvent::PickedUp { .. } => { self.telemetry.emit(t, Channel::Sound, "pickup", "coin_sfx"); self.telemetry.emit(t, Channel::Visual, "pickup", "sparkle"); self.telemetry.emit(t, Channel::Ui, "pickup", "score_pulse"); }
                GameEvent::GuardAlert => { self.telemetry.emit(t, Channel::Sound, "alert", "alert_sting"); self.telemetry.emit(t, Channel::Ui, "alert", "alert_icon"); }
                GameEvent::ZoneEntered => { self.telemetry.emit(t, Channel::Sound, "zone", "zone_chime"); self.telemetry.emit(t, Channel::Ui, "zone", "objective_update"); }
                GameEvent::Impact { speed, .. } => self.telemetry.emit(t, Channel::Sound, "impact", if *speed > 6.0 { "impact_heavy" } else { "impact_light" }),
                GameEvent::Blast { radius, fire, .. } => { self.trauma.add(if *fire { 0.5 } else { (radius * 0.06).min(0.25) }, &self.tuning); self.telemetry.emit(t, Channel::Sound, "blast", if *fire { "explosion" } else { "shatter" }); }
            }
        }
        if self.script.is_some() {
            let snap = self.snapshot(dt);
            let mut host = self.script.take().unwrap();
            let mut cmds = host.call("on_tick", &snap, None);
            for ev in &new { cmds.extend(host.call("on_event", &snap, Some(&format!("{ev:?}")))); }
            self.script = Some(host);
            self.apply(cmds);
        }
    }

    pub fn step(&mut self) {
        let dt = STEP as f32 * self.time_scale;
        if !dt.is_finite() || dt <= 0.0 { return; }
        self.tick += 1;
        // Keep only a short history: events used to pile up for the whole game, and every listener replayed all of them every tick.
        if self.events.len() > 512 { let n = self.events.len() - 128; self.events.drain(..n); }
        self.tick_from = self.events.len(); self.sound_cues.clear();
        self.trauma.tick(dt, &self.tuning);
        if self.hitstop.freeze() { return; }
        let from = self.events.len(); self.tick_from = from; let acted = self.pending_actions.iter().any(|a| a == "action");
        self.step_core();
        self.react(from, dt);
        if let Some(mut g) = self.game.take() { g.step(self, dt, from); self.game = Some(g); }
        self.update_followers();
        if let Some(l) = &mut self.lightning { l.0 += dt; if l.0 > 9.0 { self.lightning = None; } } for f in &mut self.flashes { f.2 += dt; } self.flashes.retain(|f| f.2 < 0.7);
        for i in from..self.events.len() { if let GameEvent::Blast { at, radius, fire: true } = self.events[i] { self.flashes.push((at.into(), radius, 0.0)); } }
        self.step_actors(dt, acted);
        self.step_cloth(dt);
    }
    /// Hangs a piece of cloth on `e`. Flags and curtains hold on to `at`; a cape follows the shoulders of the person `e`.
    pub fn hang(&mut self, e: EntityId, spec: crate::gamecloth::ClothSpec, at: Vec3) {
        use crate::gamecloth::{Cloth, Kind}; let used: Vec<usize> = self.cloths.iter().map(|c| c.1.slot).collect(); let Some(slot) = (0..crate::gamecloth::MAX_PIECES).find(|i| !used.contains(i)) else { return }; let (w, h) = (spec.size[0], spec.size[1]);
        let c = match spec.kind { Kind::Flag => Cloth::new(spec, slot, &|u, v| at + Vec3::new(u * w, -v * h, 0.02 * (u * 9.0).sin())), _ => Cloth::new(spec, slot, &|u, v| at + Vec3::new((u - 0.5) * w, -v * h, 0.02 * (u * 9.0).sin())) }; self.cloths.push((e, c));
    }
    fn step_cloth(&mut self, dt: f32) {
        if self.cloths.is_empty() { return; } use crate::gamecloth::{Body, Kind}; let mut cloths = std::mem::take(&mut self.cloths); cloths.retain(|c| self.ecs.is_alive(c.0)); let open = self.open.is_some();
        let ground = |x: f32, z: f32| if open { crate::terrain::height(x, z) } else { crate::terrain::height(x, z).max(crate::terrain::FLOOR) };
        let people: Vec<Vec3> = self.ecs.entities().filter(|&e| self.player == Some(e) || self.actors.get(e).is_some() || self.brains.get(e).is_some()).filter_map(|e| self.ecs.transforms.get(e).map(|t| t.position)).collect();
        for (e, c) in &mut cloths {
            if c.spec.kind != Kind::Cape { if self.parked(*e) { continue; } let at = c.points()[0]; let near: Vec<Body> = people.iter().filter(|p| p.distance_squared(at) < 64.0).map(|p| Body { a: *p - Vec3::Y * 0.65, b: *p + Vec3::Y * 0.65, r: 0.27 }).collect(); c.step(dt, Vec3::new(5.2, 0.0, 2.2), &near, &ground); continue; }
            let Some(l) = self.actors.get(*e) else { continue }; let (_, at) = l.bones_in_world(); let b = |n: &str| l.actor.bone(n).map_or(Vec3::ZERO, |i| at[i]);
            let (sl, sr, neck, hip) = (b("upperarm_l"), b("upperarm_r"), b("neck_01"), b("pelvis")); let across = (sr - sl).normalize_or(Vec3::X); let up = (neck - hip).normalize_or(Vec3::Y); let back = { let k = across.cross(up); let f = l.forward(); if k.dot(f) > 0.0 { -k } else { k } }.normalize_or(Vec3::Z); let half = (c.spec.size[0] * 0.5).min(sl.distance(sr) * 0.52); let mid = (sl + sr) * 0.5;
            c.hold(&|k| { let s = k * 2.0 - 1.0; mid + across * half * s + up * (0.055 * (1.0 - s * s) + 0.045) + back * (0.115 - 0.05 * s * s) });
            let mut bodies = vec![Body { a: hip, b: neck - up * 0.10, r: 0.155 }]; for (p, q, r) in [("upperarm_l", "lowerarm_l", 0.06), ("upperarm_r", "lowerarm_r", 0.06), ("thigh_l", "calf_l", 0.095), ("thigh_r", "calf_r", 0.095), ("calf_l", "foot_l", 0.07), ("calf_r", "foot_r", 0.07)] { bodies.push(Body { a: b(p), b: b(q), r }); }
            c.behind = Some((mid + back * 0.02, (back + up * 0.12).normalize_or(back))); c.step(dt, Vec3::new(1.6, 0.0, 0.7), &bodies, &ground);
        }
        self.cloths = cloths;
    }
    /// Physics owns it: it can fall, tumble and be pushed, and nobody is steering it.
    fn loose(&self, e: EntityId) -> bool { self.player != Some(e) && self.brains.get(e).is_none() && self.ecs.players.get(e).is_none() && matches!(self.ecs.bodies.get(e), Some(BodyType::Dynamic { .. })) && self.ecs.colliders.get(e).is_some() }
    pub fn physics(&mut self) -> &mut crate::physworld::PhysWorld { self.phys.get_or_insert_with(Default::default) }
    /// Walkers follow the ground: lifted out of it, kept on it when a step leads downhill, stopped by tree trunks, rocks, deep water and the edge of the world.
    fn stand_on_terrain(&mut self, ids: &[EntityId]) {
        let Some([hx, hz]) = self.open else { return };
        for &e in ids {
            let me = self.player == Some(e); if !me && self.brains.get(e).is_none() { continue; } let Some(half) = self.ecs.colliders.get(e).map(|c| match c { Collider::Aabb { half_extents } => *half_extents, Collider::Sphere { radius } => Vec3::splat(*radius) }) else { continue };
            let (Some(mut p), Some(mut v)) = (self.ecs.transforms.get(e).map(|t| t.position), self.ecs.velocities.get(e).map(|v| v.linear)) else { continue };
            for (c, r) in crate::vegetation::trunks_near(p, 3.0) { let d = Vec3::new(p.x - c.x, 0.0, p.z - c.z); let l = d.length(); let min = r + half.x * 0.8; if l < min && p.y - half.y < c.y + 2.0 { let n = d.normalize_or(Vec3::X); p += n * (min - l); let into = v.dot(n); if into < 0.0 { v -= n * into; } } }
            p.x = p.x.clamp(-hx, hx); p.z = p.z.clamp(-hz, hz);
            let h = crate::terrain::height(p.x, p.z); let deep = crate::terrain::WATER_LEVEL - 1.1; if h < deep { let g = crate::terrain::normal(p.x, p.z); let out = Vec3::new(-g.x, 0.0, -g.z).normalize_or_zero(); p += out * 0.06; let into = v.dot(out); if into < 0.0 { v -= out * into; } }
            let was = self.ecs.bodies.get(e).is_some_and(|b| b.grounded()); let feet = p.y - half.y; let mut stood = false;
            if feet <= h { p.y = h + half.y; if v.y < 0.0 { v.y = 0.0; } stood = true; } else if v.y <= 0.0 && feet - h < 0.28 && (was || feet - h < 0.05) { p.y = h + half.y; v.y = 0.0; stood = true; }
            if let Some(t) = self.ecs.transforms.get_mut(e) { t.position = p; } if let Some(x) = self.ecs.velocities.get_mut(e) { x.linear = v; }
            if stood { if let Some(BodyType::Dynamic { grounded, .. }) = self.ecs.bodies.get_mut(e) { *grounded = true; } }
        }
    }
    fn step_physics(&mut self, dt: f32, ids: &[EntityId]) {
        use crate::physworld::{Item, Walker};
        if self.dolls.is_empty() && self.phys.is_none() && !ids.iter().any(|&e| self.loose(e)) { return; }
        let mut items: Vec<Item> = vec![]; let mut walkers: Vec<(EntityId, Walker)> = vec![];
        for &e in ids {
            let (Some(t), v) = (self.ecs.transforms.get(e).copied(), self.ecs.velocities.get(e).copied().unwrap_or_default()) else { continue }; let loose = self.loose(e);
            let (body, col) = (self.ecs.bodies.get(e).copied(), self.ecs.colliders.get(e).copied());
            if self.dolls.iter().any(|d| d.0 == e) { continue; }
            let person = self.player == Some(e) || self.brains.get(e).is_some() || self.actors.get(e).is_some();
            if person { let (half, solid) = match col { Some(Collider::Aabb { half_extents }) => (half_extents, true), Some(Collider::Sphere { radius }) => (Vec3::splat(radius), true), None => (t.scale * 0.5, false) };
                let mass = if self.car.is_some() && self.player == Some(e) { 1200.0 } else { 75.0 };
                walkers.push((e, Walker { pos: t.position, vel: v.linear, half, mass, solid, grounded: false })); continue; }
            if let (Some(body), Some(col)) = (body, col) { items.push(Item { e, pos: t.position, rot: if matches!(body, BodyType::Static) && self.offsets.get(e).is_some() { Quat::IDENTITY } else { t.rotation }, vel: v.linear, ang: v.angular, col, body, loose }); }
        }
        let mut p = self.phys.take().unwrap_or_default(); let mut w: Vec<Walker> = Vec::with_capacity(walkers.len()); let who: Vec<EntityId> = walkers.into_iter().map(|(e, k)| { w.push(k); e }).collect();
        if self.open.is_some() { p.terrain(self.ecs.transforms.get(self.player.unwrap_or(EntityId { index: u32::MAX, generation: 0 })).map_or(Vec3::ZERO, |t| t.position)); }
        p.step(dt, self.gravity, &mut items, &mut w);
        // The ground is a thin sheet: whatever was squeezed through it is put back on top.
        if self.open.is_some() { for it in items.iter_mut().filter(|i| i.loose) { let h = crate::terrain::height(it.pos.x, it.pos.z); if it.pos.y < h - 0.8 { let up = match it.col { Collider::Aabb { half_extents } => half_extents.y, Collider::Sphere { radius } => radius }; it.pos.y = h + up; it.vel = Vec3::ZERO; } } }
        for it in items.into_iter().filter(|i| i.loose) {
            if let Some(t) = self.ecs.transforms.get_mut(it.e) { t.position = it.pos; t.rotation = it.rot; } if let Some(v) = self.ecs.velocities.get_mut(it.e) { v.linear = it.vel; v.angular = it.ang; } self.ecs.bodies.insert(it.e, it.body);
            if it.pos.y < -60.0 { self.debris.push((it.e, 1e9)); }
        }
        for (e, k) in who.into_iter().zip(w) { if !k.solid { continue; } if let Some(t) = self.ecs.transforms.get_mut(e) { t.position = k.pos; } if let Some(v) = self.ecs.velocities.get_mut(e) { v.linear = k.vel; }
            if k.grounded { if let Some(BodyType::Dynamic { grounded, .. }) = self.ecs.bodies.get_mut(e) { *grounded = true; } } }
        let mut heard = 0; for i in &p.impacts { if i.speed > 2.5 && heard < 4 { heard += 1; self.events.push(GameEvent::Impact { at: i.at.into(), speed: i.speed }); } }
        self.phys = Some(p);
        // Rubble is swept up after a while, oldest first when there is too much of it.
        for d in &mut self.debris { d.1 += dt; } let over = self.debris.len().saturating_sub(MAX_DEBRIS);
        let gone: Vec<EntityId> = self.debris.iter().enumerate().filter(|(i, d)| *i < over || d.1 > DEBRIS_SECONDS).map(|(_, d)| d.0).collect(); self.debris.retain(|d| !gone.contains(&d.0)); for e in gone { self.despawn(e); }
    }
    /// The person `e` goes limp, struck from `from` at `speed` m/s. Returns false when `e` is not drawn as a person. The entity stays, as a body on the ground, for a while.
    pub fn fall(&mut self, e: EntityId, from: Vec3, speed: f32) -> bool {
        if self.dolls.iter().any(|d| d.0 == e) { return true; } let Some(l) = self.actors.get(e) else { return false }; let (rot, at) = l.world_pose(); let actor = l.actor.clone(); let Some(c) = self.ecs.transforms.get(e).map(|t| t.position) else { return false };
        let away = c - from; let push = (Vec3::new(away.x, 0.0, away.z).normalize_or(Vec3::Z) + Vec3::Y * 0.35) * speed; let carry = self.ecs.velocities.get(e).map_or(Vec3::ZERO, |v| v.linear);
        self.drop_gear(e, push * 0.35);
        let Some(d) = self.physics().go_limp(&actor, &rot, &at, carry, push, c + Vec3::Y * 0.35 - away.normalize_or_zero() * 0.2) else { return false };
        self.dolls.push((e, d, 0.0)); self.brains.remove(e); if self.player != Some(e) { self.ecs.colliders.remove(e); self.ecs.bodies.remove(e); } if let Some(v) = self.ecs.velocities.get_mut(e) { *v = Velocity::default(); } true
    }
    pub(crate) fn keep_debris(&mut self, e: EntityId) { self.debris.push((e, -12.0)); }
    /// A blast reaches people already on the ground too.
    pub fn kick_fallen(&mut self, at: Vec3, radius: f32, speed: f32) { if let Some(p) = self.phys.as_mut() { for d in &self.dolls { p.kick(&d.1, at, radius, speed); } } }
    fn step_dolls(&mut self, dt: f32) {
        if self.dolls.is_empty() { return; } let Some(p) = self.phys.as_ref() else { return }; let mut gone = vec![];
        for (e, d, age) in &mut self.dolls { *age += dt; let Some(l) = self.actors.get_mut(*e) else { gone.push(*e); continue }; match p.limp_pose(d, &l.actor.clone()) { Some((r, a)) => l.hold(&r, &a), None => gone.push(*e) } if *age > DOLL_SECONDS && self.player != Some(*e) { gone.push(*e); } }
        let extra = self.dolls.len().saturating_sub(MAX_DOLLS); gone.extend(self.dolls.iter().filter(|d| self.player != Some(d.0)).take(extra).map(|d| d.0)); for e in gone { self.despawn(e); }
    }
    /// Replaces `e` with its pieces, flung away from `from`. The caller removes `e` itself.
    pub fn shatter(&mut self, e: EntityId, template: &str, from: Vec3, speed: f32) {
        let (Some(t), Some(r)) = (self.ecs.transforms.get(e).copied(), self.ecs.renderables.get(e).copied()) else { return }; let base = self.ecs.velocities.get(e).map_or(Vec3::ZERO, |v| v.linear);
        let ps = crate::physworld::pieces(template); if ps.is_empty() { return; } let total: f32 = ps.iter().map(|p| p.1.volume).sum(); let whole = self.phys.as_ref().and_then(|p| p.mass(e)).filter(|m| *m > 0.0);
        for (mesh, c) in ps {
            let at = t.position + t.rotation * c.centre; let d = at - from; let out = d.normalize_or(Vec3::Y); let half = c.verts.iter().fold(Vec3::splat(0.02), |a, v| a.max(v.abs()));
            let k = self.spawn_box(at, half, BodyType::dynamic(1.0, 0.1, 0.7), r.color); self.ecs.renderables.insert(k, Renderable { mesh_id: mesh, material_id: r.material_id, color: r.color });
            if let Some(x) = self.ecs.transforms.get_mut(k) { x.rotation = t.rotation; x.scale = Vec3::ONE; }
            if let Some(x) = self.ecs.velocities.get_mut(k) { x.linear = base * 0.6 + (out + Vec3::Y * 0.35) * speed / (1.0 + d.length()); x.angular = out.cross(Vec3::Y) * -speed; }
            let p = self.physics(); p.specify(k, crate::physworld::BodySpec { mass: Some(whole.map_or(c.volume * 600.0, |m| m * c.volume / total).max(0.05)), ..Default::default() }); p.hull(k, c.verts.clone()); self.debris.push((k, 0.0));
        }
        self.events.push(GameEvent::Blast { at: t.position.into(), radius: t.scale.max_element().max(0.5), fire: false });
    }
    /// Moves every person to where the simulation put them this tick.
    fn step_actors(&mut self, dt: f32, acted: bool) {
        let ground = |x: f32, z: f32| crate::terrain::height(x, z).max(crate::terrain::FLOOR);
        let ids: Vec<EntityId> = self.ecs.entities().filter(|&e| !self.parked(e) && self.actors.get(e).is_some()).collect();
        self.step_dolls(dt);
        // People notice each other: whoever speaks is looked at, otherwise the nearest person close by. Speakers turn to face their listener.
        let heads: Vec<(EntityId, Vec3, bool)> = ids.iter().filter(|e| !self.dolls.iter().any(|d| d.0 == **e)).filter_map(|&e| { let l = self.actors.get(e)?; Some((e, self.ecs.transforms.get(e)?.position + Vec3::Y * (l.actor.eye_height() - l.foot), l.features.line.is_some())) }).collect();
        for &(e, p, talking) in &heads { let near = heads.iter().filter(|h| h.0 != e).map(|h| (h, h.1.distance(p))).filter(|(h, d)| *d < if h.2 || talking { 7.0 } else { 4.0 }).min_by(|a, b| { let rank = |h: &(EntityId, Vec3, bool), d: f32| (!h.2, !(talking && self.player == Some(h.0)), d); rank(a.0, a.1).partial_cmp(&rank(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal) }).map(|(h, _)| (h.1, h.2));
            if let Some(l) = self.actors.get_mut(e) { l.look = near.map(|n| n.0); l.attend = (talking || near.is_some_and(|n| n.1)); } }
        for e in ids {
            if self.dolls.iter().any(|d| d.0 == e) { continue; }
            let Some(at) = self.ecs.transforms.get(e).map(|t| t.position) else { continue }; let me = self.player == Some(e);
            let air = me && !self.ecs.bodies.get(e).is_some_and(|b| b.grounded());
            if let Some(l) = self.actors.get_mut(e) { if me && acted && !l.armed { l.play("strike"); } l.step(dt, at, air, &ground); }
        }
    }

    fn step_core(&mut self) {
        let dt = STEP as f32 * self.time_scale;
        if !dt.is_finite() || dt <= 0.0 { return; }

        let focus = self.player_pos();
        self.streamer.update(focus);
        let ids: Vec<EntityId> = self.ecs.entities().filter(|&e| !self.parked(e)).collect();
        // NPC brains steer their bodies and show their state as tint.
        let player = self.player.and_then(|p| self.ecs.transforms.get(p)).map(|t| t.position);
        for &e in &ids {
            let Some(me) = self.ecs.transforms.get(e).map(|t| t.position) else { continue };
            let Some(brain) = self.brains.get_mut(e) else { continue };
            let before = brain.catches; let was_chasing = brain.state == crate::ai::AiState::Chase;
            let want = brain.think(me, player, dt);
            let caught = brain.catches > before; let tint = brain.tint();
            if !was_chasing && brain.state == crate::ai::AiState::Chase { self.events.push(GameEvent::GuardAlert); }
            if caught { self.events.push(GameEvent::Caught); self.health = (self.health - 25.0).max(0.0); if let Some(p) = player { self.knock = Some(Vec3::new(p.x - me.x, 0.0, p.z - me.z).normalize_or(Vec3::Z)); } }
            if let Some(r) = self.ecs.renderables.get_mut(e) { r.color = tint; }
            if let Some(v) = self.ecs.velocities.get_mut(e) {
                let k = (10.0 * dt).min(1.0);
                v.linear.x += (want.x - v.linear.x) * k; v.linear.z += (want.z - v.linear.z) * k;
            }
        }
        // Player control: camera-relative movement and jump.
        let inp = self.input;
        for &e in &ids {
            if self.car.is_some() && self.player == Some(e) { if self.helm.is_some() { self.sail(dt); } else { self.drive(e, dt, inp); } continue; }
            let (Some(pc), Some(b)) = (self.ecs.players.get(e).copied(), self.ecs.bodies.get(e).copied()) else { continue };
            let Some(v) = self.ecs.velocities.get_mut(e) else { continue };
            let fwd = Vec3::new(-inp.cam_yaw.sin(), 0.0, -inp.cam_yaw.cos());
            let right = Vec3::new(inp.cam_yaw.cos(), 0.0, -inp.cam_yaw.sin());
            let m = inp.move_input.clamp_length_max(1.0);
            let moving = inp.move_input.length_squared() > 0.01;
            let sprinting = inp.sprint && moving && self.stamina > 0.0;
            self.stamina = if sprinting { (self.stamina - 25.0 * dt).max(0.0) } else { (self.stamina + 15.0 * dt).min(MAX_STAMINA) };
            let speed = pc.move_speed * if sprinting { 1.8 } else { 1.0 };
            let want = (fwd * m.y + right * m.x) * speed;
            let k = (if b.grounded() { 14.0 } else { 7.0 } * dt).min(1.0); // half the steering authority in the air
            v.linear.x += (want.x - v.linear.x) * k;
            v.linear.z += (want.z - v.linear.z) * k;
            if let Some(d) = self.steer.take() { v.linear.x = d.x; v.linear.z = d.z; }
            if let Some(d) = self.knock.take() { v.linear.x = d.x * 7.5; v.linear.z = d.z * 7.5; v.linear.y = 4.0; } // hit response: a shove away from the guard
            if inp.jump_released && v.linear.y > 0.0 { v.linear.y -= 30.0 * dt; } // let go early, jump short
            let lock = self.moves.lock;
            let mv = &mut self.moves;
            if b.grounded() { mv.air_left = mv.air_jumps; }
            if self.jump.update(b.grounded(), v.linear.y, inp.jump_queued, &self.tuning) { v.linear.y = pc.jump_speed; self.events.push(GameEvent::Jumped); }
            else if inp.jump_queued && !b.grounded() && mv.air_left > 0 { mv.air_left -= 1; v.linear.y = pc.jump_speed * 0.92; self.events.push(GameEvent::Jumped); }
            // Dash: a short burst in the move direction (or straight ahead) that ignores gravity while it lasts.
            mv.dash_cd = (mv.dash_cd - dt).max(0.0);
            if mv.dash_speed > 0.0 && inp.dash_queued && mv.dash_cd <= 0.0 && mv.dash_t <= 0.0 {
                let d = if moving { Vec2::new(want.x, want.z).normalize_or_zero() } else { Vec2::new(fwd.x, fwd.z) };
                mv.dash_dir = d; mv.dash_t = mv.dash_secs; mv.dash_cd = mv.dash_cooldown + mv.dash_secs; self.events.push(GameEvent::Dashed);
            }
            if mv.dash_t > 0.0 { mv.dash_t -= dt; v.linear.x = mv.dash_dir.x * mv.dash_speed; v.linear.z = mv.dash_dir.y * mv.dash_speed; v.linear.y = v.linear.y.max(0.0); }
            match lock { crate::perspective::LockAxis::Z => v.linear.z = 0.0, crate::perspective::LockAxis::X => v.linear.x = 0.0, crate::perspective::LockAxis::None => {} }
            let ground_speed = Vec2::new(v.linear.x, v.linear.z).length();
            if b.grounded() && ground_speed > 1.0 {
                self.stride += ground_speed * dt;
                if self.stride >= 1.4 { self.stride -= 1.4; self.events.push(GameEvent::Footstep); }
            }
        }
        // Perspective lock: the player stays on the plane the camera was built for (side-scrollers never drift into the screen).
        if let (lock, Some(e)) = (self.moves.lock, self.player) { if let Some(t) = self.ecs.transforms.get_mut(e) { match lock { crate::perspective::LockAxis::Z => t.position.z = self.moves.lock_at, crate::perspective::LockAxis::X => t.position.x = self.moves.lock_at, crate::perspective::LockAxis::None => {} } } }
        self.input.jump_queued = false; self.input.dash_queued = false;
        // Integrate.
        for &e in &ids {
            if self.loose(e) { continue; }
            let body = self.ecs.bodies.get(e).copied();
            let Some(v) = self.ecs.velocities.get_mut(e) else { continue };
            if matches!(body, Some(BodyType::Dynamic { .. })) { v.linear.y += self.gravity * dt * if v.linear.y < 0.0 && self.player == Some(e) { 1.3 } else { 1.0 }; } // snappier falls
            let v = *v;
            if let Some(t) = self.ecs.transforms.get_mut(e) {
                if matches!(body, Some(BodyType::Static)) { continue; }
                t.position += v.linear * dt;
                if v.angular.length_squared() > 0.0 {
                    t.rotation = (Quat::from_scaled_axis(v.angular * dt) * t.rotation).normalize();
                }
            }
        }
        // Resolve dynamic bodies against static/kinematic colliders.
        let solids: Vec<(Vec3, Collider)> = ids.iter().filter_map(|&e| {
            match self.ecs.bodies.get(e)? { BodyType::Dynamic { .. } => None, _ => Some((self.ecs.transforms.get(e)?.position, *self.ecs.colliders.get(e)?)) }
        }).collect();
        for &e in &ids {
            if self.loose(e) { continue; }
            let Some(BodyType::Dynamic { mass, restitution, friction, .. }) = self.ecs.bodies.get(e).copied() else { continue };
            let (Some(c), Some(mut pos), Some(mut v)) = (self.ecs.colliders.get(e).copied(),
                self.ecs.transforms.get(e).map(|t| t.position), self.ecs.velocities.get(e).map(|v| v.linear)) else { continue };
            let mut grounded = false; let walks = self.car.is_none() && (self.player == Some(e) || self.brains.get(e).is_some());
            for _ in 0..2 {
                for &(sp, sc) in &solids {
                    let Some((n, depth)) = contact(pos, c, sp, sc) else { continue };
                    // People step up kerbs and stairs instead of walking into them.
                    if walks && n.y.abs() < 0.5 { if let (Collider::Aabb { half_extents: me }, Collider::Aabb { half_extents: it }) = (c, sc) { let rise = (sp.y + it.y) - (pos.y - me.y); if rise > 0.0 && rise < STEP_UP && v.y <= 0.5 { pos.y += rise + 0.001; v.y = v.y.max(0.0); grounded = true; continue; } } }
                    pos += n * depth;
                    let vn = v.dot(n);
                    if vn < 0.0 {
                        let bounce = if -vn > 1.5 { restitution } else { 0.0 };
                        v -= n * vn * (1.0 + bounce);
                        let tangent = v - n * v.dot(n);
                        v -= tangent * (friction * 8.0 * dt).min(1.0);
                    }
                    if n.y > 0.7 { grounded = true; }
                }
            }
            if let (Some([hx, hz]), true) = (self.fence, self.player == Some(e)) { pos.x = pos.x.clamp(-hx, hx); pos.z = pos.z.clamp(-hz, hz); }
            self.ecs.transforms.get_mut(e).unwrap().position = pos;
            self.ecs.velocities.get_mut(e).unwrap().linear = v;
            self.ecs.bodies.insert(e, BodyType::Dynamic { mass, restitution, friction, grounded });
        }
        if self.open.is_some() { self.stand_on_terrain(&ids); }
        self.step_afloat(dt);
        self.step_physics(dt, &ids);
        // Pickups and trigger zones react to the player.
        if let Some(pp) = self.player.and_then(|p| self.ecs.transforms.get(p)).map(|t| t.position) {
            for &e in &ids {
                let Some(c) = self.ecs.transforms.get(e).map(|t| t.position) else { continue };
                if let Some(pk) = self.pickups.get(e).copied() {
                    if c.distance(pp) < pk.radius + 0.5 { self.score += pk.value; self.events.push(GameEvent::PickedUp { value: pk.value }); self.despawn(e); continue; }
                }
                if let Some(t) = self.triggers.get_mut(e) { if t.update(c, pp) { self.events.push(GameEvent::ZoneEntered); } }
            }
        }
        let ids: Vec<EntityId> = ids.into_iter().filter(|&e| self.ecs.is_alive(e)).collect();
        let anim_vals: std::collections::BTreeMap<String, f64> = match (&self.anim, &self.game) { (Some(d), Some(g)) => d.var_names().into_iter().map(|n| { let x = g.var_now(self, &n); (n, x) }).collect(), _ => Default::default() };
        // Animation belongs to simulation time, so pause/slow motion affect physics and pose together.
        for &e in &ids {
            let Some(v) = self.ecs.velocities.get(e).copied() else { continue };
            if let Some(rig) = self.rigs.get_mut(e) {
                let speed = Vec2::new(v.linear.x, v.linear.z).length();
                if let Some(t) = self.ecs.transforms.get(e) {
                    let (c, side) = (t.position, t.rotation * Vec3::X * 0.14);
                    let h = |p: Vec3| crate::terrain::height(p.x, p.z) - crate::terrain::height(c.x, c.z);
                    rig.set_ground(h(c - side), h(c + side));
                }
                let grounded = self.ecs.bodies.get(e).is_some_and(|b| b.grounded());
                if self.player == Some(e) { if let Some(d) = self.anim.as_mut() {
                    let mut fired: Vec<String> = std::mem::take(&mut self.anim_pending);
                    for ev in self.events.get(self.tick_from..).unwrap_or(&[]) { match ev { GameEvent::Jumped => fired.push("jump".into()), GameEvent::Dashed => fired.push("dash".into()), GameEvent::Caught => fired.push("hit".into()), _ => {} } }
                    rig.driven = Some(d.step(dt, speed, grounded, v.linear.y, &fired, &|n| anim_vals.get(n).copied().unwrap_or(0.0)));
                } }
                rig.step(dt, speed, grounded, v.linear.y);
                if speed > 0.1 {
                    if let Some(t) = self.ecs.transforms.get_mut(e) {
                        t.rotation = Quat::from_rotation_y((-v.linear.x).atan2(-v.linear.z));
                    }
                }
            }
        }
    }

    /// Debug skeleton: a small bright sphere on every joint of every rig, placed with the same model matrix as its mesh.
    pub fn skeleton_debug(&self) -> Vec<DrawItem> {
        let mut out = vec![];
        for e in self.ecs.entities() {
            let (Some(rig), Some(t)) = (self.rigs.get(e), self.ecs.transforms.get(e)) else { continue };
            let model = glam::Mat4::from_rotation_translation(t.rotation, t.position - Vec3::Y * 0.9);
            for w in &rig.world {
                out.push(DrawItem { mesh_id: 2, material_id: 0, color: [1.0, 0.25, 0.1, 1.0], skin: vec![],
                    model: model * glam::Mat4::from_translation(w.w_axis.truncate()) * glam::Mat4::from_scale(Vec3::splat(0.11)) });
            }
        }
        out
    }

    pub fn draw_list(&self) -> Vec<DrawItem> {
        let cloth: Vec<DrawItem> = self.cloths.iter().filter_map(|c| c.1.item()).collect();
        self.ecs.entities().filter(|&e| !self.parked(e) || (self.open.is_some() && self.actors.get(e).is_none())).filter_map(|e| {
            let r = self.ecs.renderables.get(e)?; let t = self.ecs.transforms.get(e)?;
            let rig = self.rigs.get(e);
            let model = if rig.is_some() {
                // Physics proxy is a box; the mesh lives in metre-scale bind coordinates from its feet.
                glam::Mat4::from_rotation_translation(t.rotation, t.position - Vec3::Y * 0.9)
            } else if let Some((_, o)) = self.offsets.get(e) { glam::Mat4::from_scale_rotation_translation(t.scale, t.rotation, t.position + t.rotation * *o) } else { t.model_matrix() };
            let mut main = DrawItem { mesh_id: r.mesh_id, material_id: r.material_id, model, color: r.color,
                skin: rig.map_or_else(Vec::new, |r| r.skin_matrices.clone()) };
            if let Some(id) = self.offsets.get(e).and_then(|(n, _)| crate::prop::mesh_of(n)) { main.mesh_id = id; main.material_id = 1; return Some(vec![main]); }
            if let Some(l) = self.actors.get(e) { if let Some(id) = crate::actor::mesh_of(&l.actor.name) { main = DrawItem { mesh_id: id, material_id: 1, model: l.model, color: [crate::actor::layer_of(id) as f32, 1.0, 1.0, 1.0], skin: l.palette.clone() }; return Some(std::iter::once(main).chain(l.gear_places().into_iter().filter_map(|(n, m)| Some(DrawItem { mesh_id: crate::prop::mesh_of(&n)?, material_id: 1, model: m, color: [1.0; 4], skin: vec![] }))).collect()); } }
            let glow = crate::sdfmodel::lights_of(r.mesh_id).map(|(id, c)| DrawItem { mesh_id: id, material_id: crate::material::GLOW_MATERIAL, model, color: [c[0], c[1], c[2], r.color[3]], skin: vec![] });
            Some(std::iter::once(main).chain(glow).collect::<Vec<_>>())
        }).flatten().chain(cloth).collect()
    }
    /// Dynamic accent lights for the frame: pulsing gold glow on each live coin, a cyan beacon over each trigger zone,
    /// and warm headlights plus a roof marker on the imported vehicle slot (mesh 4). Capped at lighting::MAX_LIGHTS.
    pub fn lights(&self, t: f32) -> Vec<crate::lighting::LocalLight> {
        use crate::lighting::LocalLight as L;
        let mut out = vec![];
        for (i, e) in self.ecs.entities().filter(|&e| !self.parked(e)).enumerate() {
            let Some(tr) = self.ecs.transforms.get(e) else { continue };
            if self.pickups.get(e).is_some() {
                out.push(L::point(tr.position + Vec3::Y * 0.4, Vec3::new(1.0, 0.72, 0.25), 16.0 * (0.85 + 0.15 * (t * 3.0 + i as f32).sin()), 4.5));
            } else if self.triggers.get(e).is_some() {
                out.push(L::point(tr.position + Vec3::Y * 2.5, Vec3::new(0.25, 0.75, 1.0), 40.0, 9.0));
            } else if self.ecs.renderables.get(e).is_some_and(|r| r.mesh_id == 4) {
                let m = tr.model_matrix(); let fwd = m.transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
                for side in [-0.45f32, 0.45] {
                    out.push(L::spot(m.transform_point3(Vec3::new(side, 0.1, 1.05)), (fwd - Vec3::Y * 0.35).normalize(), 0.88, Vec3::new(1.0, 0.86, 0.62), 22.0, 14.0));
                }
                out.push(L::point(m.transform_point3(Vec3::new(0.0, 1.3, 0.0)), Vec3::new(1.0, 0.35, 0.12), 5.0, 3.5));
            }
        }
        let eye = self.player_pos(); let mut near: Vec<(f32, Vec3, f32, f32)> = self.fires.iter().filter_map(|(e, k)| { let p = self.fire_at(*e)?; Some((p.distance(eye), p, *k, e.index as f32 * 2.4)) }).filter(|x| x.0 < 45.0).collect(); near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let dark = { let w = crate::environment::weather(); (0.30 + 0.70 * w.3 + 0.15 * w.2).min(1.0) }; let mut lit: Vec<(f32, Vec3, f32, Vec3)> = self.lamps.iter().filter_map(|(e, k, c)| { let p = self.lamp_at(*e)?; Some((p.distance(eye), p, *k, *c)) }).filter(|x| x.0 < 60.0).collect(); lit.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p, k, c) in lit.into_iter().take(12).rev() { out.insert(0, L::point(p, c * c * 1.25, 40.0 * k * dark, 11.0 + 9.0 * k.sqrt())); }
        for (_, p, k, s) in near.into_iter().take(6).rev() { let f = 0.82 + 0.10 * (t * 11.0 + s).sin() + 0.08 * (t * 23.7 + s * 3.0).sin(); out.insert(0, L::point(p + Vec3::new((t * 7.0 + s).sin() * 0.04, 0.95 * k.sqrt(), (t * 9.1 + s).cos() * 0.04), Vec3::new(1.0, 0.50, 0.16), 34.0 * k * f, 7.0 + 5.0 * k.sqrt())); }
        for (at, r, age) in self.flashes.iter().rev().take(3) { let k = (-age * 7.0).exp(); out.insert(0, L::point(*at + Vec3::Y * 0.8, Vec3::new(1.0, 0.55, 0.18), 420.0 * k, r * 3.0)); }
        out.truncate(crate::lighting::MAX_LIGHTS); out
    }
    /// How bright the lightning is right now: a stroke, a shorter second one, and a fading sky.
    pub fn flash(&self) -> f32 { let Some((t, k)) = self.lightning else { return 0.0 }; let hit = |at: f32, fade: f32| if t >= at { (-(t - at) * fade).exp() } else { 0.0 }; k * (hit(0.0, 22.0) + 0.55 * hit(0.11, 30.0) + 0.9 * hit(0.21, 9.0)).min(1.4) }
    /// Where a lamp's light comes from: just under the top of the thing.
    pub fn lamp_at(&self, e: EntityId) -> Option<Vec3> { if let Some(l) = self.actors.get(e) { return l.gear_places().first().map(|(n, m)| m.transform_point3(Vec3::Y * crate::prop::load(n).map_or(0.2, |p| p.hi.y * 0.4))); } let t = self.ecs.transforms.get(e)?; let h = match self.offsets.get(e) { Some((n, _)) => crate::prop::load(n).map_or(0.3, |p| p.size().y * 0.5 * t.scale.y), None => t.scale.y * 0.5 }; let hangs = self.offsets.get(e).is_some_and(|(n, _)| n == "chandelier"); /* its candles stand round the bottom */ Some(t.position + Vec3::Y * (h * if hangs { -0.25 } else if h > 1.5 { 0.86 } else { 0.5 })) }
    /// Where the flames of a burning thing start: the top of it.
    pub fn fire_at(&self, e: EntityId) -> Option<Vec3> { let t = self.ecs.transforms.get(e)?; let h = match self.offsets.get(e) { Some((n, _)) => crate::prop::load(n).map_or(0.3, |p| p.size().y * 0.5 * t.scale.y), None => t.scale.y * 0.5 }; Some(t.position + Vec3::Y * (h * 0.7)) }
    /// Direction the player's face points (models face -Z before rotation).
    pub fn player_forward(&self) -> Vec3 { self.player.and_then(|p| self.ecs.transforms.get(p)).map(|t| t.rotation * Vec3::NEG_Z).unwrap_or(Vec3::NEG_Z) }
    pub fn player_velocity(&self) -> Vec3 { self.player.and_then(|p| self.ecs.velocities.get(p)).map(|v| v.linear).unwrap_or(Vec3::ZERO) }
    pub fn player_pos(&self) -> Vec3 { self.player.and_then(|p| self.ecs.transforms.get(p)).map(|t| t.position).unwrap_or(Vec3::ZERO) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn floor(s: &mut Sim) { s.spawn_box(Vec3::new(0.0, -0.5, 0.0), Vec3::new(20.0, 0.5, 20.0), BodyType::Static, [1.0; 4]); }

    #[test]
    fn one_second_is_sixty_steps() {
        let mut c = Clock::new(); let mut n = 0;
        for _ in 0..100 { n += c.advance(0.01); }
        assert_eq!(n, 60);
    }
    #[test]
    fn huge_hitch_is_capped() { assert_eq!(Clock::new().advance(5.0), 15); }

    #[test]
    fn dropped_body_lands_on_floor_and_is_grounded() {
        let mut s = Sim::empty(); floor(&mut s);
        let b = s.spawn_box(Vec3::new(0.0, 10.0, 0.0), Vec3::splat(0.5), BodyType::dynamic(1.0, 0.3, 0.5), [1.0; 4]);
        for _ in 0..300 { s.step(); }
        let y = s.ecs.transforms.get(b).unwrap().position.y;
        let v = s.ecs.velocities.get(b).unwrap().linear;
        assert!((y - 0.5).abs() < 0.05, "y={y}");
        assert!(v.is_finite() && v.length() < 0.5);
        assert!(s.ecs.bodies.get(b).unwrap().grounded());
    }
    #[test]
    fn sphere_lands_on_floor() {
        let mut s = Sim::empty(); floor(&mut s);
        let b = s.spawn_sphere(Vec3::new(0.0, 10.0, 0.0), 0.5, BodyType::dynamic(1.0, 0.6, 0.3), [1.0; 4]);
        for _ in 0..600 { s.step(); }
        assert!((s.ecs.transforms.get(b).unwrap().position.y - 0.5).abs() < 0.05);
    }
    #[test]
    fn wall_stops_horizontal_body() {
        let mut s = Sim::empty(); s.gravity = 0.0;
        s.spawn_box(Vec3::new(5.0, 0.0, 0.0), Vec3::new(0.5, 2.0, 2.0), BodyType::Static, [1.0; 4]);
        let b = s.spawn_box(Vec3::ZERO, Vec3::splat(0.5), BodyType::dynamic(1.0, 0.0, 0.0), [1.0; 4]);
        s.ecs.velocities.get_mut(b).unwrap().linear = Vec3::new(10.0, 0.0, 0.0);
        for _ in 0..120 { s.step(); }
        let x = s.ecs.transforms.get(b).unwrap().position.x;
        assert!(x <= 4.0 + 1e-3, "passed through wall: x={x}");
        assert!(s.ecs.velocities.get(b).unwrap().linear.x <= 1e-3);
    }
    #[test]
    fn player_moves_along_input_and_jumps() {
        let mut s = Sim::empty(); floor(&mut s);
        let p = s.spawn_box(Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.4, 0.9, 0.4), BodyType::dynamic(70.0, 0.0, 0.0), [1.0; 4]);
        s.ecs.players.insert(p, PlayerController { move_speed: 6.0, jump_speed: 8.0 });
        for _ in 0..5 { s.step(); }
        assert!(s.ecs.bodies.get(p).unwrap().grounded());
        s.input.move_input = Vec2::new(1.0, 1.0);
        for _ in 0..60 { s.step(); }
        let pos = s.ecs.transforms.get(p).unwrap().position;
        assert!(pos.x > 1.0 && pos.z < -1.0, "pos={pos}");
        s.input.jump_queued = true;
        s.step();
        assert!(s.ecs.velocities.get(p).unwrap().linear.y > 0.0);
    }
    #[test]
    fn time_scale_quarter_moves_quarter_distance() {
        let run = |ts: f32| {
            let mut s = Sim::empty(); s.gravity = 0.0; s.time_scale = ts;
            let b = s.spawn_box(Vec3::ZERO, Vec3::splat(0.5), BodyType::dynamic(1.0, 0.0, 0.0), [1.0; 4]);
            s.ecs.velocities.get_mut(b).unwrap().linear = Vec3::X;
            for _ in 0..120 { s.step(); }
            s.ecs.transforms.get(b).unwrap().position.x
        };
        let ratio = run(0.25) / run(1.0);
        assert!((ratio - 0.25).abs() < 1e-3, "ratio={ratio}");
    }
    #[test]
    fn demo_world_stays_finite() {
        let mut s = Sim::demo();
        for _ in 0..1000 { s.step(); }
        assert!(s.draw_list().iter().all(|d| d.model.is_finite()));
        assert!(s.player_pos().y > 0.5);
    }
    #[test]
    fn fixed_step_drives_skin_and_paused_time_freezes_pose() {
        let mut s = Sim::demo();
        for _ in 0..120 { s.step(); }
        let p = s.player.unwrap();
        let idle = s.rigs.get(p).unwrap().skin_matrices.clone();
        s.input.move_input = Vec2::X;
        for _ in 0..30 { s.step(); }
        let moving = s.rigs.get(p).unwrap().skin_matrices.clone();
        assert!(!idle[9].abs_diff_eq(moving[9], 0.01));
        let rendered = s.draw_list().into_iter().find(|d| d.mesh_id == 3).unwrap();
        assert_eq!(rendered.skin.len(), crate::character::JOINT_COUNT);
        assert_eq!(rendered.material_id, 3);
        s.time_scale = 0.0;
        for _ in 0..60 { s.step(); }
        assert_eq!(s.rigs.get(p).unwrap().skin_matrices, moving);
    }

    #[test]
    fn far_entities_park_and_wake_as_the_player_crosses_chunks() {
        let mut s = Sim::empty(); s.gravity = 0.0;
        let p = s.spawn_box(Vec3::new(1.0, 1.0, 1.0), Vec3::splat(0.4), BodyType::dynamic(1.0, 0.0, 0.0), [1.0; 4]);
        s.player = Some(p);
        let far = s.spawn_box(Vec3::new(100.0, 1.0, 1.0), Vec3::splat(0.4), BodyType::Static, [1.0; 4]);
        s.stream(far);
        s.step();
        assert!(s.parked(far) && s.draw_list().len() == 1);
        s.ecs.transforms.get_mut(p).unwrap().position.x = 90.0;
        s.step();
        assert!(!s.parked(far) && s.draw_list().len() == 2);
    }
    #[test]
    fn demo_world_lights_coins_zone_and_vehicle() {
        let s = Sim::demo(); let l = s.lights(0.0);
        assert!(l.len() <= crate::lighting::MAX_LIGHTS);
        assert_eq!(l.iter().filter(|x| x.color.x > 0.9 && x.color.y > 0.6 && x.cone_cos < -1.5 && x.radius < 5.0).count(), 4, "one glow per coin");
        assert!(l.iter().any(|x| x.color.z > 0.9 && x.color.x < 0.5), "zone beacon");
        assert_eq!(l.iter().filter(|x| x.cone_cos > 0.0).count(), 2, "two headlights");
        assert!(l.iter().all(|x| x.pos.is_finite() && x.intensity > 0.0));
        assert_ne!(s.lights(0.0)[0].intensity, s.lights(0.5)[0].intensity, "coin glow pulses");
    }
    #[test]
    fn guard_in_world_chases_and_pickups_and_zone_score() {
        let mut s = Sim::empty(); floor(&mut s);
        let p = s.spawn_box(Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.4, 0.9, 0.4), BodyType::dynamic(70.0, 0.0, 0.0), [1.0; 4]);
        s.ecs.players.insert(p, PlayerController { move_speed: 6.0, jump_speed: 8.0 }); s.player = Some(p);
        let g = s.spawn_guard(Vec3::new(4.0, 0.9, 0.0), vec![]);
        s.spawn_pickup(Vec3::new(0.0, 0.8, -3.0), 10);
        s.spawn_trigger(Vec3::new(0.0, 0.5, -6.0), Vec3::new(2.0, 2.0, 1.0));
        for _ in 0..10 { s.step(); }
        assert_eq!(s.brains.get(g).unwrap().state, crate::ai::AiState::Chase);
        s.input.move_input = Vec2::new(0.0, 1.0);
        for _ in 0..90 { s.step(); }
        assert_eq!(s.score, 10);
        assert!(s.events.contains(&GameEvent::PickedUp { value: 10 }) && s.events.contains(&GameEvent::ZoneEntered));
        assert!(s.pickups.get(p).is_none() && s.ecs.entities().count() == 4, "pickup despawned");
    }
}
#[cfg(test)] mod feel_tests {
    use super::*;
    fn apex(release: bool) -> f32 { let mut s = Sim::demo(); for _ in 0..90 { s.step(); } let y0 = s.player_pos().y; s.input.jump_queued = true; let mut top = y0;
        for _ in 0..90 { s.input.jump_released = release; s.step(); s.input.jump_queued = false; top = top.max(s.player_pos().y); } top - y0 }
    #[test] fn releasing_jump_early_makes_a_shorter_hop() { let (full, short) = (apex(false), apex(true)); assert!(full > 1.2 && short < full * 0.7, "full {full} short {short}"); }
    #[test] fn falling_is_snappier_than_rising() {
        let mut s = Sim::demo(); for _ in 0..90 { s.step(); } let g0 = s.player_pos().y; s.input.jump_queued = true; let (mut up, mut down) = (0, 0);
        for _ in 0..120 { s.step(); s.input.jump_queued = false; let vy = s.player_velocity().y; if s.player_pos().y > g0 + 0.05 { if vy > 0.0 { up += 1; } else if vy < 0.0 { down += 1; } } }
        assert!(up > 10 && down < up, "airborne rising {up} steps vs falling {down}");
    }
    #[test] fn a_catch_shoves_the_player_away() {
        let mut s = Sim::demo(); for _ in 0..60 { s.step(); } let p0 = s.player_pos(); s.knock = Some(Vec3::X); for _ in 0..20 { s.step(); }
        assert!(s.player_pos().x > p0.x + 0.8, "knocked back {}", s.player_pos().x - p0.x);
    }
}
