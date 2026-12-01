//! Camera rigs: third person with wall collision and frame-rate independent smoothing, first person, cinematic spline.
//! Convention matches the sim: yaw 0 looks down -Z.
use glam::Vec3;

pub fn forward(yaw: f32, pitch: f32) -> Vec3 { Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos()) }

/// Ray vs axis-aligned box (slab method). Returns distance of first hit within `max`.
pub fn ray_aabb(o: Vec3, d: Vec3, center: Vec3, half: Vec3, max: f32) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, max);
    for a in 0..3 {
        let (oa, da, lo, hi) = (o[a], d[a], center[a] - half[a], center[a] + half[a]);
        if da.abs() < 1e-8 { if oa < lo || oa > hi { return None; } continue; }
        let (mut ta, mut tb) = ((lo - oa) / da, (hi - oa) / da); if ta > tb { std::mem::swap(&mut ta, &mut tb); }
        t0 = t0.max(ta); t1 = t1.min(tb); if t0 > t1 { return None; }
    }
    Some(t0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamPose { pub pos: Vec3, pub look_at: Vec3 }

/// Orbit behind the player; pulled in so the camera never sits inside or behind an obstacle.
pub fn third_person(player: Vec3, yaw: f32, pitch: f32, dist: f32, height: f32, obstacles: &[(Vec3, Vec3)]) -> CamPose {
    let pivot = player + Vec3::Y * height;
    let dir = -forward(yaw, pitch);
    let mut d = dist;
    for (c, h) in obstacles { if let Some(t) = ray_aabb(pivot, dir, *c, *h, dist) { d = d.min((t - 0.25).max(0.3)); } }
    CamPose { pos: pivot + dir * d, look_at: pivot }
}

pub fn first_person(player: Vec3, yaw: f32, pitch: f32, eye: f32) -> CamPose {
    let pos = player + Vec3::Y * eye; CamPose { pos, look_at: pos + forward(yaw, pitch) }
}

/// Exponential smoothing that gives the same result at 30, 60 or 120 Hz.
pub fn smooth(current: Vec3, target: Vec3, lag_secs: f32, dt: f32) -> Vec3 {
    if lag_secs <= 0.0 { return target; }
    current + (target - current) * (1.0 - (-dt / lag_secs).exp())
}

/// Catmull-Rom through control points; t in 0..=1 over the whole path.
pub fn spline(points: &[Vec3], t: f32) -> Vec3 {
    match points.len() { 0 => return Vec3::ZERO, 1 => return points[0], _ => {} }
    let segs = (points.len() - 1) as f32; let x = t.clamp(0.0, 1.0) * segs; let i = (x.floor() as usize).min(points.len() - 2); let u = x - i as f32;
    let p = |k: isize| points[(k.clamp(0, points.len() as isize - 1)) as usize];
    let (p0, p1, p2, p3) = (p(i as isize - 1), p(i as isize), p(i as isize + 1), p(i as isize + 2));
    0.5 * ((2.0 * p1) + (-p0 + p2) * u + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u * u + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * u * u * u)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn open_space_places_camera_at_full_distance_behind() {
        let c = third_person(Vec3::ZERO, 0.0, 0.0, 4.0, 1.5, &[]);
        assert!((c.pos - Vec3::new(0.0, 1.5, 4.0)).length() < 1e-4, "{:?}", c.pos); assert_eq!(c.look_at, Vec3::new(0.0, 1.5, 0.0));
    }
    #[test]
    fn wall_behind_pulls_camera_in_and_never_inside() {
        let wall = (Vec3::new(0.0, 1.5, 3.0), Vec3::new(5.0, 5.0, 0.5)); // front face at z=2.5
        let c = third_person(Vec3::ZERO, 0.0, 0.0, 4.0, 1.5, &[wall]);
        assert!(c.pos.z < 2.5 && c.pos.z > 1.0, "{:?}", c.pos);
        assert!(ray_aabb(c.pos, Vec3::Y, wall.0, wall.1, 0.01).is_none());
    }
    #[test]
    fn smoothing_is_frame_rate_independent_and_converges() {
        let run = |hz: f32| { let mut p = Vec3::ZERO; for _ in 0..(hz as i32) { p = smooth(p, Vec3::X * 10.0, 0.25, 1.0 / hz); } p };
        assert!((run(30.0) - run(120.0)).length() < 1e-3); assert!((run(60.0).x - 10.0).abs() < 0.2);
    }
    #[test]
    fn spline_passes_through_control_points() {
        let pts = [Vec3::ZERO, Vec3::new(5.0, 2.0, 0.0), Vec3::new(10.0, 0.0, 5.0)];
        assert!((spline(&pts, 0.0) - pts[0]).length() < 1e-5 && (spline(&pts, 0.5) - pts[1]).length() < 1e-4 && (spline(&pts, 1.0) - pts[2]).length() < 1e-4);
    }
    #[test]
    fn first_person_looks_where_yaw_and_pitch_say() {
        let c = first_person(Vec3::ZERO, 0.0, 0.0, 1.7); assert!((c.look_at - c.pos - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);
        let c = first_person(Vec3::ZERO, std::f32::consts::FRAC_PI_2, 0.0, 1.7); assert!((c.look_at - c.pos - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-5);
    }
    #[test]
    fn ray_misses_and_parallel_cases() {
        assert!(ray_aabb(Vec3::new(0.0, 5.0, 0.0), Vec3::Z, Vec3::ZERO, Vec3::ONE, 10.0).is_none());
        assert!(ray_aabb(Vec3::new(0.0, 0.0, -5.0), Vec3::Z, Vec3::ZERO, Vec3::ONE, 10.0).is_some());
    }
}
