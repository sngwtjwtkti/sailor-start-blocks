//! Forward and backward evaluation of a compiled control rig. Forward: channel values → local
//! joint rotations/translations (+ face weights), solvers run in the program's topological order.
//! Backward: a target pose (mocap, generated motion) → channel values. Every solver layers FK
//! offset channels on top, so backward sets the solver's own controls (IK target/pole, spline tip)
//! and solves the offsets joint by joint against an already-matched parent: round trips are exact.
use super::metarig::{ControlRig, OpKind};
use super::solve::{arc, clamp_rotation_to_dofs, fabrik, twist, two_bone, Spline, Spring};
use crate::articulate::deform::Xf;
use crate::canon::graph::JointKind;
use glam::{EulerRot, Quat, Vec3};

#[derive(Debug, Clone, PartialEq)]
pub struct Pose { pub rot: Vec<Quat>, pub trans: Vec<Vec3>, pub face: Vec<f32> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BakeMode { Fk, Ik }

const ID: Xf = Xf { r: Quat::IDENTITY, t: Vec3::ZERO };

fn euler(v: &[f32], b: usize) -> Quat { Quat::from_euler(EulerRot::XYZ, v[b], v[b + 1], v[b + 2]) }
fn set_euler(v: &mut [f32], b: usize, q: Quat) { let (x, y, z) = q.to_euler(EulerRot::XYZ); v[b] = x; v[b + 1] = y; v[b + 2] = z; }
fn v3(v: &[f32], b: usize) -> Vec3 { Vec3::new(v[b], v[b + 1], v[b + 2]) }
fn set3(v: &mut [f32], b: usize, p: Vec3) { v[b] = p.x; v[b + 1] = p.y; v[b + 2] = p.z; }
fn inv_point(x: &Xf, p: Vec3) -> Vec3 { x.r.inverse() * (p - x.t) }

impl ControlRig {
    pub fn rest(&self) -> Pose { let n = self.sk.joints.len(); Pose { rot: vec![Quat::IDENTITY; n], trans: vec![Vec3::ZERO; n], face: vec![0.0; self.face_channels.len()] } }

    pub fn world_of(&self, p: &Pose, i: usize) -> Xf {
        let mut chain = vec![i]; while let Some(q) = self.sk.joints[*chain.last().unwrap()].parent { chain.push(q); }
        let mut x = ID;
        for (k, &j) in chain.iter().rev().enumerate() {
            let h = self.sk.joints[j].head;
            let pivot = if k == 0 { h + p.trans[j] } else { x.apply(h) + x.r * p.trans[j] };
            let joint = &self.sk.joints[j];
            let local = if joint.kind == JointKind::Fixed {
                Quat::IDENTITY
            } else {
                clamp_rotation_to_dofs(p.rot[j], &joint.dofs)
            };
            let r = (x.r * local).normalize(); x = Xf { r, t: pivot - r * h };
        }
        x
    }
    fn parent_xf(&self, p: &Pose, i: usize) -> Xf { self.sk.joints[i].parent.map_or(ID, |q| self.world_of(p, q)) }
    pub fn world(&self, p: &Pose) -> Vec<Xf> {
        let mut out: Vec<Xf> = Vec::with_capacity(self.sk.joints.len());
        for (i, j) in self.sk.joints.iter().enumerate() {
            let x = match j.parent { Some(q) => out[q], None => ID };
            let pivot = if j.parent.is_some() { x.apply(j.head) + x.r * p.trans[i] } else { j.head + p.trans[i] };
            let local = if j.kind == JointKind::Fixed {
                Quat::IDENTITY
            } else {
                clamp_rotation_to_dofs(p.rot[i], &j.dofs)
            };
            let r = (x.r * local).normalize(); out.push(Xf { r, t: pivot - r * j.head });
        }
        out
    }
    pub fn head(&self, p: &Pose, i: usize) -> Vec3 { self.world_of(p, i).apply(self.sk.joints[i].head) }
    pub fn tip(&self, p: &Pose, i: usize) -> Vec3 { self.world_of(p, i).apply(self.sk.joints[i].tail) }

