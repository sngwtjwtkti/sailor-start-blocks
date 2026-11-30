//! Vehicle physics: raycast suspension against a terrain height function, friction-circle tyres (drive, brake, cornering),
//! a gearbox with torque curve and automatic shifting, and aero drag, all acting on a Rapier chassis body.
//! Limitation: tyres have no longitudinal wheel-spin state (traction is capped by the friction circle but wheels cannot spin up or lock separately).
use glam::{Quat, Vec3};
use rapier3d::math::Vector;
use rapier3d::prelude::{ColliderBuilder, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle};

#[derive(Clone, Debug)]
pub struct VehicleSpec {
    pub mass: f32, pub half: Vec3, pub wheel_radius: f32, pub susp_travel: f32, pub rest_compression: f32, pub damping_ratio: f32,
    pub wheels: [Vec3; 4], // local mount points: FL, FR, RL, RR (z forward)
    pub drive: [bool; 4], pub max_steer: f32, pub mu: f32, pub lat_stiff: f32, pub brake_force: f32, pub drag: f32, pub rolling: f32,
    pub gears: Vec<f32>, pub final_drive: f32, pub idle_rpm: f32, pub redline: f32, pub peak_torque: f32, pub peak_rpm: f32, pub drivetrain_eff: f32,
}
impl Default for VehicleSpec {
    fn default() -> Self {
        Self { mass: 1300.0, half: Vec3::new(0.9, 0.35, 2.1), wheel_radius: 0.34, susp_travel: 0.3, rest_compression: 0.1, damping_ratio: 0.45,
            wheels: [Vec3::new(-0.8, -0.1, 1.35), Vec3::new(0.8, -0.1, 1.35), Vec3::new(-0.8, -0.1, -1.35), Vec3::new(0.8, -0.1, -1.35)],
            drive: [false, false, true, true], max_steer: 0.5, mu: 1.1, lat_stiff: 9000.0, brake_force: 14000.0, drag: 0.4, rolling: 0.015,
            gears: vec![3.6, 2.2, 1.5, 1.1, 0.85], final_drive: 3.7, idle_rpm: 900.0, redline: 7000.0, peak_torque: 320.0, peak_rpm: 4500.0, drivetrain_eff: 0.9 }
    }
}
#[derive(Clone, Copy, Default, Debug)] pub struct Input { pub throttle: f32, pub brake: f32, pub steer: f32 }
pub struct Vehicle { pub spec: VehicleSpec, pub world: PhysicsWorld, pub body: RigidBodyHandle, pub gear: usize, pub rpm: f32, pub grounded: [bool; 4], pub compression: [f32; 4] }
fn rv(v: Vec3) -> Vector { Vector::new(v.x, v.y, v.z) }
fn gv(v: Vector) -> Vec3 { Vec3::new(v.x, v.y, v.z) }

