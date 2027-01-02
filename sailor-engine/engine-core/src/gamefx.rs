//! Glue between the simulation and the systems that used to sit unconnected: gameplay events drive particles, camera shake already
//! comes from `feel`; a catch ragdolls the player (Rapier), [B] smashes the nearest block into Voronoi rubble, [V] summons a drivable
//! car (suspension, tyres, gearbox) that can splash through the lake. Everything is stepped at the sim's fixed rate.
use crate::{ai::GameEvent, ecs::{BodyType, Collider}, fracture, particles::{Kind, ParticleSystem}, ragdoll_phys::{Part, PhysRagdoll, PARTS}, sim::{DrawItem, Sim, STEP}, terrain, vehicle::{Input as CarInput, Vehicle, VehicleSpec}, water};
use glam::{Mat4, Quat, Vec3};
use crate::{animation::Rig, fluid::FluidGrid};

#[derive(Default, Clone, Copy)] pub struct FxInput { pub toggle_car: bool, pub smash: bool, pub throttle: f32, pub brake: f32, pub steer: f32 }
pub struct GameFx { ragdoll: Option<(PhysRagdoll, f32)>, rubble: Option<(fracture::Rubble, f32)>, car: Option<Vehicle>, pub driving: bool, in_water: bool, pub cues: Vec<water::Cue>, wheel_roll: f32, pub tick: u64, smoke: Option<(FluidGrid, f32)>, spawn_pelvis: Vec3 }
const ARENA: f32 = 19.0;
/// Ground under the car: flat arena floor, blending into the real terrain (and lake bed) outside it.
pub fn car_ground(x: f32, z: f32) -> f32 { let e = x.abs().max(z.abs()); let w = ((e - 21.0) / 4.0).clamp(0.0, 1.0); let w = w * w * (3.0 - 2.0 * w); terrain::height(x, z).min(40.0) * w }

