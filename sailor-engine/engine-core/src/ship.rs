//! Ships and everything else that floats: they ride the very same waves the water is drawn with, lean into turns, lose speed in the shallows and leave a wake.
use crate::{ecs::EntityId, sim::{Sim, STEP}, terrain::{self, WATER_LEVEL}, water::WaterDesc};
use glam::{Quat, Vec2, Vec3};

/// A floating body: how big, how deep it sits, how it is moving.
#[derive(Clone, Debug)]
pub struct Afloat { /// Half length and half beam at the waterline, and how far its lowest point is under water when at rest.
    pub half: Vec2, pub draft: f32, pub yaw: f32, pub turn: f32, lift: f32, lift_v: f32, lean: Vec2, lean_v: Vec2, last: Vec3, pub speed: f32, pub fixed: bool, trail: f32, /// Seconds since it started to go down; None while it floats.
    pub sinking: Option<f32> }
impl Afloat {
    pub fn new(half: Vec2, draft: f32, yaw: f32) -> Self { Self { half, draft, yaw, turn: 0.0, lift: f32::NAN, lift_v: 0.0, lean: Vec2::ZERO, lean_v: Vec2::ZERO, last: Vec3::NAN, speed: 0.0, fixed: false, trail: 0.0, sinking: None } }
    /// One tick on the water at `p` (x, z count). Returns the height of the waterline and the attitude.
    pub fn ride(&mut self, w: &WaterDesc, p: Vec3, t: f32, dt: f32) -> (f32, Quat) {
        let (f, r) = (Vec2::new(-self.yaw.sin(), -self.yaw.cos()), Vec2::new(self.yaw.cos(), -self.yaw.sin())); let at = |a: f32, b: f32| { let q = f * (self.half.x * a) + r * (self.half.y * b); w.gameplay_height(p.x + q.x, p.z + q.y, t) };
        let (bow, mid, stern, port, star) = (at(0.8, 0.0), at(0.0, 0.0), at(-0.8, 0.0), at(0.0, -0.9), at(0.0, 0.9)); let want = (bow + mid + stern + port + star) / 5.0;
        if !self.lift.is_finite() { self.lift = want; }
        // Big hulls answer slowly, corks at once: a damped spring whose rhythm comes from the length.
        let k = (5.5 / self.half.x.max(0.3).sqrt()).clamp(1.1, 7.0); let spring = |x: f32, v: &mut f32, to: f32, k: f32| { *v += ((to - x) * k * k - *v * 1.3 * k) * dt; x + *v * dt };
        self.lift = spring(self.lift, &mut self.lift_v, want, k);
        let pitch = ((bow - stern) / (1.6 * self.half.x)).atan(); let roll = ((star - port) / (1.8 * self.half.y)).atan() * 0.55 - (self.turn * self.speed * 0.045).clamp(-0.22, 0.22);
        self.lean.x = spring(self.lean.x, &mut self.lean_v.x, pitch, k); self.lean.y = spring(self.lean.y, &mut self.lean_v.y, roll, k);
        let (down, nose) = self.sinking.as_mut().map_or((0.0, 0.0), |s| { *s += dt; ((*s * 0.18).powi(2) * self.half.x * 0.16, (*s * 0.07).min(0.55)) });
        (self.lift - down, Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-nose) * Quat::from_rotation_z(nose * 0.5) * Quat::from_rotation_x(self.lean.x) * Quat::from_rotation_z(self.lean.y))
    }
}
/// A patch of foam left on the water: x, z, radius, strength, drift x, drift z.
pub type Foam = [f32; 6]; // ... and how it drifts (x, z)
fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }

impl Sim {
    /// Draws `e` as this prop with its waterline at the entity's position.
    pub fn float_on(&mut self, e: EntityId, prop: &str, k: f32, draft: f32) { if let Ok(p) = crate::prop::load(prop) { let mid = (p.lo + p.hi) * 0.5; self.offsets.insert(e, (prop.to_string(), Vec3::new(-mid.x * k, -draft - p.lo.y * k, -mid.z * k))); } }
    /// Floating things don't all start facing north.
    pub fn rng_yaw(&self, e: EntityId) -> f32 { (e.index as f32 * 2.399).rem_euclid(std::f32::consts::TAU) }
    /// Turns the player into a ship's helm: `prop` is the hull you see.
    pub fn make_ship(&mut self, spec: &crate::game::VehicleSpec) {
        let Some(pl) = self.player else { return }; let Some(name) = spec.prop.clone() else { return };
        let prop = match crate::prop::load(&name) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return; } }; let size = prop.size();
        self.rigs.remove(pl); self.ecs.colliders.remove(pl); self.hide_base(pl); self.ecs.bodies.insert(pl, crate::ecs::BodyType::Kinematic);
        let at = self.player_pos(); let hull = self.spawn_box(at, Vec3::splat(0.5), crate::ecs::BodyType::Kinematic, [1.0; 4]); self.ecs.colliders.remove(hull);
        if let Some(t) = self.ecs.transforms.get_mut(hull) { t.scale = Vec3::ONE; }
        let draft = spec.draft.unwrap_or(size.y * 0.09); self.float_on(hull, &name, 1.0, draft);
        let mut a = Afloat::new(Vec2::new(size.z * 0.4, size.x * 0.25), draft, 0.0); a.fixed = true; self.afloat.insert(hull, a); self.helm = Some(hull);
        self.car = Some(crate::sim::Car { heading: 0.0, speed: 0.0, slip: 0.0, max_speed: spec.max_speed, accel: spec.accel, turn: spec.turn, grip: spec.grip, radius: size.z * 0.35 });
    }
    /// Rudder and sails. A ship gathers way slowly, needs way to steer, and stops in the shallows.
    pub(crate) fn sail(&mut self, dt: f32) {
        let (Some(mut c), Some(hull), Some(pl)) = (self.car, self.helm, self.player) else { return }; let inp = self.input;
        let want = if inp.move_input.y >= 0.0 { inp.move_input.y } else { inp.move_input.y * 0.2 } * c.max_speed * if inp.sprint { 1.35 } else { 1.0 }; let rate = c.accel * if want.abs() < c.speed.abs() { 0.55 } else { 1.0 };
        c.speed += (want - c.speed).clamp(-rate * dt, rate * dt); let way = (c.speed.abs() / (c.max_speed * 0.45)).min(1.0);
        let Some(a) = self.afloat.get_mut(hull) else { return }; let rudder = -inp.move_input.x.clamp(-1.0, 1.0) * c.turn * (0.18 + 0.82 * way); a.turn += (rudder - a.turn) * (1.0 - (-1.3 * dt).exp()); c.heading = wrap(c.heading + a.turn * dt); a.yaw = c.heading; a.speed = c.speed;
        let (half, draft) = (a.half, a.draft); let Some(t) = self.ecs.transforms.get_mut(hull) else { return }; let fwd = Vec3::new(-c.heading.sin(), 0.0, -c.heading.cos()); let mut p = t.position; let next = p + fwd * c.speed * dt;
        // Aground: the seabed under bow, middle or stern is higher than the keel.
        let bed = |q: Vec3| [1.0f32, 0.5, 0.0, -0.8].iter().map(|k| { let s = q + fwd * half.x * *k; terrain::height(s.x, s.z) }).fold(f32::MIN, f32::max); let keel = WATER_LEVEL - draft * 0.9; let (now, then) = (bed(p), bed(next));
        if then > keel && then >= now { if c.speed.abs() > 2.0 { self.trauma.add(0.5, &self.tuning); self.events.push(crate::ai::GameEvent::Blast { at: [next.x + fwd.x * half.x, WATER_LEVEL, next.z + fwd.z * half.x], radius: 2.5, fire: false }); } c.speed *= -0.15; } else { p = next; }
        if let Some([hx, hz]) = self.open { p.x = p.x.clamp(-hx, hx); p.z = p.z.clamp(-hz, hz); }
        t.position.x = p.x; t.position.z = p.z; if let Some(v) = self.ecs.velocities.get_mut(pl) { v.linear = fwd * c.speed; } self.car = Some(c);
    }
    /// Shot at: smoke and flame at a gun's mouth; a column of water where a ball falls.
    pub fn puff(&mut self, at: Vec3, dir: Vec3, size: f32) { self.events.push(crate::ai::GameEvent::Shot { at: at.into(), dir: dir.normalize_or(Vec3::Y).into(), size }); }
    pub fn splash(&mut self, at: Vec3, size: f32) { self.events.push(crate::ai::GameEvent::Splash { at: at.into(), size }); self.foam.push([at.x, at.z, size * 1.3, 0.9, 0.0, 0.0]); }
    /// Puts everything afloat on the waves of this tick, and lays foam behind whatever is under way.
    pub(crate) fn step_afloat(&mut self, dt: f32) {
        let ids: Vec<EntityId> = self.ecs.entities().filter(|e| self.afloat.get(*e).is_some()).collect(); if ids.is_empty() { return; } let w = crate::water::lake_desc(); let time = self.tick as f32 * STEP as f32; let mut foam = vec![];
        for e in ids { let (Some(t), Some(a)) = (self.ecs.transforms.get_mut(e), self.afloat.get_mut(e)) else { continue }; let mut p = t.position;
            if !a.fixed && a.half.x > 3.0 && a.last.is_finite() && terrain::height(p.x, p.z) > WATER_LEVEL - a.draft - 1.5 { // ships keep off the land: pushed back toward deep water
                let g = terrain::normal(p.x, p.z); let out = Vec3::new(g.x, 0.0, g.z).normalize_or_zero(); let q = a.last + out * 7.0 * dt; p.x = q.x; p.z = q.z; t.position = p; }
            if !a.fixed { let d = if a.last.is_finite() { p - a.last } else { Vec3::ZERO }; let v = Vec2::new(d.x, d.z).length() / dt.max(1e-4); a.speed += (v.min(30.0) - a.speed) * (1.0 - (-3.0 * dt).exp());
                if v > 0.4 && v < 60.0 { let to = wrap((-d.x).atan2(-d.z) - a.yaw); let most = (6.0f32 / a.half.x.max(1.0)).clamp(0.25, 3.0); let turn = (to * 1.2).clamp(-most, most); a.turn += (turn - a.turn) * (1.0 - (-2.0 * dt).exp()); a.yaw = wrap(a.yaw + a.turn * dt); } else { a.turn *= 1.0 - (2.0 * dt).min(1.0); } }
            // A hull goes where its nose points: whoever steers it only says which way and how fast.
            if !a.fixed && a.half.x > 3.0 && a.last.is_finite() && a.sinking.is_none() { let ask = Vec2::new(p.x - a.last.x, p.z - a.last.z).length() / dt.max(1e-4); if ask < 60.0 { let f = Vec3::new(-a.yaw.sin(), 0.0, -a.yaw.cos()); p = a.last + f * a.speed * dt; t.position.x = p.x; t.position.z = p.z; } }
            let (y, q) = a.ride(&w, p, time, dt); t.rotation = q; t.position.y = y; a.last = t.position;
            if a.speed.abs() > 0.8 { a.trail += a.speed.abs() * dt; if a.trail > a.half.y * 0.9 { a.trail = 0.0; let f = Vec3::new(-a.yaw.sin(), 0.0, -a.yaw.cos()); let s = (a.speed.abs() / 9.0).min(1.0); foam.push([p.x - f.x * a.half.x * 0.9, p.z - f.z * a.half.x * 0.9, a.half.y * 0.8, s, 0.0, 0.0]);
                for k in [-1.0f32, 1.0] { let r = Vec3::new(a.yaw.cos(), 0.0, -a.yaw.sin()) * k; foam.push([p.x + f.x * a.half.x * 0.72 + r.x * a.half.y * 0.45, p.z + f.z * a.half.x * 0.72 + r.z * a.half.y * 0.45, a.half.y * 0.38, s * 0.85, r.x * a.speed * 0.28, r.z * a.speed * 0.28]); } } } }
        for f in &mut self.foam { f[0] += f[4] * dt; f[1] += f[5] * dt; f[2] += dt * 0.35; f[3] -= dt * if f[4] == 0.0 { 0.085 } else { 0.16 }; } self.foam.retain(|f| f[3] > 0.02); self.foam.extend(foam); if self.foam.len() > 160 { let n = self.foam.len() - 160; self.foam.drain(..n); } crate::renderer::set_foam(self.foam.iter().map(|f| [f[0], f[1], f[2], f[3]]).collect());
        if let (Some(h), Some(pl)) = (self.helm, self.player) { if let Some(t) = self.ecs.transforms.get(h).copied() { if let Some(x) = self.ecs.transforms.get_mut(pl) { x.position = Vec3::new(t.position.x, WATER_LEVEL + 1.0, t.position.z); } } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sea() -> WaterDesc { let mut d = WaterDesc::sea(0.6); d.storm = 0.35; d }
    #[test] fn a_hull_stays_on_the_waves_and_keeps_calm() {
        let w = sea(); for (half, name) in [(Vec2::new(15.0, 4.0), "ship"), (Vec2::new(0.4, 0.4), "barrel")] { let mut a = Afloat::new(half, 1.0, 0.7); let (mut off, mut tip, mut last) = (0.0f32, 0.0f32, None::<f32>); let mut jump = 0.0f32;
            for i in 0..3600 { let t = i as f32 / 60.0; let (y, q) = a.ride(&w, Vec3::new(3.0, 0.0, -t * 5.0), t, 1.0 / 60.0); let s = w.gameplay_height(3.0, -t * 5.0, t); off = off.max((y - s).abs()); tip = tip.max((q * Vec3::Y).angle_between(Vec3::Y)); if let Some(l) = last { jump = jump.max((y - l).abs()); } last = Some(y); }
            println!("{name}: {off:.2} m off the surface, tips {:.0} degrees", tip.to_degrees()); assert!(off < 2.2, "{name} strays {off} m from the water"); assert!(tip < 0.9, "{name} tips {tip}"); assert!(jump < 0.15, "{name} jerks {jump}"); }
    }
    #[test] fn the_sea_is_level_water_on_average() { let w = sea(); let (mut s, mut hi, mut lo) = (0.0, -9.0f32, 9.0f32); for i in 0..4000 { let h = w.gameplay_height(i as f32 * 1.7, i as f32 * 0.9, i as f32 * 0.31) - w.level; s += h; hi = hi.max(h); lo = lo.min(h); } println!("waves {lo:.2}..{hi:.2}"); assert!((s / 4000.0f32).abs() < 0.35); assert!(hi > 0.7 && hi < 5.0 && lo < -0.5 && lo > -4.0); }
}
