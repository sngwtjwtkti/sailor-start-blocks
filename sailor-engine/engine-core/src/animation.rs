//! Parent-before-child skeletons, inverse binds and deterministic fixed-step locomotion.
use glam::{Mat4, Quat, Vec3};
const GAIT_DUTY: f32 = 0.6;
use crate::rigging::{two_bone_ik_limited, Animator, Clip, Spring, ELBOW_BEND, KNEE_BEND};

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
    /// 0..1 gait amount (smoothed): scales the leg swing, the knee lift and the walking crouch.
    gait: f32,
    /// Terrain height under the left/right foot relative to the root, set before `step`.
    ground: (f32, f32),
    pub pelvis_drop: f32,
    /// Look-at target in rig (bind) space; head and spine turn toward it smoothly, clamped.
    pub look_target: Option<Vec3>,
    look: (f32, f32),
    /// Right-hand reach target in rig space, solved by pole-target two-bone IK (elbow hinted down/back).
    pub hand_target: Option<Vec3>,
    strap: Option<Spring>,
    /// Hair secondary motion: one spring per hair chain (root joint, tip joint), with a gentle deterministic breeze.
    hair: Vec<(usize, usize, Spring)>,
    /// Facial rig controls (jaw, gaze, lids, brows, mouth corners), applied to the face joints every step.
    pub face: crate::character::FacePose,
    pub overlay: Animator,
    /// Data-driven body pose (rotations for the leading joints and a hips height offset). Replaces the built-in locomotion; face, look, hair and overlay layers still apply.
    pub driven: Option<(Vec<Quat>, f32)>,
    /// Joint world matrices of the last evaluated pose (for debug skeleton inspection).
    pub world: Vec<Mat4>,
    /// Plant each foot in the world while it is in contact and re-solve the leg with the joint-limited IK, so the sine walk cannot skate.
    pub foot_lock: bool,
    plant: [Option<Vec3>; 2], plant_w: [f32; 2], travel: f32, prev_fz: [f32; 2], speed_now: f32,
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
        Ok(Self { skin_matrices: vec![Mat4::IDENTITY; joints.len()], world: bind_world.clone(), joints, bind_world, time: 0.0, phase: 0.0, stride: 0.0, gait: 0.0, ground: (0.0, 0.0), pelvis_drop: 0.0,
            look_target: None, look: (0.0, 0.0), hand_target: None, strap: None, hair: vec![], face: Default::default(), overlay: Animator::default(), driven: None, foot_lock: true, plant: [None; 2], plant_w: [0.0; 2], travel: 0.0, prev_fz: [0.0; 2], speed_now: 0.0 })
    }

    /// The character skeleton for the selected character: the 17-joint body plus its face and hair joints.
    pub fn humanoid() -> Self { Self::humanoid_for(&crate::character::CharacterParams::selected()) }
    /// Body skeleton plus face joints (jaw, eyes, four lids, brows, mouth corners) and hair chains placed on this
    /// character's own landmarks, so the same skin weights drive every generated face.
    pub fn humanoid_for(p: &crate::character::CharacterParams) -> Self {
        let body = Self::body();
        let mut binds: Vec<(Option<usize>, Vec3)> = (0..body.joints.len()).map(|i| (body.joints[i].parent, body.joints[i].local_bind.w_axis.truncate())).collect();
        let mut world: Vec<Vec3> = body.bind_world.iter().map(|m| m.w_axis.truncate()).collect();
        for (parent, at) in crate::character::face_joints(p, &body) {
            binds.push((Some(parent), at - world[parent])); world.push(at);
        }
        let mut rig = Self::new(&binds).expect("face joints follow the head");
        rig.face = crate::character::FacePose::selected(); rig.face.lid_travel = crate::character::lid_travel(p);
        rig
    }
    /// The 17-joint body skeleton (hips, chest, head, arms, legs, back strap).
    pub fn body() -> Self {
        Self::new(&[
            (None, Vec3::new(0.0, 0.94, 0.0)), // hips 0
            (Some(0), Vec3::new(0.0, 0.42, 0.0)), // chest 1
            (Some(1), Vec3::new(0.0, 0.27, 0.0)), // head 2
            (Some(1), Vec3::new(-0.20, 0.05, 0.0)), // shoulder 3
            (Some(3), Vec3::new(-0.06, -0.28, 0.0)), // elbow 4
            (Some(4), Vec3::new(0.0, -0.27, 0.0)), // hand 5
            (Some(1), Vec3::new(0.20, 0.05, 0.0)), // shoulder 6
            (Some(6), Vec3::new(0.06, -0.28, 0.0)), // elbow 7
            (Some(7), Vec3::new(0.0, -0.27, 0.0)), // hand 8
            (Some(0), Vec3::new(-0.095, -0.03, 0.0)), // hip 9
            (Some(9), Vec3::new(0.0, -0.42, 0.0)), // knee 10
            (Some(10), Vec3::new(0.0, -0.42, 0.0)), // foot 11
            (Some(0), Vec3::new(0.095, -0.03, 0.0)), // hip 12
            (Some(12), Vec3::new(0.0, -0.42, 0.0)), // knee 13
            (Some(13), Vec3::new(0.0, -0.42, 0.0)), // foot 14
            (Some(1), Vec3::new(0.0, 0.18, 0.13)), // back strap root 15 (secondary spring)
            (Some(15), Vec3::new(0.0, -0.34, 0.03)), // strap tip 16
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
        // Cadence follows speed through a cycle length (metres per full stride), so a planted foot's stance distance stays inside what a leg can reach.
        let cyc = (1.0 + 0.12 * speed.min(12.0)).clamp(1.0, 2.0);
        self.phase = (self.phase + dt * std::f32::consts::TAU * speed.clamp(0.4, 12.0) / cyc) % std::f32::consts::TAU;
        self.gait += ((speed / 0.5).clamp(0.0, 1.0) - self.gait) * (dt * 10.0).min(1.0);
        let swing = self.phase.sin() * self.stride * 0.62;
        let leg_amp = ((cyc / 4.0) / 0.84).min(0.5).asin() * self.gait;
        let lswing = self.phase.sin() * leg_amp;
        let half_step = 0.5 * GAIT_DUTY * cyc;
        let crouch = 0.7 * (0.01 + 0.84 - (0.84f32 * 0.84 - (half_step * 1.05).powi(2)).max(0.04).sqrt());
        let mut rotations = vec![Quat::IDENTITY; self.joints.len()];
        if rotations.len() >= 15 {
            rotations[1] = Quat::from_rotation_x(-self.stride * 0.10) * Quat::from_rotation_y(swing * 0.12);
            rotations[3] = Quat::from_rotation_x(-swing * 0.8);
            rotations[6] = Quat::from_rotation_x(swing * 0.8);
            rotations[4] = Quat::from_rotation_x(-0.22 - self.stride * 0.3);
            rotations[7] = rotations[4];
            rotations[9] = Quat::from_rotation_x(lswing);
            rotations[12] = Quat::from_rotation_x(-lswing);
            rotations[10] = Quat::from_rotation_x((-self.phase.sin()).max(0.0) * self.gait * 0.9);
            rotations[13] = Quat::from_rotation_x(self.phase.sin().max(0.0) * self.gait * 0.9);
            // Ground alignment: the pelvis drops to the lower foot and the higher leg flexes to reach its ground.
            let (gl, gr) = if grounded { self.ground } else { (0.0, 0.0) };
            let target_drop = (gl.min(gr).min(0.0) - self.gait * crouch).max(-0.35);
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
        if let Some((pose, _)) = &self.driven { for (j, q) in pose.iter().enumerate().take(rotations.len()) { rotations[j] = *q; } }
        let n = self.joints.len();
        // Layer: look-at. Spine takes 30 %, neck/head 70 % of a smoothed, clamped yaw/pitch toward the target.
        let (ty, tp) = match self.look_target.filter(|t| t.is_finite() && n >= 3) {
            Some(t) => { let d = t - self.bind_world[2].w_axis.truncate();
                ((-d.x).atan2(-d.z).clamp(-1.2, 1.2), (d.y.atan2(horizontal_len(d))).clamp(-0.6, 0.6)) }
            None => (0.0, 0.0) };
        let k = (dt * 8.0).min(1.0);
        self.look.0 += (ty - self.look.0) * k; self.look.1 += (tp - self.look.1) * k;
        if n >= 3 {
            rotations[1] = Quat::from_rotation_y(self.look.0 * 0.3) * rotations[1];
            rotations[2] = Quat::from_rotation_y(self.look.0 * 0.7) * Quat::from_rotation_x(self.look.1 * 0.7) * rotations[2];
        }
        // Layer: facial rig (jaw, gaze, lids, brows, mouth corners) on the face joints.
        if n > crate::character::JAW { self.face.apply(&mut rotations); }
        // Layer: clip overlay, cross-faded per joint over the procedural base.
        self.overlay.step(dt);
        let (pose, weights) = self.overlay.evaluate(n);
        for j in 0..n { if weights[j] > 0.0 { rotations[j] = rotations[j].slerp(pose[j].r, weights[j]).normalize(); } }
        let mut world = vec![Mat4::IDENTITY; n];
        for i in 0..n { self.eval_joint(i, &rotations, &mut world); }
        // Layer: foot lock. The root travels `speed` m/s along -z; a foot in contact stays where it landed (in ground space).
        if self.foot_lock && grounded && n >= 15 { self.travel += speed * dt; self.speed_now = speed;
            if self.driven.is_none() { if self.gait > 0.02 { self.gait_feet(cyc, &mut rotations, &mut world); } } else { self.lock_feet(dt, &mut rotations, &mut world); } } else { self.plant = [None; 2]; self.plant_w = [0.0; 2]; }
        // Layer: pole-target arm IK on the right arm (6 shoulder, 7 elbow, 8 hand).
        if let Some(target) = self.hand_target.filter(|t| t.is_finite() && n >= 9) {
            let p = |j: usize, w: &[Mat4]| w[j].w_axis.truncate();
            let (r, m, e) = (p(6, &world), p(7, &world), p(8, &world));
            let pole = m + Vec3::new(0.3, -0.4, 0.5);
            let (nm, ne) = two_bone_ik_limited(r, m, e, target, pole, ELBOW_BEND);
            rotations[6] = rotations[6] * self.aim_local(6, &world, m - r, nm - r);
            for i in 6..9 { self.eval_joint(i, &rotations, &mut world); }
            let m = p(7, &world);
            rotations[7] = rotations[7] * self.aim_local(7, &world, p(8, &world) - m, ne - m);
            for i in 7..9 { self.eval_joint(i, &rotations, &mut world); }
        }
        // Layer: secondary spring. The strap tip lags behind its rest position as the body moves and bobs.
        if n >= 17 {
            let rest = world[16].w_axis.truncate();
            let spring = self.strap.get_or_insert_with(|| Spring::new(rest, 90.0, 9.0));
            spring.step(rest, dt);
            let (root, lag) = (world[15].w_axis.truncate(), spring.pos);
            rotations[15] = rotations[15] * self.aim_local(15, &world, rest - root, lag - root);
            for i in 15..17 { self.eval_joint(i, &rotations, &mut world); }
        }
        // Layer: hair chains. Each tip is a damped spring lagging its rest position (plus a soft breeze); the chain root aims at it.
        if n > crate::character::HAIR_CHAINS[2].1 {
            if self.hair.is_empty() { self.hair = crate::character::HAIR_CHAINS.iter().map(|&(a, b)| (a, b, Spring::new(world[b].w_axis.truncate(), 38.0, 5.5))).collect(); }
            let t = self.time;
            for c in 0..self.hair.len() {
                let (a, b) = (self.hair[c].0, self.hair[c].1);
                let rest = world[b].w_axis.truncate();
                let breeze = Vec3::new((t * 1.3 + c as f32 * 2.1).sin() * 0.006, 0.0, (t * 0.9 + c as f32).sin() * 0.004);
                self.hair[c].2.step(rest + breeze, dt);
                let root = world[a].w_axis.truncate(); let lag = self.hair[c].2.pos;
                rotations[a] = rotations[a] * self.aim_local(a, &world, rest - root, lag - root);
                self.eval_joint(a, &rotations, &mut world); self.eval_joint(b, &rotations, &mut world);
            }
        }
        for i in 0..n { self.skin_matrices[i] = world[i] * self.joints[i].inverse_bind; }
        self.world = world;
    }

    /// Procedural walk: each foot follows a stance line that cancels the root's travel exactly (so it cannot skate) and a swing arc,
    /// and the leg follows with the joint-limited two-bone IK. Cadence, stride and crouch all come from the speed.
    fn gait_feet(&mut self, cyc: f32, rotations: &mut [Quat], world: &mut [Mat4]) {
        let foot_h = self.bind_world[11].w_axis.y;
        let (s, speed) = (GAIT_DUTY * cyc, self.speed_now);
        let lift = (0.07 + 0.015 * speed).min(0.16);
        for (i, (hip, knee, foot)) in [(9usize, 10usize, 11usize), (12, 13, 14)].into_iter().enumerate() {
            let p = |j: usize, w: &[Mat4]| w[j].w_axis.truncate();
            let (h, k, f) = (p(hip, world), p(knee, world), p(foot, world));
            let ground = if i == 0 { self.ground.0 } else { self.ground.1 };
            let ph = (self.phase / std::f32::consts::TAU + 0.5 * i as f32).fract();
            let (z, y) = if ph < GAIT_DUTY { (-s / 2.0 + s * ph / GAIT_DUTY, 0.0) } else {
                let u = (ph - GAIT_DUTY) / (1.0 - GAIT_DUTY);
                (s / 2.0 - s * (0.5 - 0.5 * (std::f32::consts::PI * u).cos()), lift * (std::f32::consts::PI * u).sin()) };
            let rest = Vec3::new(self.bind_world[foot].w_axis.x, foot_h + ground, 0.0);
            let goal = Vec3::new(rest.x, foot_h + ground + y, z);
            let mut target = rest + (goal - rest) * self.gait;
            let reach = (k - h).length() + (f - k).length();
            if h.distance(target) > reach * 0.995 { target = h + (target - h).normalize_or_zero() * reach * 0.995; }
            let (nk, nf) = two_bone_ik_limited(h, k, f, target, k + Vec3::new(0.0, 0.0, -0.6), KNEE_BEND);
            rotations[hip] = rotations[hip] * self.aim_local(hip, world, k - h, nk - h);
            for j in hip..=foot { self.eval_joint(j, rotations, world); }
            let k2 = p(knee, world);
            rotations[knee] = rotations[knee] * self.aim_local(knee, world, p(foot, world) - k2, nf - k2);
            for j in knee..=foot { self.eval_joint(j, rotations, world); }
            // Keep the sole level on the ground through stance and let it toe off in swing, so the foot never pitches with the shank.
            let level = if ph < GAIT_DUTY { 1.0 } else { 0.35 } * self.gait;
            let (_, pr, _) = world[knee].to_scale_rotation_translation();
            let flat = pr.inverse();
            rotations[foot] = Quat::IDENTITY.slerp(flat, level);
            self.eval_joint(foot, rotations, world);
        }
    }

    fn lock_feet(&mut self, dt: f32, rotations: &mut [Quat], world: &mut [Mat4]) {
        let foot_h = self.bind_world[11].w_axis.y;
        let pole_dir = Vec3::new(0.0, 0.0, -0.6);
        for (i, (hip, knee, foot)) in [(9usize, 10usize, 11usize), (12, 13, 14)].into_iter().enumerate() {
            let p = |j: usize, w: &[Mat4]| w[j].w_axis.truncate();
            let (h, k, f) = (p(hip, world), p(knee, world), p(foot, world));
            let ground = if i == 0 { self.ground.0 } else { self.ground.1 };
            let contact = f.y - foot_h - ground < 0.045;
            let step = dt / 0.05;
            self.plant_w[i] = (self.plant_w[i] + if contact { step } else { -step }).clamp(0.0, 1.0);
            if contact && self.plant[i].is_none() { self.plant[i] = Some(Vec3::new(f.x, foot_h + ground, f.z - self.travel)); }
            if !contact && self.plant_w[i] <= 0.0 { self.plant[i] = None; }
            let (Some(pl), true) = (self.plant[i], self.plant_w[i] > 0.0) else { continue };
            let w = self.plant_w[i];
            let (lx, lz) = (pl.x, pl.z + self.travel);
            let mut target = Vec3::new(f.x + (lx - f.x) * w, if contact { pl.y } else { f.y }, f.z + (lz - f.z) * w);
            let reach = (k - h).length() + (f - k).length();
            if h.distance(target) > reach * 0.995 {
                target = h + (target - h).normalize_or_zero() * reach * 0.995;
                self.plant[i] = Some(Vec3::new(target.x, pl.y, target.z - self.travel));
            }
            let (nk, nf) = two_bone_ik_limited(h, k, f, target, k + pole_dir, KNEE_BEND);
            rotations[hip] = rotations[hip] * self.aim_local(hip, world, k - h, nk - h);
            for j in hip..=foot { self.eval_joint(j, rotations, world); }
            let k2 = p(knee, world);
            rotations[knee] = rotations[knee] * self.aim_local(knee, world, p(foot, world) - k2, nf - k2);
            for j in knee..=foot { self.eval_joint(j, rotations, world); }
        }
    }

    fn eval_joint(&self, i: usize, rotations: &[Quat], world: &mut [Mat4]) {
        let joint = &self.joints[i];
        let mut local = joint.local_bind * Mat4::from_quat(rotations[i]);
        if i == 0 { if let Some((_, dy)) = &self.driven { local.w_axis.y += *dy; } local.w_axis.y += self.pelvis_drop; local.w_axis.y += (self.time * 2.5).sin() * 0.008 + self.phase.cos().abs() * self.stride * 0.018; }
        world[i] = joint.parent.map_or(local, |p| world[p] * local);
    }

    /// Local-space rotation for joint `j` turning world direction `from` onto `to`.
    fn aim_local(&self, j: usize, world: &[Mat4], from: Vec3, to: Vec3) -> Quat {
        if from.length_squared() < 1e-10 || to.length_squared() < 1e-10 || !to.is_finite() { return Quat::IDENTITY; }
        let arc = Quat::from_rotation_arc(from.normalize(), to.normalize());
        let (_, wr, _) = world[j].to_scale_rotation_translation();
        // World rotation W = parent·R, so R·(W⁻¹·arc·W) turns the joint's world frame by exactly `arc`.
        (wr.inverse() * arc * wr).normalize()
    }

    /// Start (or stop with `None`) an upper-body overlay clip with a timed cross-fade.
    pub fn play_overlay(&mut self, clip: Option<Clip>, fade: f32) { self.overlay.play(clip, fade); }
}

fn horizontal_len(d: Vec3) -> f32 { (d.x * d.x + d.z * d.z).sqrt() }

#[cfg(test)]
mod tests {
    /// Mean foot slide (m/s, in ground space) over frames where the foot is in contact, at `speed`.
    fn skate(speed: f32, lock: bool) -> (f32, f32) {
        let mut r = Rig::body(); r.foot_lock = lock;
        let (dt, mut travel) = (1.0 / 60.0, 0.0f32);
        let mut prev: [Option<Vec3>; 2] = [None; 2]; let (mut sum, mut n, mut worst_step) = (0.0f32, 0u32, 0.0f32);
        let mut knee_min = 9.0f32;
        for t in 0..360 {
            r.step(dt, speed, true, 0.0); travel += speed * dt;
            for (i, (foot, knee)) in [(11usize, 10usize), (14, 13)].into_iter().enumerate() {
                let f = r.world[foot].w_axis.truncate(); let g = Vec3::new(f.x, f.y, f.z - travel);
                let in_contact = f.y - r.bind_world[11].w_axis.y < 0.004;
                if t > 90 && in_contact { if let Some(pv) = prev[i] { let d = Vec3::new(g.x - pv.x, 0.0, g.z - pv.z).length() / dt; sum += d; n += 1; worst_step = worst_step.max(d); } }
                prev[i] = if in_contact { Some(g) } else { None };
                let (h, k) = (r.world[knee - 1].w_axis.truncate(), r.world[knee].w_axis.truncate());
                knee_min = knee_min.min(crate::rigging::bend_angle(h, k, f));
            }
        }
        println!("speed {speed} lock {lock}: mean skate {:.4} m/s worst {:.3} over {n} contact frames, min knee bend {:.3}", sum / n.max(1) as f32, worst_step, knee_min);
        (sum / n.max(1) as f32, knee_min)
    }
    #[test] fn dump_gait() { let mut r = Rig::body(); r.foot_lock = true; let mut tr = 0.0f32;
        for t in 0..120 { r.step(1.0/60.0, 1.5, true, 0.0); tr += 1.5/60.0; if t > 60 && t % 2 == 0 { let f = r.world[11].w_axis; println!("GAIT t{t} w {:.2} plant {} footL y {:.3} ground-z {:.3} hipY {:.3}", r.plant_w[0], r.plant[0].is_some(), f.y, f.z - tr, r.world[0].w_axis.y); } } }
    #[test] fn game_rig_foot_lock_cuts_skating() {
        for sp in [1.5f32, 3.0, 5.0] { let (a, _) = skate(sp, false); let (b, kb) = skate(sp, true);
            assert!(b < a * 0.5 || b < 0.02, "speed {sp}: locked {b} vs free {a}"); assert!(kb > -0.01, "knee hyperextended {kb}"); }
    }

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
        assert!(idle < 0.02 && walk > idle + 0.1 && run > walk + 0.05, "idle {idle} walk {walk} run {run}");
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
    #[test]
    fn look_at_turns_head_toward_target() {
        let mut r = Rig::humanoid(); r.look_target = Some(Vec3::new(-3.0, 1.6, -1.0));
        for _ in 0..60 { r.step(1.0 / 60.0, 0.0, true, 0.0); }
        let fwd = r.world[2].transform_vector3(-Vec3::Z);
        assert!(fwd.x < -0.4, "head turned left toward target: {fwd}");
        r.look_target = Some(Vec3::new(0.0, 1.6, 50.0)); // behind: clamped, not snapping round
        for _ in 0..60 { r.step(1.0 / 60.0, 0.0, true, 0.0); }
        assert!(r.world.iter().all(|m| m.is_finite()));
    }
    #[test]
    fn hand_ik_reaches_target_with_bent_elbow() {
        let mut r = Rig::humanoid(); let target = Vec3::new(0.45, 1.25, -0.25);
        r.hand_target = Some(target); r.step(1.0 / 60.0, 0.0, true, 0.0);
        let hand = r.world[8].w_axis.truncate();
        assert!((hand - target).length() < 0.02, "hand {hand} target {target}");
        let (s, e) = (r.world[6].w_axis.truncate(), r.world[7].w_axis.truncate());
        assert!(((e - s).length() - r.joints[7].local_bind.w_axis.truncate().length()).abs() < 1e-3, "upper arm keeps length");
    }
    #[test]
    fn strap_spring_trails_motion_and_settles() {
        let mut r = Rig::humanoid();
        for _ in 0..30 { r.step(1.0 / 60.0, 8.0, true, 0.0); }
        let rest_dir = (r.bind_world[16].w_axis - r.bind_world[15].w_axis).truncate().normalize();
        let mut idle = Rig::humanoid();
        for _ in 0..600 { idle.step(1.0 / 60.0, 0.0, true, 0.0); }
        let d = (idle.world[16].w_axis - idle.world[15].w_axis).truncate().normalize();
        assert!(d.dot(rest_dir) > 0.99, "settles to rest when idle");
        assert!(r.world.iter().all(|m| m.is_finite()));
    }
    #[test]
    fn overlay_clip_cross_fades_onto_arm() {
        let mut r = Rig::humanoid(); r.play_overlay(Some(Clip::wave()), 0.3);
        for _ in 0..40 { r.step(1.0 / 60.0, 0.0, true, 0.0); }
        let hand = r.world[8].w_axis.truncate();
        assert!(hand.y > r.bind_world[6].w_axis.y, "waving hand is raised above the shoulder");
    }
}
