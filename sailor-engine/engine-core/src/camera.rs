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

pub struct FollowCamera { pub yaw: f32, pub pitch: f32, pub distance: f32, pub focus: Vec3 }
impl FollowCamera {
    pub fn new(focus: Vec3) -> Self { Self { yaw: 0.0, pitch: 0.42, distance: 9.0, focus } }
    /// Smoothly follow `target` (frame-rate independent) and write eye/target into `cam`.
    pub fn update(&mut self, target: Vec3, dt: f32, cam: &mut Camera) {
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