    /// Local rotation that swings joint `j` so its bone (towards `next_bind`) points at `goal`.
    fn aim(&self, p: &Pose, j: usize, next_bind: Vec3, goal: Vec3) -> Quat {
        let xp = self.parent_xf(p, j); let h = self.head(p, j);
        let cur = xp.r * (next_bind - self.sk.joints[j].head);
        (xp.r.inverse() * arc(cur, goal - h) * xp.r).normalize()
    }
    /// Keeps the joint's current local rotation (twist included) and swings it towards `goal`.
    pub fn swing_to(&self, p: &Pose, j: usize, next_bind: Vec3, goal: Vec3) -> Quat {
        let x = self.world_of(p, j); let xp = self.parent_xf(p, j);
        let cur = x.r * (next_bind - self.sk.joints[j].head);
        (xp.r.inverse() * arc(cur, goal - x.apply(self.sk.joints[j].head)) * xp.r
            * clamp_rotation_to_dofs(p.rot[j], &self.sk.joints[j].dofs)).normalize()
    }
    fn next_bind(&self, chain: &[usize], k: usize) -> Vec3 { if k + 1 < chain.len() { self.sk.joints[chain[k + 1]].head } else { self.sk.joints[chain[k]].tail } }

    pub fn forward(&self, v: &[f32]) -> Pose { let mut w = v.to_vec(); self.run(&mut w, None) }

    /// Channel values that reproduce `target` (exactly, up to float precision).
    pub fn backward(&self, target: &Pose, mode: BakeMode) -> Vec<f32> {
        let mut v = self.defaults.clone(); self.run(&mut v, Some((target, mode))); v
    }