impl Vehicle {
    pub fn new(spec: VehicleSpec, pos: Vec3) -> Self {
        let mut world = PhysicsWorld::new(); world.gravity = Vector::new(0.0, -9.81, 0.0); world.integration_parameters.dt = 1.0 / 120.0;
        let h = world.insert_body(RigidBodyBuilder::dynamic().translation(rv(pos)).angular_damping(0.2).can_sleep(false));
        world.insert_collider(ColliderBuilder::cuboid(spec.half.x, spec.half.y, spec.half.z).mass(spec.mass), Some(h));
        Self { spec, world, body: h, gear: 0, rpm: 900.0, grounded: [false; 4], compression: [0.0; 4] }
    }
    pub fn position(&self) -> Vec3 { gv(self.world.bodies.get(self.body).unwrap().translation()) }
    pub fn rotation(&self) -> Quat { let r = *self.world.bodies.get(self.body).unwrap().rotation(); Quat::from_xyzw(r.x, r.y, r.z, r.w) }
    pub fn velocity(&self) -> Vec3 { gv(self.world.bodies.get(self.body).unwrap().linvel()) }
    pub fn forward_speed(&self) -> f32 { self.velocity().dot(self.rotation() * Vec3::Z) }
    pub fn yaw_rate(&self) -> f32 { let w = self.world.bodies.get(self.body).unwrap().angvel(); gv(w).dot(self.rotation() * Vec3::Y) }
    fn torque(&self, rpm: f32) -> f32 { let x = (rpm - self.spec.peak_rpm) / self.spec.peak_rpm; (self.spec.peak_torque * (1.0 - 0.6 * x * x)).max(self.spec.peak_torque * 0.25) }
    /// Ground intersection along the suspension axis by bisection; returns (distance, normal).
    fn cast(origin: Vec3, dir: Vec3, max_len: f32, h: &dyn Fn(f32, f32) -> f32) -> Option<(f32, Vec3)> {
        let f = |t: f32| { let p = origin + dir * t; p.y - h(p.x, p.z) };
        if f(0.0) < 0.0 { return Some((0.0, Self::normal(origin, h))); } if f(max_len) > 0.0 { return None; }
        let (mut lo, mut hi) = (0.0f32, max_len); for _ in 0..14 { let m = 0.5 * (lo + hi); if f(m) > 0.0 { lo = m; } else { hi = m; } }
        let t = 0.5 * (lo + hi); let p = origin + dir * t; Some((t, Self::normal(p, h)))
    }
    fn normal(p: Vec3, h: &dyn Fn(f32, f32) -> f32) -> Vec3 { let e = 0.1; Vec3::new(h(p.x - e, p.z) - h(p.x + e, p.z), 2.0 * e, h(p.x, p.z - e) - h(p.x, p.z + e)).normalize() }
    pub fn step(&mut self, inp: Input, height: &dyn Fn(f32, f32) -> f32) {
        let dt = self.world.integration_parameters.dt; let s = self.spec.clone(); let (q, pos) = (self.rotation(), self.position());
        let (up, fwd0) = (q * Vec3::Y, q * Vec3::Z); let g = 9.81; let k = s.mass * g / 4.0 / s.rest_compression; let c = 2.0 * s.damping_ratio * (k * s.mass / 4.0).sqrt();
        let speed = self.velocity(); let vlong = speed.dot(fwd0);
        // gearbox: pick gear from rpm with hysteresis
        let wheel_w = vlong.abs() / s.wheel_radius; let ratio = |gear: usize| s.gears[gear] * s.final_drive;
        self.rpm = (wheel_w * ratio(self.gear) * 60.0 / std::f32::consts::TAU).max(s.idle_rpm);
        if self.rpm > s.redline * 0.88 && self.gear + 1 < s.gears.len() { self.gear += 1; } else if self.rpm < 2600.0 && self.gear > 0 { self.gear -= 1; }
        self.rpm = (wheel_w * ratio(self.gear) * 60.0 / std::f32::consts::TAU).max(s.idle_rpm);
        let cut = if self.rpm > s.redline { 0.0 } else { 1.0 }; let drive_wheels = s.drive.iter().filter(|d| **d).count().max(1) as f32;
        let engine_force = inp.throttle.clamp(0.0, 1.0) * self.torque(self.rpm) * ratio(self.gear) * s.drivetrain_eff / s.wheel_radius * cut;
        { let b = self.world.bodies.get_mut(self.body).unwrap(); b.reset_forces(true); b.reset_torques(true);
          b.add_force(rv(-speed * speed.length() * s.drag), false); } // aero drag at the centre of mass
        for i in 0..4 {
            let mount = pos + q * s.wheels[i]; let max_len = s.susp_travel + s.wheel_radius;
            let Some((t, n)) = Self::cast(mount, -up, max_len, height) else { self.grounded[i] = false; self.compression[i] = 0.0; continue };
            self.grounded[i] = true; let x = max_len - t; self.compression[i] = x; let contact = mount - up * t;
            let b = self.world.bodies.get(self.body).unwrap(); let v = gv(b.velocity_at_point(rv(contact)));
            let spring = (k * x - c * v.dot(up)).max(0.0); let load = spring.max(0.0) * up.dot(n).max(0.1);
            let steer = if i < 2 { inp.steer.clamp(-1.0, 1.0) * s.max_steer } else { 0.0 };
            let f_raw = q * (Quat::from_rotation_y(steer) * Vec3::Z); let f = (f_raw - n * f_raw.dot(n)).normalize(); let side = f.cross(n).normalize();
            let (vl, vs) = (v.dot(f), v.dot(side)); let limit = s.mu * load;
            let mut fx = if s.drive[i] { engine_force / drive_wheels } else { 0.0 };
            let brake = inp.brake.clamp(0.0, 1.0) * s.brake_force / 4.0; fx -= (vl / 0.5).clamp(-1.0, 1.0) * (brake + s.rolling * load);
            let mut fy = -(vs * s.lat_stiff).clamp(-limit, limit);
            let mag = (fx * fx + fy * fy).sqrt(); if mag > limit && mag > 0.0 { fx *= limit / mag; fy *= limit / mag; }
            let force = up * spring + f * fx + side * fy;
            self.world.bodies.get_mut(self.body).unwrap().add_force_at_point(rv(force), rv(contact), true);
        }
        self.world.step();
    }
}

