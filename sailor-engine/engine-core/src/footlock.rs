//! Runtime foot locking. Crossfades and motion-matching jumps blend two poses whose feet were not travelling together,
//! so a planted foot slides. This plants each foot where it first touches the ground, keeps it there in world space while
//! the root travels, and re-solves the leg with the joint-limited IK. It eases out over `ramp` seconds when the foot lifts.
use crate::animctl::Pose;
use crate::mocap::*;
use crate::motion_qa::contact_thr;
use glam::Vec3;

pub struct FootLock {
    skel: Skel, thr: f32, foot_h: f32, travel: Vec3,
    plant: [Option<Vec3>; 2], w: [f32; 2],
    /// Seconds to ease the lock in and out.
    pub ramp: f32,
    /// Ticks on which a leg was actually re-solved (for diagnostics and tests).
    pub corrections: u32,
}

impl FootLock {
    pub fn new(skel: Skel, p: &Proportions) -> Self {
        Self { skel, thr: contact_thr(p), foot_h: p.foot_h, travel: Vec3::ZERO, plant: [None; 2], w: [0.0; 2], ramp: 0.05, corrections: 0 }
    }
    /// Correct `pose` in place. `root_delta` is the root motion the character moves by this tick (world units).
    pub fn apply(&mut self, pose: &mut Pose, root_delta: Vec3, dt: f32) {
        if pose.len() != self.skel.len() || !root_delta.is_finite() { return; }
        self.travel += Vec3::new(root_delta.x, 0.0, root_delta.z);
        let mut frame = Frame { root: pose[0].t, rots: pose.iter().map(|b| b.r).collect() };
        let k = fk(&self.skel, &frame);
        for (i, (thigh, foot)) in [(L_THIGH, L_FOOT), (R_THIGH, R_FOOT)].into_iter().enumerate() {
            let p = k.pos[foot]; let contact = p.y - self.foot_h < self.thr;
            let step = dt.max(0.0) / self.ramp.max(1e-3);
            self.w[i] = (self.w[i] + if contact { step } else { -step }).clamp(0.0, 1.0);
            if contact && self.plant[i].is_none() { self.plant[i] = Some(Vec3::new(p.x + self.travel.x, self.foot_h, p.z + self.travel.z)); }
            if !contact && self.w[i] <= 0.0 { self.plant[i] = None; }
            let Some(pl) = self.plant[i] else { continue };
            if self.w[i] <= 0.0 { continue; }
            let (lx, lz) = (pl.x - self.travel.x, pl.z - self.travel.z); let w = self.w[i];
            let target = Vec3::new(p.x + (lx - p.x) * w, if contact { self.foot_h } else { p.y }, p.z + (lz - p.z) * w);
            let (hip, knee) = (k.pos[thigh], k.pos[thigh + 1]);
            let reach = (knee - hip).length() + (p - knee).length();
            // The root outran the leg: drag the plant along at full stretch instead of letting go, so the foot slides as little as it must and never snaps.
            let target = if hip.distance(target) > reach * 0.995 {
                let t = hip + (target - hip).normalize_or_zero() * reach * 0.995;
                self.plant[i] = Some(Vec3::new(t.x + self.travel.x, self.foot_h, t.z + self.travel.z)); t
            } else { target };
            solve_leg(&self.skel, &mut frame, thigh, target, None);
            self.corrections += 1;
        }
        for (b, r) in pose.iter_mut().zip(&frame.rots) { b.r = *r; }
    }
}
