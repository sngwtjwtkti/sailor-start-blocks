//! Automatic motion repair: foot locking, ground lift, pop removal, loop closing, and retargeting between proportions.
use crate::mocap::*;
use crate::motion_qa::contact_thr;
use glam::{Quat, Vec3};

fn runs(flags: &[bool], min_len: usize) -> Vec<(usize, usize)> {
    let (mut v, mut i) = (vec![], 0);
    while i < flags.len() { if flags[i] { let a = i; while i < flags.len() && flags[i] { i += 1; } if i - a >= min_len { v.push((a, i - 1)); } } else { i += 1; } }
    v
}

/// Plant each foot while it is on the ground: pin it to the mean contact position and re-solve the leg, blending in and out over `ramp` frames.
pub fn lock_feet(s: &Skel, p: &Proportions, m: &mut Motion, ramp: usize) {
    let thr = contact_thr(p);
    for (thigh, foot) in [(L_THIGH, L_FOOT), (R_THIGH, R_FOOT)] {
        let pos: Vec<Vec3> = m.frames.iter().map(|f| fk(s, f).pos[foot]).collect();
        let flags: Vec<bool> = pos.iter().map(|q| q.y - p.foot_h < thr).collect();
        for (a, b) in runs(&flags, 3) {
            let n = (b - a + 1) as f32; let mean = pos[a..=b].iter().fold(Vec3::ZERO, |acc, q| acc + *q) / n;
            let plant = Vec3::new(mean.x, p.foot_h, mean.z);
            let (lo, hi) = (a.saturating_sub(ramp), (b + ramp).min(m.frames.len() - 1));
            for i in lo..=hi {
                let d = if i < a { a - i } else if i > b { i - b } else { 0 };
                let w = 1.0 - d as f32 / (ramp as f32 + 1.0);
                let cur = fk(s, &m.frames[i]).pos[foot];
                // Inside the contact the foot is pinned fully; in the ramp only the horizontal position eases, so the foot stays airborne until it lands.
                let target = if d == 0 { plant } else { Vec3::new(cur.x + (plant.x - cur.x) * w, cur.y, cur.z + (plant.z - cur.z) * w) };
                solve_leg(s, &mut m.frames[i], thigh, target, None);
            }
        }
    }
}

/// Raise the root just enough that neither foot goes under the ground (windowed max, then smoothed so it never pops).
pub fn lift_root(s: &Skel, p: &Proportions, m: &mut Motion) {
    let n = m.frames.len();
    let need: Vec<f32> = m.frames.iter().map(|f| { let k = fk(s, f); (p.foot_h - k.pos[L_FOOT].y.min(k.pos[R_FOOT].y)).max(0.0) }).collect();
    let mx: Vec<f32> = (0..n).map(|i| need[i.saturating_sub(2)..(i + 3).min(n)].iter().cloned().fold(0.0, f32::max)).collect();
    for i in 0..n { let (a, b) = (i.saturating_sub(2), (i + 3).min(n)); let sm = mx[a..b].iter().sum::<f32>() / (b - a) as f32; m.frames[i].root.y += sm.max(need[i]); }
}

/// Replace single-frame outliers in the root path and every joint rotation with the interpolated neighbours. Returns how many were repaired.
pub fn despike(s: &Skel, p: &Proportions, m: &mut Motion) -> usize {
    let mut fixed = 0; let h = p.hip_height();
    for i in 1..m.frames.len().saturating_sub(1) {
        let (a, c) = (m.frames[i - 1].clone(), m.frames[i + 1].clone());
        // An outlier is far from BOTH neighbours while the neighbours agree with each other; this never drags good frames toward a bad one.
        let t = 0.1 * h;
        if (m.frames[i].root - a.root).length() > t && (m.frames[i].root - c.root).length() > t && (a.root - c.root).length() < t { m.frames[i].root = (a.root + c.root) * 0.5; fixed += 1; }
        for j in 0..s.len() {
            let q = m.frames[i].rots[j];
            if q.angle_between(a.rots[j]) > 0.35 && q.angle_between(c.rots[j]) > 0.35 && a.rots[j].angle_between(c.rots[j]) < 0.35 { m.frames[i].rots[j] = a.rots[j].slerp(c.rots[j], 0.5); fixed += 1; }
        }
    }
    fixed
}