impl GameFx {
    pub fn new() -> Self { Self { ragdoll: None, rubble: None, car: None, driving: false, in_water: false, cues: vec![], wheel_roll: 0.0, tick: 0, smoke: None, spawn_pelvis: Vec3::ZERO } }
    pub fn ragdolled(&self) -> bool { self.ragdoll.is_some() }
    pub fn car_velocity(&self) -> Vec3 { self.car.as_ref().map(|c| c.velocity()).unwrap_or(Vec3::ZERO) }
    pub fn car_pos(&self) -> Option<Vec3> { self.car.as_ref().map(|c| c.position()) }
    /// One fixed step. `sim.events` holds only this step's events (call straight after `sim.step()`).
    pub fn step(&mut self, sim: &mut Sim, vfx: &mut ParticleSystem, inp: FxInput) {
        self.tick += 1; let pp = sim.player_pos(); let feet = pp - Vec3::Y * 0.85;
        // A storm at night has lightning every so often, sometimes near, mostly far.
        let w = crate::environment::weather(); if w.0 > 0.7 && w.3 > 0.5 && sim.lightning.is_none() { let beat = sim.tick / 60; if sim.tick % 60 == 0 && beat > 4 { let r = (beat.wrapping_mul(2654435761) >> 7) % 97; if r < 6 { sim.lightning = Some((0.0, 0.35 + r as f32 * 0.11)); } } } crate::renderer::set_lightning(sim.flash());
        let eye = sim.player_pos(); for (i, (e, k)) in sim.fires.clone().into_iter().enumerate() { let Some(p) = sim.fire_at(e) else { continue }; if p.distance(eye) > 60.0 { continue; } let s = k.sqrt(); let a = (sim.tick as f32 * 2.399 + i as f32).sin_cos(); let q = p + Vec3::new(a.0, 0.0, a.1) * 0.12 * s;
            // Sheets of flame, each half a second behind the last: they cross-fade, so the fire never blinks. Big fires have two more around the first.
            if sim.tick % 30 == 0 || self.tick < 2 { let n = if k > 0.8 { 3 } else { 1 }; for j in 0..n { let o = if j == 0 { Vec3::ZERO } else { Vec3::new((j as f32 * 2.1 + i as f32).cos(), -0.05, (j as f32 * 2.1 + i as f32).sin()) * 0.20 * s }; let h = s * if j == 0 { 1.15 } else { 0.78 }; vfx.emit(Kind::Flame, p + o - Vec3::Y * 0.06 * s, Vec3::Y, 0.0, (0.0, 0.0), (1.0, 1.0), (h, h), 1); } }
            if (sim.tick + i as u64 * 5) % 14 == 0 { vfx.emit(Kind::Smoke, p + Vec3::Y * 1.15 * s, Vec3::Y, 0.3, (0.6, 1.2), (1.6, 3.0), (0.14 * s, 0.26 * s), 1); } if (sim.tick + i as u64 * 3) % 11 == 0 { vfx.emit(Kind::Spark, q + Vec3::Y * 0.3 * s, Vec3::Y, 0.5, (1.0, 3.0), (0.5, 1.4), (0.006, 0.013), 1); } }
        // A burning lamp has a soft glow around its flame after dark.
        if crate::environment::weather().3 > 0.3 { for (i, (e, k, _)) in sim.lamps.clone().into_iter().enumerate() { if sim.tick % 30 != 0 && self.tick > 1 { continue; } if sim.actors.get(e).is_some() { continue; } let _ = i; let Some(p) = sim.lamp_at(e) else { continue }; let r = 0.62 * k.sqrt(); if p.distance(eye) < 60.0 { vfx.emit(Kind::Glow, p, Vec3::Y, 0.0, (0.0, 0.0), (1.0, 1.0), (r, r), 1); } } }
        for e in sim.new_events().to_vec() { match e {
            GameEvent::Footstep if crate::environment::weather().1 > 0.3 => vfx.emit(Kind::Spray, feet, Vec3::Y, 0.9, (0.6, 1.5), (0.15, 0.3), (0.010, 0.022), 9),
            GameEvent::Footstep => vfx.emit(Kind::Dust, feet, Vec3::Y, 0.8, (0.1, 0.35), (0.25, 0.5), (0.03, 0.07), 2),
            GameEvent::Jumped => if crate::environment::weather().1 > 0.3 { vfx.emit(Kind::Spray, feet, Vec3::Y, 0.9, (0.8, 2.2), (0.2, 0.4), (0.012, 0.026), 22) } else { vfx.dust_puff(feet, 0.35) },
            GameEvent::Impact { at, speed } if speed > 3.5 => vfx.emit(Kind::Dust, Vec3::from(at) - Vec3::Y * 0.2, Vec3::Y, 1.0, (0.4, 1.6), (0.5, 1.1), (0.15, 0.35), (speed as u32).min(10)),
            GameEvent::Shot { at, dir, size } => { let (p, d) = (Vec3::from(at), Vec3::from(dir)); vfx.emit(Kind::Smoke, p + d * size, d, 0.35, (3.0 * size, 9.0 * size), (1.6, 3.4), (0.45 * size, 0.9 * size), 26); vfx.emit(Kind::Fire, p, d, 0.25, (6.0 * size, 16.0 * size), (0.06, 0.16), (0.3 * size, 0.6 * size), 40); vfx.emit(Kind::Spark, p, d, 0.4, (8.0, 20.0), (0.2, 0.6), (0.03, 0.06), 20); }
            GameEvent::Clash { at, dir, size } => { let (p, d) = (Vec3::from(at), Vec3::from(dir)); vfx.emit(Kind::Spark, p, d + Vec3::Y * 0.5, 0.9, (2.0, 8.5 * size), (0.18, 0.55), (0.012, 0.03), (26.0 * size) as u32); vfx.emit(Kind::Fire, p, Vec3::Y, 1.0, (0.1, 0.4), (0.04, 0.08), (0.10 * size, 0.16 * size), 3); }
            GameEvent::Struck { at, dir, size } => { let (p, d) = (Vec3::from(at), Vec3::from(dir)); vfx.emit(Kind::Spark, p, d + Vec3::Y * 0.3, 0.7, (1.5, 6.0 * size), (0.10, 0.32), (0.008, 0.018), 14); }
            GameEvent::Splash { at, size } => { let p = Vec3::from(at); vfx.emit(Kind::Spray, p, Vec3::Y, 0.22, (4.0 * size.sqrt(), 11.0 * size.sqrt()), (0.9, 1.7), (0.18 * size, 0.42 * size), 70); vfx.emit(Kind::Spray, p, Vec3::Y, 0.9, (2.0, 6.0), (0.5, 1.1), (0.10 * size, 0.25 * size), 50); }
            GameEvent::Blast { at, radius, fire: true } => { vfx.explosion(at.into(), (radius * 0.28).clamp(0.5, 3.0)); vfx.dust_puff(at.into(), radius * 0.3); }
            GameEvent::Blast { at, radius, fire: false } => { let p = Vec3::from(at); for k in 0..4 { vfx.emit(Kind::Dust, p + Vec3::new((k as f32 - 1.5) * radius * 0.3, (k % 2) as f32 * 0.5 - 0.3, 0.0), Vec3::Y, 1.4, (0.5, 2.2), (0.9, 2.0), (0.4, 0.9), 7); } }
            GameEvent::PickedUp { .. } => vfx.emit(Kind::Spark, pp + Vec3::Y * 0.3, Vec3::Y, 1.2, (2.0, 4.5), (0.4, 0.9), (0.05, 0.1), 18),
            GameEvent::Caught if self.ragdoll.is_none() => {
                self.spawn_pelvis = Vec3::new(pp.x, pp.y + 0.1, pp.z); let mut r = PhysRagdoll::humanoid([pp.x, pp.y + 0.1, pp.z], 0.0); let back = -sim.player_forward();
                r.hit(Part::Torso, [back.x * 5.0, 3.5, back.z * 5.0]); self.ragdoll = Some((r, 0.0)); vfx.dust_puff(feet, 1.4);
            }
            _ => {} } }
        if let Some((r, age)) = &mut self.ragdoll { r.step(STEP as f32); *age += STEP as f32;
            if let Some(p) = sim.player { if let Some(v) = sim.ecs.velocities.get_mut(p) { v.linear.x = 0.0; v.linear.z = 0.0; } }
            if *age > 2.2 { let pel = r.position(Part::Pelvis); if let Some(p) = sim.player { if let Some(t) = sim.ecs.transforms.get_mut(p) { t.position.x = pel[0].clamp(-ARENA, ARENA); t.position.z = pel[2].clamp(-ARENA, ARENA); } } self.ragdoll = None; } }
        self.drive_smoke(sim, vfx); self.drive_rig(sim);
        if inp.smash && self.rubble.is_none() { self.smash_nearest(sim, vfx); }
        if let Some((r, age)) = &mut self.rubble { r.step(STEP as f32); *age += STEP as f32; if *age > 6.0 { self.rubble = None; } }
        if inp.toggle_car {
            if self.driving { self.driving = false; } else {
                let at = self.car.as_ref().map(|c| c.position()).filter(|p| p.distance(pp) < 12.0).unwrap_or_else(|| { let f = sim.player_forward(); let p = pp + f * 5.0 + Vec3::Y * 0.2; self.car = Some(Vehicle::new(VehicleSpec::default(), Vec3::new(p.x, 1.0, p.z))); p });
                let _ = at; self.driving = true; }
        }
        if let Some(car) = &mut self.car {
            let ci = if self.driving { CarInput { throttle: inp.throttle, brake: inp.brake, steer: inp.steer } } else { CarInput { brake: 0.3, ..Default::default() } };
            for _ in 0..((STEP / 0.008333).round().max(1.0) as usize) { car.step(ci, &car_ground); } // vehicle integrates at 120 Hz
            let p = car.position(); let lim = ARENA + 40.0; let h = car_ground(p.x, p.z);
            if p.y < h - 4.0 || p.x.abs() > lim || p.z.abs() > lim { let to = Vec3::new(0.0, 1.0, 4.0); *car = Vehicle::new(VehicleSpec::default(), to); }
            self.wheel_roll += car.forward_speed() * STEP as f32 / 0.34;
            // lake: splash cue + spray when the car enters water at speed
            let wet = car_ground(p.x, p.z) < terrain::WATER_LEVEL - 0.1; let sp = car.velocity().length();
            if wet { if !self.in_water { self.cues.push(water::cue_for(water::WaterEvent::Splash { speed: sp, mass: 1300.0 })); }
                if self.tick % 3 == 0 { vfx.emit(Kind::Dust, Vec3::new(p.x, terrain::WATER_LEVEL, p.z), Vec3::Y, 0.9, (1.0, 2.5 + sp * 0.2), (0.4, 0.9), (0.1, 0.22), 6); } }
            if self.in_water && !wet { self.cues.push(water::cue_for(water::WaterEvent::Exit)); } self.in_water = wet;
        }
        if self.cues.len() > 8 { self.cues.drain(..self.cues.len() - 8); }
    }
    /// A real fluid sim feeds the particle renderer: the solver decides where smoke goes, particles are born with its velocity.
    fn drive_smoke(&mut self, sim: &Sim, vfx: &mut ParticleSystem) {
        let _ = sim;
        let src = match (&self.rubble, &self.car, self.driving) { (Some((rb, age)), _, _) if *age < 3.0 => Some(rb.centre_of(0)), (_, Some(c), true) if c.velocity().length() > 3.0 => Some(c.position() - c.rotation() * Vec3::Z * 2.2 + Vec3::Y * 0.1), _ => None };
        if let Some(p) = src { if self.smoke.is_none() { self.smoke = Some((FluidGrid::new(16, 0.35, p - Vec3::new(2.8, 0.2, 2.8)), 0.0)); } }
        let Some((f, age)) = &mut self.smoke else { return };
        if let Some(p) = src { let o = f.origin; if p.x > o.x + 0.6 && p.x < o.x + 5.0 && p.z > o.z + 0.6 && p.z < o.z + 5.0 && p.y > o.y { f.add_source(p, 0.5, 1.4, 3.0, Vec3::ZERO); } else { self.smoke = None; return; } }
        if self.tick % 2 == 0 { f.step(STEP as f32 * 2.0); }
        *age += STEP as f32; let mut n = 0u32; let o = f.origin; let c = f.cell;
        if self.tick % 3 == 0 { for k in 0..16 { for j in 0..16 { for i in 0..16 { if n > 6 { break; }
            let p = o + Vec3::new(i as f32 + 0.5, j as f32 + 0.5, k as f32 + 0.5) * c; let d = f.density_at(p);
            if d > 0.5 && (i * 7 + j * 3 + k * 5 + self.tick as usize) % 11 == 0 { let v = f.velocity_at(p); vfx.emit(Kind::Smoke, p, v.normalize_or(Vec3::Y), 0.1, (v.length().min(2.5), v.length().min(2.5) + 0.2), (1.2, 2.2), (0.3, 0.6), 1); n += 1; } } } } }
        if src.is_none() && f.total_density() < 0.3 { self.smoke = None; }
    }
    /// Skeleton hooks: the head tracks the nearest coin and the right hand reaches for it when close (the rig's pole-target two-bone IK).
    fn drive_rig(&mut self, sim: &mut Sim) {
        let Some(pl) = sim.player else { return }; let Some(t) = sim.ecs.transforms.get(pl).copied() else { return };
        let origin = t.position - Vec3::Y * 0.9; let inv = t.rotation.inverse();
        let near = sim.ecs.entities().filter(|&e| sim.pickups.get(e).is_some()).filter_map(|e| sim.ecs.transforms.get(e).map(|c| c.position)).filter(|p| p.distance(t.position) < 7.0).min_by(|a, b| a.distance(t.position).total_cmp(&b.distance(t.position)));
        if let Some(rig) = sim.rigs.get_mut(pl) { match near { Some(p) => { let local = inv * (p - origin); rig.look_target = Some(local); rig.hand_target = if p.distance(t.position) < 2.2 { Some(local) } else { None }; } None => { rig.look_target = None; rig.hand_target = None; } } }
    }
    fn smash_nearest(&mut self, sim: &mut Sim, vfx: &mut ParticleSystem) {
        let pp = sim.player_pos(); let fwd = sim.player_forward();
        let pick = sim.ecs.entities().filter_map(|e| { let t = sim.ecs.transforms.get(e)?; if !matches!(sim.ecs.bodies.get(e), Some(BodyType::Static)) || sim.ecs.renderables.get(e)?.mesh_id != 0 { return None; }
            let Some(Collider::Aabb { half_extents: h }) = sim.ecs.colliders.get(e) else { return None }; if h.x > 8.0 || h.z > 8.0 || h.y > 4.0 { return None; } // not the floor or walls
            let d = t.position - pp; let dist = d.length(); if dist > 9.0 || d.normalize_or_zero().dot(fwd) < 0.3 { return None; } Some((e, dist, t.position, *h)) }).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((e, _, pos, half)) = pick else { return };
        let chunks = fracture::fracture_box(half, 22, (pp - pos).clamp(-half, half), 0.6, self.tick); sim.despawn(e);
        self.rubble = Some((fracture::Rubble::burst(chunks, pos, pp, 5.5, 900.0, 0.0), 0.0)); vfx.dust_puff(pos, 2.0); vfx.explosion(pos, 0.4);
    }
    /// Extra things to draw this frame (ragdoll limbs, rubble, the car).
    pub fn items(&self, sim: &Sim) -> Vec<DrawItem> {
        let _ = sim; let mut out = vec![]; let it = |mesh: u32, mat: u32, m: Mat4, c: [f32; 4]| DrawItem { mesh_id: mesh, material_id: mat, model: m, color: c, skin: vec![] };
        if let (Some((r, _)), Some(rig)) = (&self.ragdoll, sim.player.and_then(|p| sim.rigs.get(p))) {
            out.push(DrawItem { mesh_id: 3, material_id: 3, model: Mat4::IDENTITY, color: [0.23, 0.55, 0.96, 1.0], skin: ragdoll_skin(rig, r, self.spawn_pelvis) });
        } else if let Some((r, _)) = &self.ragdoll { for p in PARTS { let (hh, rad) = PhysRagdoll::dims(p); let q = r.rotation(p); let c = r.position(p);
            out.push(it(2, 2, Mat4::from_scale_rotation_translation(Vec3::new(rad * 2.0, (hh + rad) * 2.0, rad * 2.0), q, Vec3::from(c)), [0.23, 0.55, 0.96, 1.0])); } }
        if let Some((rb, _)) = &self.rubble { for (i, c) in rb.chunks.iter().enumerate() { let b = rb.world.bodies.get(rb.bodies[i]).unwrap(); let (t, r) = (b.translation(), *b.rotation());
            let ext = c.verts.iter().fold(Vec3::ZERO, |m, v| m.max(v.abs())) * 2.0 * 0.9;
            out.push(it(0, 1, Mat4::from_scale_rotation_translation(ext, Quat::from_xyzw(r.x, r.y, r.z, r.w), Vec3::new(t.x, t.y, t.z)), [0.78, 0.42, 0.28, 1.0])); } }
        if let Some(car) = &self.car { let (q, p) = (car.rotation(), car.position()); let flip = Quat::from_rotation_y(std::f32::consts::PI);
            out.push(it(11, 4, Mat4::from_rotation_translation(q * flip, p - q * Vec3::Y * 0.5), [0.85, 0.12, 0.1, 1.0]));
            for (i, w) in car.spec.wheels.iter().enumerate() { let drop = car.spec.rest_compression; let mount = p + q * (*w - Vec3::Y * (0.1 + drop * 0.0));
                let steer = if i < 2 { Quat::from_rotation_y(0.0) } else { Quat::IDENTITY }; let spin = Quat::from_rotation_x(self.wheel_roll);
                out.push(it(12, 4, Mat4::from_rotation_translation(q * steer * spin, mount - q * Vec3::Y * 0.1), [0.08, 0.08, 0.09, 1.0])); } }
        out
    }
}