#[cfg(test)] mod tests {
    use super::*;
    fn flat(_: f32, _: f32) -> f32 { 0.0 }
    fn settled(h: &dyn Fn(f32, f32) -> f32) -> Vehicle { let mut v = Vehicle::new(VehicleSpec::default(), Vec3::new(0.0, 0.8, 0.0)); for _ in 0..360 { v.step(Input::default(), h); } v }
    #[test] fn suspension_settles_at_designed_ride_height_and_stays_put() {
        let v = settled(&flat); assert!(v.grounded.iter().all(|g| *g));
        for c in v.compression { assert!((c - 0.1).abs() < 0.03, "compression {c}"); }
        assert!(v.velocity().length() < 0.05 && (v.rotation() * Vec3::Y).y > 0.999);
    }
    #[test] fn accelerates_shifts_up_and_hits_a_stable_top_speed() {
        let mut v = settled(&flat); let mut gears_seen = std::collections::BTreeSet::new();
        for _ in 0..(120 * 40) { v.step(Input { throttle: 1.0, ..Default::default() }, &flat); gears_seen.insert(v.gear); assert!(v.position().is_finite()); }
        let top = v.forward_speed(); assert!(top > 35.0 && top < 90.0, "top speed {top}"); assert!(gears_seen.len() >= 4, "gears used {gears_seen:?}");
        for _ in 0..240 { v.step(Input { throttle: 1.0, ..Default::default() }, &flat); } assert!((v.forward_speed() - top).abs() < 3.0, "speed stable at the limit");
    }
    #[test] fn zero_to_100kmh_time_is_car_like() {
        let mut v = settled(&flat); let mut t = 0.0; while v.forward_speed() < 27.8 && t < 20.0 { v.step(Input { throttle: 1.0, ..Default::default() }, &flat); t += 1.0 / 120.0; }
        assert!(t > 3.5 && t < 11.0, "0-100 km/h in {t}s");
    }
    #[test] fn brakes_to_a_stop_in_a_sane_distance() {
        let mut v = settled(&flat); for _ in 0..(120 * 8) { v.step(Input { throttle: 1.0, ..Default::default() }, &flat); }
        let (s0, p0) = (v.forward_speed(), v.position()); assert!(s0 > 20.0);
        let mut n = 0; while v.forward_speed() > 0.5 && n < 120 * 15 { v.step(Input { brake: 1.0, ..Default::default() }, &flat); n += 1; }
        let d = (v.position() - p0).length(); assert!(v.forward_speed() < 0.6, "stopped"); assert!(d < s0 * s0 / (2.0 * 4.0) + 5.0, "stopping distance {d} m from {s0} m/s");
    }
    #[test] fn steering_turns_with_grip_limited_lateral_acceleration() {
        let mut v = settled(&flat); for _ in 0..(120 * 6) { v.step(Input { throttle: 0.6, ..Default::default() }, &flat); }
        let sp = v.forward_speed(); let mut max_lat: f32 = 0.0; let mut turned = 0.0;
        for _ in 0..(120 * 3) { v.step(Input { throttle: 0.2, steer: 0.5, ..Default::default() }, &flat); max_lat = max_lat.max((v.yaw_rate() * v.forward_speed()).abs()); turned += v.yaw_rate() / 120.0; }
        assert!(turned.abs() > 0.4, "turned {turned} rad at {sp} m/s"); assert!(max_lat < 1.4 * 9.81, "lateral accel {max_lat} exceeds grip");
        assert!((v.rotation() * Vec3::Y).y > 0.9, "did not roll over");
    }
    #[test] fn follows_hills_and_bumps_without_flipping_or_tunnelling() {
        let hills = |x: f32, z: f32| 0.6 * (x * 0.08).sin() + 0.5 * (z * 0.05).sin() + 0.06 * (z * 1.7).sin();
        let mut v = Vehicle::new(VehicleSpec::default(), Vec3::new(0.0, hills(0.0, 0.0) + 0.8, 0.0)); for _ in 0..240 { v.step(Input::default(), &hills); }
        let mut min_clear = f32::MAX; for _ in 0..(120 * 20) { v.step(Input { throttle: 0.5, steer: 0.1 * ((v.position().z * 0.05).sin()), ..Default::default() }, &hills);
            let p = v.position(); min_clear = min_clear.min(p.y - hills(p.x, p.z)); assert!(p.is_finite()); }
        assert!(min_clear > 0.1, "chassis clearance {min_clear}"); assert!((v.rotation() * Vec3::Y).y > 0.7, "upright");
    }
}