/// Make the last `n` frames ease into the first pose so the clip loops without a visible pop (forward travel is left alone).
pub fn close_loop(m: &mut Motion, n: usize) {
    let len = m.frames.len(); if len < n + 2 { return; }
    let first = m.frames[0].clone();
    for i in 0..n {
        let u = (i + 1) as f32 / n as f32; let w = u * u * (3.0 - 2.0 * u); let f = &mut m.frames[len - n + i];
        f.root.y += (first.root.y - f.root.y) * w; f.root.x += (first.root.x - f.root.x) * w;
        for j in 0..f.rots.len() { f.rots[j] = f.rots[j].slerp(first.rots[j], w).normalize(); }
    }
}

/// Copy a clip onto a character with different proportions: rotations transfer 1:1, root travel scales with leg length,
/// then the ground and the feet are repaired so contacts survive the change in size.
pub fn retarget(src_p: &Proportions, dst_s: &Skel, dst_p: &Proportions, m: &Motion) -> Motion {
    let sc = dst_p.leg() / src_p.leg();
    let frames = m.frames.iter().map(|f| Frame { root: Vec3::new(f.root.x * sc, dst_p.foot_h + (f.root.y - src_p.foot_h) * sc, f.root.z * sc), rots: f.rots.clone() }).collect();
    let mut out = Motion { fps: m.fps, frames };
    lift_root(dst_s, dst_p, &mut out); lock_feet(dst_s, dst_p, &mut out, 3);
    out
}

#[allow(dead_code)] fn _unused(_: Quat) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion_qa::analyze;
    fn setup() -> (Proportions, Skel) { let p = Proportions::default(); (p, Skel::humanoid(&p)) }
    #[test]
    fn a_clean_walk_passes_the_judge() {
        let (p, s) = setup(); let r = analyze(&s, &p, &gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0), true);
        assert!(r.pass(), "{:?}", r.checks.iter().filter(|c| !c.1).collect::<Vec<_>>()); assert!(r.contact_frames > 20);
    }
    #[test]
    fn skating_is_detected_then_fixed_without_touching_the_root() {
        let (p, s) = setup(); let mut m = gen_walk(&s, &p, 2.0, 30.0, 1.0, 0.75);
        let before = analyze(&s, &p, &m, true); assert!(before.skate > 0.05 && !before.pass(), "{before:?}");
        let roots: Vec<Vec3> = m.frames.iter().map(|f| f.root).collect();
        lock_feet(&s, &p, &mut m, 3);
        let after = analyze(&s, &p, &m, true);
        assert!(after.skate < 0.02, "skate {} -> {}", before.skate, after.skate);
        assert!(after.penetration < 0.01 && after.pop < 0.1, "{after:?}");
        assert!(m.frames.iter().zip(&roots).all(|(f, r)| f.root == *r));
    }
    #[test]
    fn single_frame_pops_are_found_and_removed() {
        let (p, s) = setup(); let mut m = gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0);
        m.frames[20].root.y += 0.4; m.frames[35].rots[L_KNEE] = Quat::from_rotation_x(2.0) * m.frames[35].rots[L_KNEE];
        assert!(analyze(&s, &p, &m, true).pop > 0.1);
        let n = despike(&s, &p, &mut m); assert!(n >= 2, "{n}");
        assert!(analyze(&s, &p, &m, true).pop < 0.1);
    }
    #[test]
    fn a_bad_loop_seam_is_closed() {
        let (p, s) = setup(); let mut m = gen_walk(&s, &p, 1.75, 30.0, 1.0, 1.0);
        let before = analyze(&s, &p, &m, true).seam; assert!(before > 2.0, "{before}");
        close_loop(&mut m, 8);
        let after = analyze(&s, &p, &m, true).seam; assert!(after < 1.0, "{before} -> {after}");
    }
    #[test]
    fn ground_penetration_is_lifted_out() {
        let (p, s) = setup(); let mut m = gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0);
        for f in &mut m.frames { f.root.y -= 0.05; }
        assert!(analyze(&s, &p, &m, true).penetration > 0.01);
        lift_root(&s, &p, &mut m); assert!(analyze(&s, &p, &m, true).penetration < 0.01);
    }
    #[test]
    fn retargeting_to_short_legs_keeps_feet_planted_and_scales_the_stride() {
        let (p, s) = setup();
        let dp = Proportions { thigh: 0.27, shin: 0.27, foot_h: 0.04, ..p }; let ds = Skel::humanoid(&dp);
        let src = gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0); let out = retarget(&p, &ds, &dp, &src);
        let r = analyze(&ds, &dp, &out, true);
        assert!(r.skate < 0.02 && r.penetration < 0.01 * dp.hip_height(), "{r:?}");
        let travel = |m: &Motion| m.frames.last().unwrap().root.z - m.frames[0].root.z;
        assert!((travel(&out) / travel(&src) - 0.6).abs() < 0.01, "stride follows leg length");
    }
}