#[cfg(test)] mod tests {
    use super::*;
    fn world() -> (Sim, ParticleSystem, GameFx) { let mut s = Sim::demo(); for _ in 0..60 { s.step(); } (s, ParticleSystem::new(1), GameFx::new()) }
    #[test] fn a_footstep_makes_dust_once_not_forever() {
        let (mut s, mut v, mut fx) = world(); let falling: Vec<_> = s.ecs.entities().filter(|&e| s.player != Some(e) && s.ecs.bodies.get(e).is_some_and(|b| matches!(b, BodyType::Dynamic { .. }))).collect(); for e in falling { s.despawn(e); } // the demo's crates land and make dust of their own
        s.step(); s.events.push(GameEvent::Footstep); fx.step(&mut s, &mut v, FxInput::default()); let n = v.spawned; assert!(n > 0);
        for _ in 0..200 { s.step(); fx.step(&mut s, &mut v, FxInput::default()); } assert_eq!(v.spawned, n, "standing still must not keep making dust");
        for _ in 0..2000 { s.events.push(GameEvent::Footstep); s.step(); } assert!(s.events.len() <= 520, "history is bounded: {}", s.events.len());
    }
    #[test] fn a_catch_ragdolls_the_player_and_it_settles_then_gives_control_back() {
        let (mut s, mut v, mut fx) = world(); s.tick_from = s.events.len(); s.events.push(GameEvent::Caught); fx.step(&mut s, &mut v, FxInput::default()); assert!(fx.ragdolled());
        let it = fx.items(&s); assert!(it.len() == 1 || it.len() == 11, "skeleton (1) or limb fallback (11): {}", it.len()); if it.len() == 1 { assert!(it[0].mesh_id == 3 && !it[0].skin.is_empty() && it[0].skin.iter().all(|m| m.to_cols_array().iter().all(|x| x.is_finite())), "finite skeleton skin"); } s.events.clear(); s.tick_from = 0;
        for _ in 0..(60 * 3) { fx.step(&mut s, &mut v, FxInput::default()); } assert!(!fx.ragdolled(), "ragdoll hands the player back after it settles");
    }
    #[test] fn events_emit_dust_and_sparks() {
        let (mut s, mut v, mut fx) = world(); let n0 = v.spawned; s.tick_from = s.events.len(); s.events.push(GameEvent::Footstep); s.events.push(GameEvent::Jumped); s.events.push(GameEvent::PickedUp { value: 10 });
        fx.step(&mut s, &mut v, FxInput::default()); assert!(v.spawned > n0 + 20, "dust and sparks spawned: {}", v.spawned - n0);
    }
    #[test] fn smash_turns_the_nearest_block_ahead_into_rubble() {
        let (mut s, mut v, mut fx) = world(); let pp = s.player_pos(); let f = s.player_forward();
        let b = s.spawn_box(pp + f * 3.0 + Vec3::Y * 0.2, Vec3::splat(0.8), BodyType::Static, [0.8, 0.4, 0.3, 1.0]); s.events.clear(); s.tick_from = 0;
        fx.step(&mut s, &mut v, FxInput { smash: true, ..Default::default() }); assert!(s.ecs.transforms.get(b).is_none(), "block removed");
        let n = fx.items(&s).len(); assert!(n >= 8, "rubble chunks drawn: {n}");
        for _ in 0..(60 * 7) { fx.step(&mut s, &mut v, FxInput::default()); } assert!(fx.items(&s).is_empty(), "rubble cleaned up");
    }
    #[test] fn the_car_spawns_drives_forward_and_comes_back_into_the_arena() {
        let (mut s, mut v, mut fx) = world(); s.events.clear(); s.tick_from = 0; fx.step(&mut s, &mut v, FxInput { toggle_car: true, ..Default::default() }); assert!(fx.driving && fx.car_pos().is_some());
        for _ in 0..120 { fx.step(&mut s, &mut v, FxInput::default()); } let p0 = fx.car_pos().unwrap();
        for _ in 0..(60 * 4) { fx.step(&mut s, &mut v, FxInput { throttle: 1.0, ..Default::default() }); } let p1 = fx.car_pos().unwrap();
        assert!(p0.distance(p1) > 8.0, "car moved {}", p0.distance(p1)); assert_eq!(fx.items(&s).len(), 5, "body plus four wheels");
        fx.step(&mut s, &mut v, FxInput { toggle_car: true, ..Default::default() }); assert!(!fx.driving);
    }
}

