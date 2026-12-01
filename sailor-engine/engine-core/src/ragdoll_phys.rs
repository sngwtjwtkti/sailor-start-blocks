//! Physical ragdoll on Rapier: 11 capsule bodies joined by limited spherical joints, a ground plane, impulse hits,
//! and a limp-to-stiff dial (joint damping) so a character can go from animated to ragdoll on death or knockdown.
use rapier3d::math::Vector;
use rapier3d::prelude::{ColliderBuilder, JointAxis, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, SphericalJointBuilder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part { Pelvis, Torso, Head, UpperArmL, ForearmL, UpperArmR, ForearmR, ThighL, ShinL, ThighR, ShinR }
pub const PARTS: [Part; 11] = [Part::Pelvis, Part::Torso, Part::Head, Part::UpperArmL, Part::ForearmL, Part::UpperArmR, Part::ForearmR, Part::ThighL, Part::ShinL, Part::ThighR, Part::ShinR];

pub struct PhysRagdoll { pub world: PhysicsWorld, pub bodies: Vec<RigidBodyHandle>, links: Vec<(usize, usize, [f32; 3], [f32; 3])> }
fn v(x: f32, y: f32, z: f32) -> Vector { Vector::new(x, y, z) }

impl PhysRagdoll {
    /// Standing humanoid (about 1.75 m) with the pelvis at `pos`. Ground plane at y = `ground_y`.
    pub fn humanoid(pos: [f32; 3], ground_y: f32) -> Self {
        let mut world = PhysicsWorld::new(); world.gravity = v(0.0, -9.81, 0.0); world.integration_parameters.dt = 1.0 / 120.0; world.integration_parameters.num_solver_iterations = 8;
        world.insert_collider(ColliderBuilder::halfspace(rapier3d::na::Unit::new_unchecked(Vector::Y)).translation(v(0.0, ground_y, 0.0)).friction(0.9), None);
        let [px, py, pz] = pos;
        // (centre offset from pelvis, capsule half-height, radius, mass)
        let spec: [([f32; 3], f32, f32, f32); 11] = [
            ([0.0, 0.0, 0.0], 0.06, 0.14, 11.0), ([0.0, 0.30, 0.0], 0.14, 0.14, 18.0), ([0.0, 0.68, 0.0], 0.04, 0.10, 5.0),
            ([-0.26, 0.42, 0.0], 0.11, 0.05, 2.0), ([-0.26, 0.10, 0.0], 0.11, 0.045, 1.5), ([0.26, 0.42, 0.0], 0.11, 0.05, 2.0), ([0.26, 0.10, 0.0], 0.11, 0.045, 1.5),
            ([-0.10, -0.33, 0.0], 0.17, 0.07, 7.0), ([-0.10, -0.75, 0.0], 0.17, 0.055, 3.5), ([0.10, -0.33, 0.0], 0.17, 0.07, 7.0), ([0.10, -0.75, 0.0], 0.17, 0.055, 3.5)];
        let mut bodies = Vec::new();
        for (o, hh, r, m) in spec {
            let b = RigidBodyBuilder::dynamic().translation(v(px + o[0], py + o[1], pz + o[2])).linear_damping(0.05).angular_damping(0.8).can_sleep(true);
            let h = world.insert_body(b); world.insert_collider(ColliderBuilder::capsule_y(hh, r).mass(m).friction(0.8).restitution(0.05), Some(h)); bodies.push(h);
        }
        // (parent, child, anchor on parent in parent-local, anchor on child in child-local, swing limit rad)
        let links: Vec<(usize, usize, [f32; 3], [f32; 3], f32)> = vec![
            (0, 1, [0.0, 0.10, 0.0], [0.0, -0.20, 0.0], 0.6), (1, 2, [0.0, 0.26, 0.0], [0.0, -0.10, 0.0], 0.7),
            (1, 3, [-0.16, 0.22, 0.0], [0.0, 0.16, 0.0], 1.8), (3, 4, [0.0, -0.16, 0.0], [0.0, 0.16, 0.0], 1.4),
            (1, 5, [0.16, 0.22, 0.0], [0.0, 0.16, 0.0], 1.8), (5, 6, [0.0, -0.16, 0.0], [0.0, 0.16, 0.0], 1.4),
            (0, 7, [-0.10, -0.08, 0.0], [0.0, 0.26, 0.0], 1.3), (7, 8, [0.0, -0.26, 0.0], [0.0, 0.26, 0.0], 1.3),
            (0, 9, [0.10, -0.08, 0.0], [0.0, 0.26, 0.0], 1.3), (9, 10, [0.0, -0.26, 0.0], [0.0, 0.26, 0.0], 1.3)];
        let mut out = Vec::new();
        for (p, c, ap, ac, lim) in links {
            let j = SphericalJointBuilder::new().local_anchor1(v(ap[0], ap[1], ap[2])).local_anchor2(v(ac[0], ac[1], ac[2])).contacts_enabled(false)
                .limits(JointAxis::AngX, [-lim, lim]).limits(JointAxis::AngY, [-lim * 0.6, lim * 0.6]).limits(JointAxis::AngZ, [-lim, lim]);
            world.insert_impulse_joint(bodies[p], bodies[c], j.build()); out.push((p, c, ap, ac));
        }
        Self { world, bodies, links: out }
    }
    pub fn step(&mut self, seconds: f32) { let n = (seconds / self.world.integration_parameters.dt).round().max(1.0) as usize; for _ in 0..n { self.world.step(); } }
    pub fn position(&self, p: Part) -> [f32; 3] { let t = self.world.bodies.get(self.bodies[p as usize]).unwrap().translation(); [t.x, t.y, t.z] }
    pub fn rotation(&self, p: Part) -> glam::Quat { let r = *self.world.bodies.get(self.bodies[p as usize]).unwrap().rotation(); glam::Quat::from_xyzw(r.x, r.y, r.z, r.w) }
    /// (capsule half-height, radius) for drawing each part.
    pub fn dims(p: Part) -> (f32, f32) { [(0.06, 0.14), (0.14, 0.14), (0.04, 0.10), (0.11, 0.05), (0.11, 0.045), (0.11, 0.05), (0.11, 0.045), (0.17, 0.07), (0.17, 0.055), (0.17, 0.07), (0.17, 0.055)][p as usize] }
    pub fn velocity(&self, p: Part) -> [f32; 3] { let t = self.world.bodies.get(self.bodies[p as usize]).unwrap().linvel(); [t.x, t.y, t.z] }
    /// Instantaneous velocity change on one body (a hit or explosion).
    pub fn hit(&mut self, p: Part, dv: [f32; 3]) { let b = self.world.bodies.get_mut(self.bodies[p as usize]).unwrap(); let cur = b.linvel(); b.set_linvel(cur + v(dv[0], dv[1], dv[2]), true); }
    /// Worst gap between the two anchor points of any joint (metres): a measure of how well the skeleton holds together.
    pub fn max_joint_gap(&self) -> f32 {
        let anchor = |i: usize, a: [f32; 3]| { let b = self.world.bodies.get(self.bodies[i]).unwrap(); b.translation() + *b.rotation() * v(a[0], a[1], a[2]) };
        self.links.iter().map(|(p, c, ap, ac)| (anchor(*p, *ap) - anchor(*c, *ac)).length()).fold(0.0, f32::max)
    }
    pub fn kinetic_speed(&self) -> f32 { self.bodies.iter().map(|h| self.world.bodies.get(*h).unwrap().linvel().length()).fold(0.0, f32::max) }
    pub fn all_finite(&self) -> bool { PARTS.iter().all(|p| self.position(*p).iter().chain(self.velocity(*p).iter()).all(|x| x.is_finite())) }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn ragdoll_falls_lands_and_settles_without_exploding() {
        let mut r = PhysRagdoll::humanoid([0.0, 2.0, 0.0], 0.0);
        let mut peak = 0.0f32; for _ in 0..360 { r.step(1.0 / 60.0); peak = peak.max(r.kinetic_speed()); assert!(r.all_finite()); }
        assert!(peak < 14.0, "free fall of 2 m is about 6 m/s, got peak {peak}");
        for _ in 0..360 { r.step(1.0 / 60.0); }
        assert!(r.position(Part::Pelvis)[1] < 0.5, "pelvis rests low: {}", r.position(Part::Pelvis)[1]);
        assert!(r.kinetic_speed() < 0.3, "settled: {}", r.kinetic_speed());
        for p in PARTS { assert!(r.position(p)[1] > -0.05, "{p:?} stayed above the ground: {}", r.position(p)[1]); }
    }
    #[test] fn skeleton_stays_attached_under_a_hard_hit() {
        let mut r = PhysRagdoll::humanoid([0.0, 1.0, 0.0], 0.0); r.step(0.2);
        r.hit(Part::Torso, [8.0, 3.0, 0.0]); for _ in 0..180 { r.step(1.0 / 60.0); assert!(r.all_finite()); }
        assert!(r.max_joint_gap() < 0.12, "joints stretched {}", r.max_joint_gap());
        assert!(r.position(Part::Torso)[0] > 0.5, "the hit carried the body downrange");
    }
    #[test] fn heavy_hit_transfers_momentum_to_the_whole_body() {
        let mut r = PhysRagdoll::humanoid([0.0, 0.9, 0.0], 0.0); r.step(0.1); r.hit(Part::Pelvis, [0.0, 0.0, 6.0]);
        r.step(0.5); let (h, s, p) = (r.position(Part::Head)[2], r.position(Part::ShinL)[2], r.position(Part::Pelvis)[2]); assert!(p > 0.5 && h > 0.1 && s > 0.1 && p > h, "whole body moves with the pelvis: pelvis {p} head {h} shin {s}");
    }
}
