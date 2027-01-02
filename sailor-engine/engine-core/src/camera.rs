//! Perspective camera and a smoothed third-person follow rig.
use glam::{Mat4, Vec3};

/// `ortho_h` = visible height in metres for an orthographic lens (no foreshortening); None = perspective.
pub struct Camera { pub eye: Vec3, pub target: Vec3, pub up: Vec3, pub fov_y: f32, pub aspect: f32, pub z_near: f32, pub z_far: f32, pub ortho_h: Option<f32> }

impl Camera {
    pub fn new(aspect: f32) -> Self {
        Self { eye: Vec3::new(0.0, 1.5, 3.0), target: Vec3::ZERO, up: Vec3::Y, fov_y: 55f32.to_radians(), aspect, z_near: 0.1, z_far: 200.0, ortho_h: None }
    }
    pub fn view_proj(&self) -> Mat4 {
        let view = Mat4::look_at_rh(self.eye, self.target, self.up);
        match self.ortho_h {
            Some(h) => { let (hh, hw) = (h.max(1e-3) * 0.5, h.max(1e-3) * 0.5 * self.aspect.max(1e-4)); Mat4::orthographic_rh(-hw, hw, -hh, hh, self.z_near, self.z_far) * view }
            None => Mat4::perspective_rh(self.fov_y, self.aspect.max(1e-4), self.z_near, self.z_far) * view,
        }
    }
}

/// How far a fixed camera leans toward the player (0 = locked on the room centre, 1 = tracks the player).
pub const FIXED_PAN: f32 = 0.2;
/// How the camera frames the player. Fixed modes lock the yaw so controls stay world-aligned.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Mode { #[default] Follow, TopDown, Side, Isometric, FirstPerson, Fixed }
pub struct FollowCamera { pub yaw: f32, pub pitch: f32, pub distance: f32, pub focus: Vec3, lead: Vec3, kick: f32, raise: f32, glance: f32, clear: f32, /// Share of the wished distance that walls leave free.
    room: f32, /// Seconds the walker has been coming straight at the camera: a step back is a step back, a long run means turn round.
    facing: f32, close: Option<(f32, f32)>, hands: f32, /// Swing behind the walker by itself.
    pub assist: bool, pub mode: Mode,
    /// Lens and occlusion settings from the game's perspective (see perspective.rs).
    pub ortho: bool, pub fov: f32, pub fixed_eye: Option<Vec3>, pub pull_in: bool, pub fade: bool, pub obstacles: Vec<(Vec3, Vec3)> }