    fn run(&self, v: &mut Vec<f32>, tgt: Option<(&Pose, BakeMode)>) -> Pose {
        let mut p = self.rest();
        let tw = tgt.map(|(t, _)| self.world(t));
        for &oi in &self.order {
            let op = &self.ops[oi];
            match &op.kind {
                OpKind::Root { j, ch, loops } => {
                    if let Some((t, _)) = tgt { set3(v, *ch, t.trans[*j]); set_euler(v, ch + 3, t.rot[*j]); for &l in loops { v[l] = 0.0; } }
                    p.trans[*j] = v3(v, *ch); p.rot[*j] = euler(v, ch + 3);
                }
                OpKind::Fk { joints } => for &(j, b, slider) in joints {
                    if let Some((t, _)) = tgt { set_euler(v, b, t.rot[j]); if let Some(a) = slider { v[b + 3] = t.trans[j].dot(a); } }
                    p.rot[j] = euler(v, b); if let Some(a) = slider { p.trans[j] = a * v[b + 3]; }
                },
                OpKind::Limb { chain, fk, ikfk, tgt: tc, pole, roll, rest_pole } => {
                    let xp = self.parent_xf(&p, chain[0]);
                    if let Some((t, mode)) = tgt {
                        match mode {
                            BakeMode::Fk => { v[*ikfk] = 0.0; for (k, &j) in chain.iter().enumerate() { set_euler(v, fk[k], t.rot[j]); } }
                            BakeMode::Ik => {
                                v[*ikfk] = 1.0; if let Some(r) = roll { v[*r] = 0.0; v[r + 1] = 0.0; }
                                let tw = tw.as_ref().unwrap();
                                let end = tw[chain[2]].apply(self.sk.joints[chain[2]].head);
                                set3(v, *tc, inv_point(&xp, end) - self.sk.joints[chain[2]].head);
                                let (a, m) = (tw[chain[0]].apply(self.sk.joints[chain[0]].head), tw[chain[1]].apply(self.sk.joints[chain[1]].head));
                                let ax = (end - a).normalize_or_zero(); let mut bend = (m - a) - ax * (m - a).dot(ax);
                                let l1 = (m - a).length();
                                let pole_w = if bend.length() > 1e-4 * l1 { m + bend.normalize() * l1 } else { xp.apply(*rest_pole) - xp.apply(self.sk.joints[chain[1]].head) + m };
                                if bend.length() <= 1e-4 * l1 { bend = Vec3::ZERO; }
                                let _ = bend;
                                set3(v, *pole, inv_point(&xp, pole_w) - *rest_pole);
                            }
                        }
                    }
                    let w = v[*ikfk];
                    let fkq: Vec<Quat> = fk.iter().map(|&b| euler(v, b)).collect();
                    if w <= 0.0 { for (k, &j) in chain.iter().enumerate() { p.rot[j] = fkq[k]; } continue; }
                    let bind = |k: usize| self.sk.joints[chain[k]].head;
                    let a = self.head(&p, chain[0]);
                    let mut target = xp.apply(bind(2) + v3(v, *tc));
                    let mut rtot = Quat::IDENTITY;
                    if let Some(r) = roll {
                        let (rl, bk) = (v[*r], v[r + 1]);
                        let off = v3(v, *tc); let jt = &self.sk.joints[chain[2]];
                        let toe = xp.apply(jt.tail + off); let heel = xp.apply(Vec3::new(jt.head.x, jt.tail.y, jt.head.z) + off);
                        let lateral = xp.r * Vec3::X;
                        if rl.abs() > 0.0 { let piv = if rl > 0.0 { toe } else { heel }; let q = Quat::from_axis_angle(lateral, -rl * 1.0); target = piv + q * (target - piv); rtot = q * rtot; }
                        if bk.abs() > 0.0 {
                            let mut fwd = xp.r * (jt.tail - jt.head); fwd.y = 0.0; let fwd = if fwd.length() > 1e-6 { fwd.normalize() } else { xp.r * Vec3::NEG_Z };
                            let side = fwd.cross(Vec3::Y).normalize_or_zero() * jt.radius * bk.signum();
                            let ground = xp.apply(Vec3::new(jt.head.x, jt.tail.y, jt.head.z) + off);
                            let piv = ground + side; let q = Quat::from_axis_angle(fwd, bk * 0.6); target = piv + q * (target - piv); rtot = q * rtot;
                        }
                    }
                    let pl = xp.apply(*rest_pole + v3(v, *pole));
                    let (b0, c0) = (a + xp.r * (bind(1) - bind(0)), a + xp.r * (bind(2) - bind(0)));
                    let (m, e, _) = two_bone(a, b0, c0, target, pl);
                    for (k, goal) in [m, e].into_iter().enumerate() {
                        let j = chain[k]; let lik = self.aim(&p, j, bind(k + 1), goal);
                        if let Some((t, _)) = tgt { if w >= 1.0 { set_euler(v, fk[k], lik.inverse() * t.rot[j]); } }
                        let off = euler(v, fk[k]); p.rot[j] = fkq[k].slerp((lik * off).normalize(), w);
                    }
                    // End effector: orientation follows the chain's parent (feet stay flat), plus roll/bank.
                    let j2 = chain[2]; let x2p = self.parent_xf(&p, j2);
                    if let Some((_, _)) = tgt { if w >= 1.0 { let rw = tw.as_ref().unwrap()[j2].r; set_euler(v, fk[2], (rtot * xp.r).inverse() * rw); } }
                    let lw = (x2p.r.inverse() * rtot * xp.r * euler(v, fk[2])).normalize();
                    p.rot[j2] = euler(v, fk[2]).slerp(lw, w);
                    if tgt.is_some() && w < 1.0 { p.rot[j2] = tgt.unwrap().0.rot[j2]; }
                    for k in 3..chain.len() { if let Some((t, _)) = tgt { set_euler(v, fk[k], t.rot[chain[k]]); } p.rot[chain[k]] = euler(v, fk[k]); }
                }
                OpKind::Spline { chain, fk, tip, twist: twc, wave, fracs, deltas, t0, t1, reach } => {
                    let xp = self.parent_xf(&p, chain[0]); let n = chain.len();
                    let tip_bind = self.sk.joints[chain[n - 1]].tail;
                    if let Some((_, mode)) = tgt {
                        v[*twc] = 0.0; if let Some(wv) = wave { v[*wv] = 0.0; }
                        set3(v, *tip, Vec3::ZERO);
                        if mode == BakeMode::Ik { let tp = tw.as_ref().unwrap()[chain[n - 1]].apply(tip_bind); set3(v, *tip, inv_point(&xp, tp) - tip_bind); }
                    }
                    let p0 = self.head(&p, chain[0]); let e = xp.apply(tip_bind + v3(v, *tip));
                    let s = Spline::new(p0, xp.r * *t0, e, xp.r * *t1, *reach);
                    let lat = { let l = t0.cross(Vec3::Y); xp.r * if l.length() > 1e-4 { l.normalize() } else { Vec3::X } };
                    let (amp, ph, fr) = wave.map_or((0.0, 0.0, 0.0), |w| (v[w], v[w + 1], v[w + 2]));
                    for k in 0..n {
                        let f = fracs[k + 1];
                        let goal = s.at(f) + xp.r * deltas[k + 1] + lat * (amp * 0.15 * reach * f * (ph + std::f32::consts::TAU * fr * f).sin());
                        let j = chain[k]; let ls = self.aim(&p, j, self.next_bind(chain, k), goal);
                        let axis = (self.next_bind(chain, k) - self.sk.joints[j].head).normalize_or_zero();
                        let base = (ls * Quat::from_axis_angle(axis, v[*twc] / n as f32)).normalize();
                        if let Some((t, _)) = tgt { set_euler(v, fk[k], base.inverse() * t.rot[j]); }
                        p.rot[j] = (base * euler(v, fk[k])).normalize();
                    }
                }
                OpKind::Wing { chain, fk, fold } => {
                    if tgt.is_some() { v[*fold] = 0.0; }
                    for (k, &j) in chain.iter().enumerate() {
                        let d = self.sk.joints[j].dofs.first(); let axis = d.map_or(Vec3::Y, |d| Vec3::from(d.axis).normalize_or_zero());
                        let lim = d.map_or(1.0, |d| d.max.abs().max(d.min.abs()).min(1.4));
                        let q = Quat::from_axis_angle(axis, v[*fold] * lim * if k % 2 == 0 { 1.0 } else { -1.0 });
                        if let Some((t, _)) = tgt { set_euler(v, fk[k], q.inverse() * t.rot[j]); }
                        p.rot[j] = (q * euler(v, fk[k])).normalize();
                    }
                }
                OpKind::Twist { helpers, amount } => for &(h, drv, axis, b) in helpers {
                    let q = drv.map_or(Quat::IDENTITY, |d| Quat::IDENTITY.slerp(twist(p.rot[d], axis), v[*amount]));
                    if let Some((t, _)) = tgt { set_euler(v, b, q.inverse() * t.rot[h]); }
                    p.rot[h] = (q * euler(v, b)).normalize();
                },
                OpKind::Face { base, n } => {
                    if let Some((t, _)) = tgt { for k in 0..*n { v[base + k] = t.face.get(k).copied().unwrap_or(0.0); } }
                    for k in 0..*n { p.face[k] = v[base + k].clamp(0.0, 1.0); }
                }
                OpKind::Jaw { j, fk, open, axis, min } => {
                    let q = Quat::from_axis_angle(*axis, open.map_or(0.0, |o| v[o].clamp(0.0, 1.0) * *min));
                    if let Some((t, _)) = tgt { set_euler(v, *fk, q.inverse() * t.rot[*j]); }
                    p.rot[*j] = (q * euler(v, *fk)).normalize();
                }
                OpKind::Look { joints, tgt: tc, weight, rest_target } => {
                    if tgt.is_some() { v[*weight] = 0.0; continue; }
                    let w = v[*weight]; if w <= 0.0 { continue; }
                    let xr = self.parent_xf(&p, joints[0].0); let target = xr.apply(*rest_target + v3(v, *tc));
                    for &(j, share) in joints {
                        // Aim the rest line (pivot → rest target) at the live target, so defaults are exact.
                        let x = self.world_of(&p, j); let xpar = self.parent_xf(&p, j);
                        let d0 = *rest_target - self.sk.joints[j].head;
                        let q = arc(x.r * d0, target - x.apply(self.sk.joints[j].head));
                        let rn = Quat::IDENTITY.slerp(q, share * w) * x.r;
                        p.rot[j] = (xpar.r.inverse() * rn).normalize();
                    }
                }
                OpKind::Loop { a, chain, weight } => {
                    if tgt.is_some() { v[*weight] = 0.0; continue; }
                    if v[*weight] <= 0.0 { continue; }
                    let goal = self.world_of(&p, *a).apply(self.sk.joints[chain[2]].head);
                    let pts: Vec<Vec3> = chain.iter().map(|&j| self.head(&p, j)).collect();
                    let (sol, _) = fabrik(&pts, goal, 64, 1e-6);
                    let keep = self.world_of(&p, chain[2]).r;
                    for k in 0..2 { let j = chain[k]; p.rot[j] = self.swing_to(&p, j, self.sk.joints[chain[k + 1]].head, sol[k + 1]); }
                    let x2p = self.parent_xf(&p, chain[2]); p.rot[chain[2]] = (x2p.r.inverse() * keep).normalize();
                }
                OpKind::Spring { .. } => {}
            }
        }
        // Keep the returned pose itself within the declared DOF envelope, even if a solver
        // wrote an unconstrained intermediate channel value.
        for (i, joint) in self.sk.joints.iter().enumerate() {
            p.rot[i] = if joint.kind == JointKind::Fixed {
                Quat::IDENTITY
            } else {
                clamp_rotation_to_dofs(p.rot[i], &joint.dofs)
            };
        }
        p
    }
}

/// Time-stepped evaluation with secondary spring dynamics (fixed step, deterministic).
pub struct Animator { springs: Vec<Vec<Spring>> }
impl Animator {
    pub fn new(rig: &ControlRig, v: &[f32]) -> Self {
        let p = rig.forward(v);
        let springs = rig.ops.iter().filter_map(|o| if let OpKind::Spring { chain, .. } = &o.kind { Some(chain.iter().map(|&j| Spring { pos: rig.tip(&p, j), vel: Vec3::ZERO }).collect()) } else { None }).collect();
        Self { springs }
    }
    pub fn step(&mut self, rig: &ControlRig, v: &[f32], dt: f32) -> Pose {
        let mut p = rig.forward(v); let mut s = 0;
        for o in &rig.ops {
            let OpKind::Spring { chain, stiffness, damping, weight } = &o.kind else { continue };
            let w = v[*weight]; let st = &mut self.springs[s]; s += 1;
            for (k, &j) in chain.iter().enumerate() {
                let goal = rig.tip(&p, j); st[k].step(goal, *stiffness, *damping, dt);
                if w > 0.0 {
                    let nb = if k + 1 < chain.len() { rig.sk.joints[chain[k + 1]].head } else { rig.sk.joints[j].tail };
                    let q = rig.swing_to(&p, j, nb, st[k].pos);
                    p.rot[j] = p.rot[j].slerp(q, w).normalize();
                }
            }
        }
        p
    }
    pub fn lag(&self, rig: &ControlRig, p: &Pose) -> f32 {
        let mut m = 0.0f32; let mut s = 0;
        for o in &rig.ops { if let OpKind::Spring { chain, .. } = &o.kind { for (k, &j) in chain.iter().enumerate() { m = m.max((self.springs[s][k].pos - rig.tip(p, j)).length()); } s += 1; } }
        m
    }
}