/// Skeleton pose from the physical ragdoll: every body drives its joint rigidly; unmapped joints (hands, feet, face, hair, strap) follow their parents.
pub fn ragdoll_skin(rig: &Rig, r: &PhysRagdoll, spawn_pelvis: Vec3) -> Vec<Mat4> {
    // joint -> (ragdoll part, that body's rest offset from the pelvis)
    let map = |j: usize| -> Option<(Part, Vec3)> { Some(match j { 0 => (Part::Pelvis, Vec3::ZERO), 1 => (Part::Torso, Vec3::new(0.0, 0.30, 0.0)), 2 => (Part::Head, Vec3::new(0.0, 0.68, 0.0)),
        3 => (Part::UpperArmL, Vec3::new(-0.26, 0.42, 0.0)), 4 => (Part::ForearmL, Vec3::new(-0.26, 0.10, 0.0)), 6 => (Part::UpperArmR, Vec3::new(0.26, 0.42, 0.0)), 7 => (Part::ForearmR, Vec3::new(0.26, 0.10, 0.0)),
        9 => (Part::ThighL, Vec3::new(-0.10, -0.33, 0.0)), 10 => (Part::ShinL, Vec3::new(-0.10, -0.75, 0.0)), 12 => (Part::ThighR, Vec3::new(0.10, -0.33, 0.0)), 13 => (Part::ShinR, Vec3::new(0.10, -0.75, 0.0)), _ => return None }) };
    let bind = |j: usize| rig.bind_world[j].w_axis.truncate(); let hips = bind(0); let mut world: Vec<Mat4> = Vec::with_capacity(rig.joints.len());
    for j in 0..rig.joints.len() {
        let w = match map(j) {
            Some((part, off)) => { let (q, p) = (r.rotation(part), Vec3::from(r.position(part))); let rest_in_rig = hips + off; let pos = p + q * (bind(j) - rest_in_rig); Mat4::from_rotation_translation(q, pos) }
            None => match rig.joints[j].parent { Some(pa) => world[pa] * rig.joints[j].local_bind.to_scale_rotation_translation().1.pipe_mat(rig.joints[j].local_bind), None => Mat4::IDENTITY },
        };
        world.push(w);
    }
    let _ = spawn_pelvis; world.iter().zip(&rig.joints).map(|(w, j)| *w * j.inverse_bind).collect()
}
trait PipeMat { fn pipe_mat(self, m: Mat4) -> Mat4; }
impl PipeMat for Quat { fn pipe_mat(self, m: Mat4) -> Mat4 { m } }