fn smoothstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
impl FollowCamera {
    pub fn new(focus: Vec3) -> Self { Self { yaw: 0.0, pitch: 0.42, distance: 9.0, focus, lead: Vec3::ZERO, kick: 0.0, raise: 0.0, glance: 0.0, clear: 1.0, room: 1.0, facing: 0.0, close: None, hands: 0.0, assist: false, mode: Mode::Follow,
        ortho: false, fov: 55f32.to_radians(), fixed_eye: None, pull_in: false, fade: false, obstacles: vec![] } }
    /// Switch mode; `distance` overrides the mode's default (metres).
    pub fn set_mode(&mut self, mode: Mode, distance: Option<f32>) {
        self.mode = mode;
        let (yaw, pitch, d) = match mode { Mode::Follow => (self.yaw, 0.42, 9.0), Mode::TopDown => (0.0, 1.3, 16.0), Mode::Side => (0.0, 0.12, 14.0), Mode::Isometric => (std::f32::consts::FRAC_PI_4, 0.61, 18.0), Mode::FirstPerson => (self.yaw, 0.0, 0.0), Mode::Fixed => (self.yaw, 0.6, 14.0) };
        self.yaw = yaw; self.pitch = pitch; self.distance = distance.unwrap_or(d);
    }
    /// Whether the player may turn the camera (Q/E).
    /// Swing the view behind a vehicle's heading (smoothly); used while driving.
    /// Follows whatever the player steers. At sea the camera sits low behind the stern, looks up at the sails, and swings out toward an enemy ship in range.
    pub fn drive(&mut self, s: &crate::sim::Sim, dt: f32) {
        // A duel: the camera drops behind the shoulder and swings until the opponent stands in the picture too.
        if let Some(f) = s.player.and_then(|p| s.fighter(p)) { if self.mode == Mode::Follow { let k = f.engaged; self.raise = -0.15 * k; if self.close.is_none() { self.close = Some((self.distance, self.pitch)); } let (d, p) = self.close.unwrap_or((6.0, 0.4)); self.distance = d + (d.min(3.9) - d) * k; self.pitch = p + (0.26 - p) * k;
            if let Some((_, at)) = s.rival() { let to = at - s.player_pos(); let want = (-to.x).atan2(-to.z); let wrap = |a: f32| (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI; let off = wrap(want - self.yaw); let side = if off < 0.0 { -1.0 } else { 1.0 }; let a = off.abs(); let close = 1.0 - ((to.length() - 2.5) / 4.0).clamp(0.0, 1.0); let (lo, hi) = (0.55 * close, 0.55 + 0.25 * close); let fix = if a > hi { side * (a - hi) } else if a < lo { side * (a - lo) } else { 0.0 }; self.yaw += fix * (1.0 - (-2.4 * dt).exp()); } else if k < 0.35 { self.trail(s.player_velocity(), dt); } } return; }
        if s.car.is_none() { self.trail(s.player_velocity(), dt); }
        let Some(c) = s.car else { return }; let Some(h) = s.helm else { return self.chase(c.heading, dt) }; let size = s.afloat.get(h).map_or(12.0, |a| a.half.x);
        self.raise = size * 0.42; self.pitch = 0.17; let me = s.player_pos(); let wrap = |a: f32| (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        let foe = s.ecs.entities().filter(|&e| e != h).filter_map(|e| { let a = s.afloat.get(e)?; if a.half.x < 7.0 || a.sinking.is_some_and(|t| t > 4.0) { return None; } Some(s.ecs.transforms.get(e)?.position - me) }).filter(|d| d.length() < 190.0).min_by(|a, b| a.length().total_cmp(&b.length()));
        let want = foe.map_or(0.0, |d| { let b = wrap((-d.x).atan2(-d.z) - c.heading); b.clamp(-2.0, 2.0) * 0.62 * ((200.0 - d.length()) / 60.0).clamp(0.0, 1.0) }); self.glance += (want - self.glance) * (1.0 - (-1.1 * dt).exp());
        self.chase(c.heading + self.glance, dt);
    }
    pub fn chase(&mut self, heading: f32, dt: f32) {
        let mut d = (heading - self.yaw) % std::f32::consts::TAU; if d > std::f32::consts::PI { d -= std::f32::consts::TAU; } if d < -std::f32::consts::PI { d += std::f32::consts::TAU; }
        self.yaw += d * (3.5 * dt).min(1.0);
    }
    /// The player looks around: radians right and down, from a mouse, a finger or a stick.
    pub fn look(&mut self, right: f32, down: f32) { if !self.turnable() || !(right.is_finite() && down.is_finite()) { return; } self.yaw -= right; self.pitch = (self.pitch + down).clamp(if self.mode == Mode::FirstPerson { -1.2 } else { 0.03 }, 1.2); self.hands = 2.5; }
    /// When nobody is steering it, the camera swings round behind whoever walks, unhurried and never while standing.
    pub fn trail(&mut self, velocity: Vec3, dt: f32) { self.hands = (self.hands - dt).max(0.0); let v = Vec3::new(velocity.x, 0.0, velocity.z); if !self.assist || self.mode != Mode::Follow || self.hands > 0.0 || v.length() < 0.8 { return; }
        let d = ((-v.x).atan2(-v.z) - self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI; let back = smoothstep(2.9, 2.3, d.abs()); self.facing = if back < 0.5 { self.facing + dt } else { 0.0 }; let back = back.max(0.12).max(smoothstep(0.7, 1.6, self.facing)); self.yaw += d.clamp(-1.3, 1.3) * back * (1.0 - (-1.5 * dt).exp()); }
    pub fn turnable(&self) -> bool { matches!(self.mode, Mode::Follow | Mode::FirstPerson) }
    /// Follow with feel: the camera leads the motion a little, pulls back and widens the lens with speed (a sense of velocity).
    pub fn update_moving(&mut self, target: Vec3, velocity: Vec3, dt: f32, cam: &mut Camera) {
        let flat = Vec3::new(velocity.x, 0.0, velocity.z); let want = (flat * 0.22).clamp_length_max(2.2);
        self.lead = self.lead.lerp(want, 1.0 - (-3.0 * dt).exp());
        let speed = flat.length(); self.kick += ((speed / 12.0).clamp(0.0, 1.0) - self.kick) * (1.0 - (-4.0 * dt).exp());
        let d0 = self.distance; self.distance = d0 * (1.0 + 0.12 * self.kick);
        self.update(target + self.lead, dt, cam); self.distance = d0;
        cam.fov_y = self.fov + 0.14 * self.kick;
    }
    /// Smoothly follow `target` (frame-rate independent) and write eye/target into `cam`.
    pub fn update(&mut self, target: Vec3, dt: f32, cam: &mut Camera) {
        if self.mode == Mode::FirstPerson {
            let head = target + Vec3::Y * 1.6; self.focus = head;
            let look = Vec3::new(-self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), -self.yaw.cos() * self.pitch.cos());
            cam.eye = head; cam.target = head + look; cam.fov_y = self.fov; cam.ortho_h = None; return;
        }
        if self.mode == Mode::Fixed {
            // A fixed camera is composed on the room, not on the player: it only leans a fifth of the way toward them.
            let aim = Vec3::Y.lerp(target + Vec3::Y, FIXED_PAN);
            self.focus = self.focus.lerp(aim, 1.0 - (-8.0 * dt).exp());
            cam.eye = self.fixed_eye.unwrap_or(crate::perspective::DEFAULT_FIXED_EYE); cam.target = self.focus; self.lens(cam); return;
        }
        self.pitch = self.pitch.clamp(0.05, 1.3);
        self.focus = self.focus.lerp(target + Vec3::Y * (1.0 + self.raise), 1.0 - (-8.0 * dt).exp());
        let off = Vec3::new(self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), self.yaw.cos() * self.pitch.cos());
        cam.eye = self.focus + off * self.distance;
        cam.target = self.focus; self.lens(cam);
        // Open country: never inside a hill, and never with a hill between you and the player. Comes in quickly, goes back out slowly.
        if crate::terrain::is_open() && !self.ortho { let mut clear = 1.0f32; for k in 1..=24 { let t = k as f32 / 24.0; let q = self.focus + off * self.distance * t; if crate::terrain::height(q.x, q.z) > q.y - 0.5 { clear = ((k - 1) as f32 / 24.0).max(0.25); break; } }
            let rate = if clear < self.clear { 9.0 } else { 1.2 }; self.clear += (clear - self.clear) * (1.0 - (-rate * dt).exp()); cam.eye = self.focus + off * self.distance * self.clear; cam.eye.y = cam.eye.y.max(crate::terrain::height(cam.eye.x, cam.eye.z) + 0.6).max(if crate::terrain::is_sea() { crate::terrain::WATER_LEVEL + 3.0 } else { f32::MIN }); }
        // Never sit inside or behind a wall: pull in along the line from the player (perspective rigs only; ortho rigs fade instead).
        if self.pull_in && !self.ortho {
            let d0 = self.distance.max(1e-3); let mut d = d0;
            for (c, h) in &self.obstacles { if let Some(t) = crate::camrig::ray_aabb(self.focus, off, *c, *h, d0) { d = d.min((t - 0.25).max(0.3)); } }
            // In at once, out again gently. Close up it slides over the shoulder instead of staring into the back of a head.
            let k = d / d0; self.room = if k < self.room { k } else { self.room + (k - self.room) * (1.0 - (-2.5 * dt).exp()) }; let d = d0 * self.room;
            let near = (1.0 - d / 1.7).clamp(0.0, 1.0) * smoothstep(1.9, 2.4, d0); let right = Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin()); let mut slide = right * 0.62 * near; for (c, h) in &self.obstacles { if let Some(t) = crate::camrig::ray_aabb(self.focus + off * d, right, *c, *h, 0.9) { slide = slide.clamp_length_max((t - 0.25).max(0.0)); } }
            cam.eye = self.focus + off * d + slide + Vec3::Y * 0.38 * near; cam.target = self.focus + slide * 0.8 + Vec3::Y * 0.25 * near;
        }
    }
    /// Lens: field of view, and the orthographic height that frames the same area at the focus distance.
    fn lens(&self, cam: &mut Camera) {
        cam.fov_y = self.fov;
        cam.ortho_h = if self.ortho { Some(2.0 * (cam.eye - cam.target).length() * (self.fov * 0.5).tan()) } else { None };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_leads_motion_and_widens_with_speed_then_settles() {
        let mut c = Camera::new(1.0); let mut f = FollowCamera::new(Vec3::ZERO);
        for _ in 0..240 { f.update_moving(Vec3::ZERO, Vec3::new(0.0, 0.0, -10.0), 1.0 / 60.0, &mut c); }
        assert!(c.target.z < -1.0, "looks ahead of the player: {}", c.target.z); assert!(c.fov_y > 55f32.to_radians() + 0.08, "lens widens");
        for _ in 0..600 { f.update_moving(Vec3::ZERO, Vec3::ZERO, 1.0 / 60.0, &mut c); }
        assert!(c.target.z.abs() < 0.02 && (c.fov_y - 55f32.to_radians()).abs() < 0.005, "settles when still");
    }
    #[test]
    fn camera_modes_frame_the_player_and_lock_the_yaw() {
        let p = Vec3::new(3.0, 0.0, -2.0);
        for (m, d) in [(Mode::TopDown, 16.0), (Mode::Side, 14.0), (Mode::Isometric, 18.0)] {
            let mut c = Camera::new(1.0); let mut f = FollowCamera::new(p); f.set_mode(m, None);
            for _ in 0..240 { f.update(p, 1.0 / 60.0, &mut c); }
            assert!(!f.turnable()); assert!(((c.eye - c.target).length() - d).abs() < 0.01, "{m:?} distance");
            assert!((c.target - (p + Vec3::Y)).length() < 0.01, "{m:?} looks at the player");
        }
        let mut c = Camera::new(1.0); let mut f = FollowCamera::new(p); f.set_mode(Mode::TopDown, None); f.update(p, 1.0, &mut c);
        assert!(c.eye.y > c.target.y + 10.0, "top-down looks down");
        f.set_mode(Mode::FirstPerson, None); f.update(p, 1.0 / 60.0, &mut c);
        assert!((c.eye - (p + Vec3::Y * 1.6)).length() < 1e-4 && f.turnable(), "first person sits at head height");
        f.set_mode(Mode::Follow, Some(5.0)); for _ in 0..300 { f.update(p, 1.0 / 60.0, &mut c); } assert!(((c.eye - c.target).length() - 5.0).abs() < 0.01);
    }
    #[test]
    fn matrix_is_finite_for_any_aspect() {
        for a in [0.0, 0.5, 1.0, 16.0 / 9.0, 4.0] {
            assert!(Camera::new(a).view_proj().to_cols_array().iter().all(|v| v.is_finite()));
        }
    }
    #[test]
    fn target_projects_to_screen_center_in_depth_range() {
        let p = Camera::new(1.0).view_proj().project_point3(Vec3::ZERO);
        assert!(p.x.abs() < 1e-5 && p.y.abs() < 1e-5 && p.z > 0.0 && p.z < 1.0);
    }
    #[test]
    fn follow_camera_converges_behind_target() {
        let mut c = Camera::new(1.0); let mut f = FollowCamera::new(Vec3::ZERO);
        for _ in 0..300 { f.update(Vec3::new(5.0, 0.0, 5.0), 1.0 / 60.0, &mut c); }
        assert!((c.target - Vec3::new(5.0, 1.0, 5.0)).length() < 1e-2);
        assert!(c.eye.z > c.target.z && c.eye.y > c.target.y);
        assert!(c.view_proj().is_finite());
    }
}
