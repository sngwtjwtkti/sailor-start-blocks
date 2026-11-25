//! Parent-before-child skeletons, inverse binds and deterministic fixed-step locomotion.
use glam::{Mat4, Quat, Vec3};

#[derive(Clone, Debug)]
pub struct Joint {
    pub parent: Option<usize>,
    pub local_bind: Mat4,
    pub inverse_bind: Mat4,
}

#[derive(Clone)]
pub struct Rig {
    pub joints: Vec<Joint>,
    pub bind_world: Vec<Mat4>,
    pub skin_matrices: Vec<Mat4>,
    time: f32,
    phase: f32,
    stride: f32,
    /// Terrain height under the left/right foot relative to the root, set before `step`.
    ground: (f32, f32),
    pub pelvis_drop: f32,
}

impl Rig {
    pub fn new(binds: &[(Option<usize>, Vec3)]) -> Result<Self, &'static str> {
        if binds.is_empty() { return Err("empty skeleton"); }
        let mut joints = Vec::new();
        let mut bind_world: Vec<Mat4> = Vec::new();
        for (index, &(parent, translation)) in binds.iter().enumerate() {
            if !translation.is_finite() || parent.is_some_and(|p| p >= index) {
                return Err("nonfinite bind or parent not before child");
            }
            let local_bind = Mat4::from_translation(translation);
            let world = parent.map_or(local_bind, |p| bind_world[p] * local_bind);
            joints.push(Joint { parent, local_bind, inverse_bind: world.inverse() });
            bind_world.push(world);
        }
        Ok(Self { skin_matrices: vec![Mat4::IDENTITY; joints.len()], joints, bind_world, time: 0.0, phase: 0.0, stride: 0.0, ground: (0.0, 0.0), pelvis_drop: 0.0 })
    }

    pub fn humanoid() -> Self {
        Self::new(&[
            (None, Vec3::new(0.0, 0.94, 0.0)), // hips 0
            (Some(0), Vec3::new(0.0, 0.42, 0.0)), // chest 1
            (Some(1), Vec3::new(0.0, 0.27, 0.0)), // head 2
            (Some(1), Vec3::new(-0.26, 0.05, 0.0)), // shoulder 3
            (Some(3), Vec3::new(-0.06, -0.28, 0.0)), // elbow 4
            (Some(4), Vec3::new(0.0, -0.27, 0.0)), // hand 5
            (Some(1), Vec3::new(0.26, 0.05, 0.0)), // shoulder 6
            (Some(6), Vec3::new(0.06, -0.28, 0.0)), // elbow 7
            (Some(7), Vec3::new(0.0, -0.27, 0.0)), // hand 8
            (Some(0), Vec3::new(-0.14, -0.03, 0.0)), // hip 9
            (Some(9), Vec3::new(0.0, -0.42, 0.0)), // knee 10
            (Some(10), Vec3::new(0.0, -0.42, 0.0)), // foot 11
            (Some(0), Vec3::new(0.14, -0.03, 0.0)), // hip 12
            (Some(12), Vec3::new(0.0, -0.42, 0.0)), // knee 13
            (Some(13), Vec3::new(0.0, -0.42, 0.0)), // foot 14
        ]).expect("built-in hierarchy")
    }

    /// Feed terrain heights (relative to the root's ground) under each foot; non-finite input is ignored.
    pub fn set_ground(&mut self, left: f32, right: f32) {
        if left.is_finite() && right.is_finite() { self.ground = (left.clamp(-0.6, 0.6), right.clamp(-0.6, 0.6)); }
    }

    pub fn step(&mut self, dt: f32, speed: f32, grounded: bool, vertical_speed: f32) {
        if !dt.is_finite() || !speed.is_finite() || !vertical_speed.is_finite() || dt <= 0.0 { return; }
        self.time = (self.time + dt) % 1000.0;
        self.stride += ((speed / 6.0).clamp(0.0, 1.4) - self.stride) * (dt * 12.0).min(1.0);
        self.phase = (self.phase + dt * (5.0 + speed.min(12.0))) % std::f32::consts::TAU;
        let swing = self.phase.sin() * self.stride * 0.62;
        let mut rotations = vec![Quat::IDENTITY; self.joints.len()];
        if rotations.len() == 15 {
            rotations[1] = Quat::from_rotation_x(-self.stride * 0.10) * Quat::from_rotation_y(swing * 0.12);
            rotations[3] = Quat::from_rotation_x(-swing * 0.8);
            rotations[6] = Quat::from_rotation_x(swing * 0.8);
            rotations[4] = Quat::from_rotation_x(-0.22 - self.stride * 0.3);
            rotations[7] = rotations[4];
            rotations[9] = Quat::from_rotation_x(swing);
            rotations[12] = Quat::from_rotation_x(-swing);
            rotations[10] = Quat::from_rotation_x((-self.phase.sin()).max(0.0) * self.stride * 0.95);
            rotations[13] = Quat::from_rotation_x(self.phase.sin().max(0.0) * self.stride * 0.95);
            // Ground alignment: the pelvis drops to the lower foot and the higher leg flexes to reach its ground.
            let (gl, gr) = if grounded { self.ground } else { (0.0, 0.0) };
            let target_drop = gl.min(gr).min(0.0).max(-0.35);
            self.pelvis_drop += (target_drop - self.pelvis_drop) * (dt * 14.0).min(1.0);
            // Two-bone IK for equal 0.42 m segments: bending thigh by -a and knee by 2a shortens the leg to 0.84·cos(a).
            let flex = |h: f32, drop: f32| ((0.84 - (h - drop).clamp(0.0, 0.5)) / 0.84).acos();
            let (fl, fr) = (flex(gl, self.pelvis_drop), flex(gr, self.pelvis_drop));
            rotations[9] = rotations[9] * Quat::from_rotation_x(-fl);
            rotations[10] = rotations[10] * Quat::from_rotation_x(fl * 2.0);
            rotations[12] = rotations[12] * Quat::from_rotation_x(-fr);
            rotations[13] = rotations[13] * Quat::from_rotation_x(fr * 2.0);
            if !grounded {
                let tuck = (vertical_speed * 0.04).clamp(-0.15, 0.3);
                rotations[9] = Quat::from_rotation_x(-0.35 - tuck);
                rotations[12] = Quat::from_rotation_x(-0.25 - tuck);
                rotations[10] = Quat::from_rotation_x(0.7);
                rotations[13] = Quat::from_rotation_x(0.55);
                rotations[3] = Quat::from_rotation_z(-0.45);
                rotations[6] = Quat::from_rotation_z(0.45);
            }
        }
        let mut world = vec![Mat4::IDENTITY; self.joints.len()];
        for (i, joint) in self.joints.iter().enumerate() {
            let mut local = joint.local_bind * Mat4::from_quat(rotations[i]);
            if i == 0 { local.w_axis.y += self.pelvis_drop; local.w_axis.y += (self.time * 2.5).sin() * 0.008 + self.phase.cos().abs() * self.stride * 0.018; }
            world[i] = joint.parent.map_or(local, |p| world[p] * local);
            self.skin_matrices[i] = world[i] * joint.inverse_bind;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inverse_binds_cancel_rest_pose() {
        let rig = Rig::humanoid();
        for (i, j) in rig.joints.iter().enumerate() {
            assert!((rig.bind_world[i] * j.inverse_bind).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        }
    }
    #[test]
    fn hierarchy_rejects_cycles_and_nonfinite_binds() {
        assert!(Rig::new(&[(Some(0), Vec3::ZERO)]).is_err());
        assert!(Rig::new(&[(None, Vec3::splat(f32::NAN))]).is_err());
    }
    #[test]
    fn movement_and_jump_change_pose_and_stay_finite() {
        let mut idle = Rig::humanoid(); let mut run = idle.clone(); let mut jump = idle.clone();
        for _ in 0..30 {
            idle.step(1.0 / 60.0, 0.0, true, 0.0);
            run.step(1.0 / 60.0, 6.0, true, 0.0);
            jump.step(1.0 / 60.0, 6.0, false, 8.0);
        }
        assert!(!idle.skin_matrices[9].abs_diff_eq(run.skin_matrices[9], 0.01));
        assert!(!run.skin_matrices[10].abs_diff_eq(jump.skin_matrices[10], 0.01));
        for _ in 0..100_000 { run.step(1.0 / 60.0, 10.0, true, 0.0); }
        assert!(run.skin_matrices.iter().all(|m| m.is_finite()));
    }
    #[test]
    fn speed_blends_idle_walk_run() {
        let arm = |speed: f32| { let mut r = Rig::humanoid(); let mut peak = 0.0f32;
            for _ in 0..120 { r.step(1.0 / 60.0, speed, true, 0.0); let p = r.skin_matrices[9].transform_point3(r.bind_world[11].w_axis.truncate());
                peak = peak.max((p.z - r.bind_world[11].w_axis.z).abs()); } peak };
        let (idle, walk, run) = (arm(0.0), arm(3.0), arm(8.0));
        assert!(idle < 0.02 && walk > idle + 0.1 && run > walk + 0.05, "{idle} {walk} {run}");
    }
    #[test]
    fn feet_plant_on_uneven_ground() {
        let foot = |r: &Rig, j: usize| r.skin_matrices[j].transform_point3(r.bind_world[j].w_axis.truncate()).y;
        let mut flat = Rig::humanoid(); let mut slope = Rig::humanoid();
        slope.set_ground(-0.2, 0.1);
        for _ in 0..60 { flat.step(1.0 / 60.0, 0.0, true, 0.0); slope.step(1.0 / 60.0, 0.0, true, 0.0); }
        assert!((slope.pelvis_drop + 0.2).abs() < 0.01, "pelvis follows lower foot");
        assert!((foot(&slope, 11) - (foot(&flat, 11) - 0.2)).abs() < 0.03, "left foot reaches lower ground");
        assert!(foot(&slope, 14) > foot(&flat, 14) + 0.05, "right leg flexes up to higher ground");
        slope.set_ground(f32::NAN, 9.0); slope.step(1.0 / 60.0, 0.0, true, 0.0);
        assert!(slope.skin_matrices.iter().all(|m| m.is_finite()) && slope.pelvis_drop >= -0.35);
    }
    #[test]
    fn child_inherits_parent_rotation() {
        let mut rig = Rig::humanoid(); rig.step(1.0 / 60.0, 0.0, false, 8.0);
        let hand = rig.skin_matrices[5].transform_point3(rig.bind_world[5].w_axis.truncate());
        assert!((hand - rig.bind_world[5].w_axis.truncate()).length() > 0.1);
    }
}