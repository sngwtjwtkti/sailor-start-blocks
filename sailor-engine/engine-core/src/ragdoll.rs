//! Active-ragdoll core: PD (spring-damper) motors that drive joints toward an animated pose, with a strength dial from limp to fully active.
//! Self-contained joint math. It is not yet coupled to the Rapier rigid bodies of a character.

#[derive(Clone, Debug)]
pub struct PdJoint {
    pub angle: f32, pub vel: f32, pub target: f32, pub kp: f32, pub kd: f32, pub max_torque: f32, pub inertia: f32,
    pub min: f32, pub max: f32, pub gravity_torque: f32, pub passive_damping: f32,
}
impl PdJoint {
    pub fn critical_kd(kp: f32, inertia: f32) -> f32 { 2.0 * (kp * inertia).sqrt() }
    pub fn new(kp: f32, inertia: f32) -> Self {
        Self { angle: 0.0, vel: 0.0, target: 0.0, kp, kd: Self::critical_kd(kp, inertia), max_torque: f32::INFINITY, inertia, min: -3.0, max: 3.0, gravity_torque: 0.0, passive_damping: 0.3 }
    }
}

#[derive(Clone, Debug)]
pub struct Ragdoll { pub joints: Vec<PdJoint>, /// 1.0 = fully driven by the animation pose, 0.0 = limp.
    pub strength: f32 }
impl Ragdoll {
    pub fn new(joints: Vec<PdJoint>) -> Self { Self { joints, strength: 1.0 } }
    pub fn apply_impulse(&mut self, joint: usize, angular_impulse: f32) { let j = &mut self.joints[joint]; j.vel += angular_impulse / j.inertia; }
    pub fn pose(&self) -> Vec<f32> { self.joints.iter().map(|j| j.angle).collect() }
    pub fn set_targets(&mut self, t: &[f32]) { for (j, v) in self.joints.iter_mut().zip(t) { j.target = *v; } }
    pub fn settled(&self, eps: f32) -> bool { self.joints.iter().all(|j| (j.target - j.angle).abs() < eps && j.vel.abs() < eps) }
    /// Semi-implicit integration with automatic substeps, so any stiffness stays stable.
    pub fn step(&mut self, dt: f32) {
        let h_max = self.joints.iter().map(|j| 0.4 * (j.inertia / j.kp.max(1e-6)).sqrt().min(j.inertia / j.kd.max(1e-6))).fold(f32::INFINITY, f32::min).max(1e-5);
        let n = (dt / h_max).ceil().max(1.0) as u32; let h = dt / n as f32;
        for _ in 0..n {
            let s = self.strength.clamp(0.0, 1.0);
            for j in &mut self.joints {
                let drive = (s * (j.kp * (j.target - j.angle) - j.kd * j.vel)).clamp(-j.max_torque, j.max_torque);
                let tau = drive + j.gravity_torque - (1.0 - s) * j.passive_damping * j.vel;
                j.vel += tau / j.inertia * h; j.angle += j.vel * h;
                if j.angle < j.min { j.angle = j.min; j.vel = j.vel.max(0.0); } else if j.angle > j.max { j.angle = j.max; j.vel = j.vel.min(0.0); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn arm() -> Ragdoll { let mut j = PdJoint::new(200.0, 1.0); j.target = 0.5; j.angle = 0.5; Ragdoll::new(vec![j]) }
    #[test]
    fn a_hit_knocks_the_joint_away_and_it_recovers_without_overshoot() {
        let mut r = arm(); r.apply_impulse(0, 4.0);
        let mut peak = 0.0f32; let mut settled_at = None;
        for i in 0..120 { r.step(1.0 / 60.0); peak = peak.max(r.joints[0].angle - 0.5); if settled_at.is_none() && r.settled(0.01) { settled_at = Some(i); } }
        assert!(peak > 0.05, "visibly displaced: {peak}"); assert!(settled_at.is_some_and(|i| i < 90), "recovers within 1.5 s: {settled_at:?}");
        let mut r = arm(); r.apply_impulse(0, 4.0); let mut crossed = 0; let mut prev = r.joints[0].angle - 0.5;
        for _ in 0..240 { r.step(1.0 / 60.0); let d = r.joints[0].angle - 0.5; if d * prev < -1e-6 { crossed += 1; } prev = d; }
        assert!(crossed <= 1, "critically damped: no oscillation, crossed {crossed} times");
    }
    #[test]
    fn limp_joint_ignores_the_pose_and_sags_under_gravity() {
        let mut r = arm(); r.strength = 0.0; r.joints[0].gravity_torque = -3.0;
        for _ in 0..120 { r.step(1.0 / 60.0); } assert!(r.joints[0].angle < 0.0 && !r.settled(0.05), "{}", r.joints[0].angle);
        r.strength = 1.0; for _ in 0..180 { r.step(1.0 / 60.0); } assert!((r.joints[0].angle - 0.5).abs() < 0.03 + 3.0 / 200.0, "recovers when strength returns: {}", r.joints[0].angle);
    }
    #[test]
    fn torque_limit_makes_recovery_slower() {
        let time = |max: f32| { let mut r = arm(); r.joints[0].max_torque = max; r.joints[0].angle = -1.0; for i in 0..600 { r.step(1.0 / 60.0); if r.joints[0].angle > 0.35 { return i; } } 600 };
        let (a, b) = (time(20.0), time(f32::INFINITY)); assert!(a > b, "limited {a} vs free {b}");
    }
    #[test]
    fn extreme_stiffness_stays_finite_and_converges() {
        let mut j = PdJoint::new(1.0e6, 0.5); j.target = 1.0; let mut r = Ragdoll::new(vec![j]);
        for _ in 0..60 { r.step(1.0 / 60.0); assert!(r.joints[0].angle.is_finite()); } assert!((r.joints[0].angle - 1.0).abs() < 1e-2);
    }
    #[test]
    fn joint_limits_hold_under_a_huge_impulse() {
        let mut r = arm(); r.joints[0].min = -0.2; r.joints[0].max = 1.0; r.apply_impulse(0, 1000.0);
        for _ in 0..30 { r.step(1.0 / 60.0); assert!(r.joints[0].angle <= 1.0 + 1e-6); }
    }
}
