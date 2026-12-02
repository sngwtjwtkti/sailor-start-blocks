//! Perspective camera and a smoothed third-person follow rig.
use glam::{Mat4, Vec3};

pub struct Camera { pub eye: Vec3, pub target: Vec3, pub up: Vec3, pub fov_y: f32, pub aspect: f32, pub z_near: f32, pub z_far: f32 }

impl Camera {
    pub fn new(aspect: f32) -> Self {
        Self { eye: Vec3::new(0.0, 1.5, 3.0), target: Vec3::ZERO, up: Vec3::Y, fov_y: 55f32.to_radians(), aspect, z_near: 0.1, z_far: 200.0 }
    }
    pub fn view_proj(&self) -> Mat4 {
        Mat4::perspective_rh(self.fov_y, self.aspect.max(1e-4), self.z_near, self.z_far) * Mat4::look_at_rh(self.eye, self.target, self.up)
    }
}

/// How the camera frames the player. Fixed modes lock the yaw so controls stay world-aligned.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Mode { #[default] Follow, TopDown, Side, Isometric, FirstPerson }
pub struct FollowCamera { pub yaw: f32, pub pitch: f32, pub distance: f32, pub focus: Vec3, lead: Vec3, kick: f32, pub mode: Mode }
impl FollowCamera {
    pub fn new(focus: Vec3) -> Self { Self { yaw: 0.0, pitch: 0.42, distance: 9.0, focus, lead: Vec3::ZERO, kick: 0.0, mode: Mode::Follow } }
    /// Switch mode; `distance` overrides the mode's default (metres).
    pub fn set_mode(&mut self, mode: Mode, distance: Option<f32>) {
        self.mode = mode;
        let (yaw, pitch, d) = match mode { Mode::Follow => (self.yaw, 0.42, 9.0), Mode::TopDown => (0.0, 1.3, 16.0), Mode::Side => (0.0, 0.12, 14.0), Mode::Isometric => (std::f32::consts::FRAC_PI_4, 0.61, 18.0), Mode::FirstPerson => (self.yaw, 0.0, 0.0) };
        self.yaw = yaw; self.pitch = pitch; self.distance = distance.unwrap_or(d);
    }
    /// Whether the player may turn the camera (Q/E).
    /// Swing the view behind a vehicle's heading (smoothly); used while driving.
    pub fn chase(&mut self, heading: f32, dt: f32) {
        let mut d = (heading - self.yaw) % std::f32::consts::TAU; if d > std::f32::consts::PI { d -= std::f32::consts::TAU; } if d < -std::f32::consts::PI { d += std::f32::consts::TAU; }
        self.yaw += d * (3.5 * dt).min(1.0);
    }
    pub fn turnable(&self) -> bool { matches!(self.mode, Mode::Follow | Mode::FirstPerson) }
    /// Follow with feel: the camera leads the motion a little, pulls back and widens the lens with speed (a sense of velocity).
    pub fn update_moving(&mut self, target: Vec3, velocity: Vec3, dt: f32, cam: &mut Camera) {
        let flat = Vec3::new(velocity.x, 0.0, velocity.z); let want = (flat * 0.22).clamp_length_max(2.2);
        self.lead = self.lead.lerp(want, 1.0 - (-3.0 * dt).exp());
        let speed = flat.length(); self.kick += ((speed / 12.0).clamp(0.0, 1.0) - self.kick) * (1.0 - (-4.0 * dt).exp());
        let d0 = self.distance; self.distance = d0 * (1.0 + 0.12 * self.kick);
        self.update(target + self.lead, dt, cam); self.distance = d0;
        cam.fov_y = 55f32.to_radians() + 0.14 * self.kick;
    }
    /// Smoothly follow `target` (frame-rate independent) and write eye/target into `cam`.
    pub fn update(&mut self, target: Vec3, dt: f32, cam: &mut Camera) {
        if self.mode == Mode::FirstPerson {
            let head = target + Vec3::Y * 1.6; self.focus = head;
            let look = Vec3::new(-self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), -self.yaw.cos() * self.pitch.cos());
            cam.eye = head; cam.target = head + look; return;
        }
        self.pitch = self.pitch.clamp(0.05, 1.3);
        self.focus = self.focus.lerp(target + Vec3::Y, 1.0 - (-8.0 * dt).exp());
        let off = Vec3::new(self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), self.yaw.cos() * self.pitch.cos());
        cam.eye = self.focus + off * self.distance;
        cam.target = self.focus;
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
