//! Rig conditioning: reads any compiled Phase 5 control rig and discovers what it can do —
//! root, legs (IK limbs with foot roll), arms, spines, tails, wings — plus body scale, ground
//! height and per-joint masses. The synthesizer only ever drives these discovered controls,
//! so one motion program animates bipeds, quadrupeds, dragons, mechs and serpents without retargeting.
use crate::rig::metarig::{ControlRig, OpKind};
use glam::{Quat, Vec3};

#[derive(Debug, Clone)]
pub struct Leg { pub chain: Vec<usize>, pub ikfk: usize, pub tgt: usize, pub fk: Vec<usize>, pub hip_parent: Option<usize>, pub len: f32, pub ankle: Vec3, pub side: f32, pub front: bool }
#[derive(Debug, Clone)]
pub struct Arm { pub chain: Vec<usize>, pub ikfk: usize, pub swing: usize, pub sign: f32, pub side: f32 }
#[derive(Debug, Clone)]
pub struct SplineCtl { pub chain: Vec<usize>, pub tip: usize, pub wave: Option<usize>, pub reach: f32 }
#[derive(Debug, Clone)]
pub struct Wing { pub fold: usize, pub flap: usize, pub sign: f32 }

#[derive(Debug, Clone)]
pub struct RigMap {
    pub root: usize, pub root_ch: usize, pub legs: Vec<Leg>, pub arms: Vec<Arm>, pub spines: Vec<SplineCtl>, pub tails: Vec<SplineCtl>, pub wings: Vec<Wing>,
    /// Characteristic length: mean leg length, or a sixth of the body for limbless forms.
    pub scale: f32, pub ground: f32, pub mass: Vec<f32>, pub half_width: f32, pub look: Option<usize>,
}

impl RigMap {
    pub fn analyze(rig: &ControlRig) -> Result<Self, String> {
        let sk = &rig.sk;
        let (mut root, mut root_ch) = (None, 0);
        let (mut legs, mut arms, mut spines, mut tails, mut wings, mut look) = (vec![], vec![], vec![], vec![], vec![], None);
        let rest = rig.forward(&rig.defaults);
        for o in &rig.ops { match &o.kind {
            OpKind::Root { j, ch, .. } => { root = Some(*j); root_ch = *ch; }
            OpKind::Limb { chain, fk, ikfk, tgt, roll, .. } => {
                let (a, m, e) = (sk.joints[chain[0]].head, sk.joints[chain[1]].head, sk.joints[chain[2]].head);
                if roll.is_some() {
                    legs.push(Leg { chain: chain.clone(), ikfk: *ikfk, tgt: *tgt, fk: fk.clone(), hip_parent: sk.joints[chain[0]].parent, len: (m - a).length() + (e - m).length(), ankle: e, side: a.x.signum(), front: false });
                } else {
                    // Which way does +rx swing the hand? Measured on the rig, not assumed.
                    let mut v = rig.defaults.clone(); v[fk[0]] = 0.3; let p = rig.forward(&v);
                    let end = *chain.last().unwrap(); let dz = rig.head(&p, end).z - rig.head(&rest, end).z;
                    arms.push(Arm { chain: chain.clone(), ikfk: *ikfk, swing: fk[0], sign: if dz < 0.0 { 1.0 } else { -1.0 }, side: a.x.signum() });
                }
            }
            OpKind::Spline { chain, tip, wave, reach, .. } => { let c = SplineCtl { chain: chain.clone(), tip: *tip, wave: *wave, reach: *reach }; if wave.is_some() { tails.push(c) } else { spines.push(c) } }
            OpKind::Wing { chain, fk, fold } => {
                // Flap axis: whichever local axis lifts the wing tip most.
                let tipj = *chain.last().unwrap(); let y0 = rig.tip(&rest, tipj).y;
                let mut best = (0usize, 0.0f32);
                for ax in 0..3 { let mut v = rig.defaults.clone(); v[fk[0] + ax] = 0.3; let dy = rig.tip(&rig.forward(&v), tipj).y - y0; if dy.abs() > best.1.abs() { best = (ax, dy); } }
                wings.push(Wing { fold: *fold, flap: fk[0] + best.0, sign: if best.1 >= 0.0 { 1.0 } else { -1.0 } });
            }
            OpKind::Look { tgt, .. } if look.is_none() => look = Some(*tgt),
            _ => {}
        } }
        let root = root.ok_or("rig has no root control")?;
        let mut ground = f32::MAX; let mut hw = 0.0f32;
        for j in &sk.joints { ground = ground.min(j.head.y.min(j.tail.y) - 0.0); hw = hw.max(j.head.x.abs() + j.radius).max(j.tail.x.abs() + j.radius); }
        if !legs.is_empty() {
            let zc = legs.iter().map(|l| l.ankle.z).sum::<f32>() / legs.len() as f32;
            for l in &mut legs { l.front = l.ankle.z < zc - 1e-3; }
        }
        if legs.is_empty() { hw = sk.joints.iter().map(|j| j.radius).fold(0.0, f32::max) * 1.2; }
        let scale = if legs.is_empty() {
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)); for j in &sk.joints { lo = lo.min(j.head); hi = hi.max(j.head); }
            ((hi - lo).max_element() / 6.0).max(0.1)
        } else { legs.iter().map(|l| l.len).sum::<f32>() / legs.len() as f32 };
        let mass = sk.joints.iter().map(|j| { if j.role != crate::articulate::skeleton::Role::Body { return 0.0; } let l = (j.tail - j.head).length().max(j.radius); j.radius * j.radius * l }).collect();
        let _ = Quat::IDENTITY;
        Ok(RigMap { root, root_ch, legs, arms, spines, tails, wings, scale, ground, mass, half_width: hw, look })
    }

    /// Gait phase offsets for the discovered legs (cycle fraction per leg).
    pub fn offsets(&self, gait: super::action::Gait) -> Vec<f32> {
        use super::action::Gait::*;
        let n = self.legs.len();
        if n == 2 { return self.legs.iter().map(|l| if l.side < 0.0 { 0.0 } else { 0.5 }).collect(); }
        if n == 4 {
            return self.legs.iter().map(|l| {
                let left = l.side < 0.0;
                match (gait, left, l.front) {
                    (Walk, true, false) => 0.0, (Walk, true, true) => 0.25, (Walk, false, false) => 0.5, (Walk, false, true) => 0.75,
                    (Gallop, true, false) => 0.0, (Gallop, false, false) => 0.1, (Gallop, true, true) => 0.5, (Gallop, false, true) => 0.6,
                    // Trot / run: diagonal pairs.
                    (_, true, false) | (_, false, true) => 0.0, _ => 0.5,
                }
            }).collect();
        }
        // Any other count: alternating tripod-style waves.
        (0..n).map(|i| if i % 2 == 0 { 0.0 } else { 0.5 } + (i / 2) as f32 * 0.5 / n.max(1) as f32).collect()
    }
}
