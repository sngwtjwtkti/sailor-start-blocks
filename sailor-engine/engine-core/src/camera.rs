//! Perspective camera producing a view-projection matrix.
use glam::{Mat4, Vec3};

pub struct Camera { pub eye: Vec3, pub target: Vec3, pub up: Vec3, pub fov_y: f32, pub aspect: f32, pub z_near: f32, pub z_far: f32 }

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform { pub view_proj: [[f32; 4]; 4] }

impl Camera {
    pub fn new(aspect: f32) -> Self {
        Self { eye: Vec3::new(0.0, 1.5, 3.0), target: Vec3::ZERO, up: Vec3::Y, fov_y: 45f32.to_radians(), aspect, z_near: 0.1, z_far: 100.0 }
    }
    pub fn view_proj(&self) -> Mat4 {
        Mat4::perspective_rh(self.fov_y, self.aspect.max(1e-4), self.z_near, self.z_far) * Mat4::look_at_rh(self.eye, self.target, self.up)
    }
    pub fn uniform(&self, model: Mat4) -> CameraUniform { CameraUniform { view_proj: (self.view_proj() * model).to_cols_array_2d() } }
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
}
