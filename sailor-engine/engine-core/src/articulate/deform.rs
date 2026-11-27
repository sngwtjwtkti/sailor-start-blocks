//! Pose evaluation plus linear-blend and dual-quaternion skinning. Bind rotations are identity, so a
//! joint's skinning transform is "rotate about its bind head by the accumulated world rotation,
//! then follow the parent". DQS aligns every quaternion to the first influence's hemisphere.
use super::skeleton::Skeleton;
use crate::canon::geometry_bundle::Articulation;
use glam::{Quat, Vec3};

#[derive(Debug, Clone, Copy)]
pub struct Xf { pub r: Quat, pub t: Vec3 }
impl Xf { pub fn apply(&self, p: Vec3) -> Vec3 { self.r * p + self.t } }

/// Local rotations (one per joint, about the joint head) → bind-to-posed transforms.
pub fn pose(sk: &Skeleton, local: &[Quat]) -> Vec<Xf> {
    let mut out: Vec<Xf> = Vec::with_capacity(sk.joints.len());
    for (i, j) in sk.joints.iter().enumerate() {
        let (pr, pivot) = match j.parent { Some(p) => (out[p].r, out[p].apply(j.head)), None => (Quat::IDENTITY, j.head) };
        let r = (pr * local[i]).normalize();
        out.push(Xf { r, t: pivot - r * j.head });
    }
    out
}

pub fn lbs(p: Vec3, ix: &[u16; 4], w: &[f32; 4], x: &[Xf]) -> Vec3 {
    let mut o = Vec3::ZERO; for k in 0..4 { if w[k] > 0.0 { o += x[ix[k] as usize].apply(p) * w[k]; } } o
}

pub fn dqs(p: Vec3, ix: &[u16; 4], w: &[f32; 4], x: &[Xf]) -> Vec3 {
    let q0 = x[ix[0] as usize].r;
    let (mut real, mut dual) = (Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
    for k in 0..4 {
        if w[k] <= 0.0 { continue; }
        let t = &x[ix[k] as usize]; let mut r = t.r; let mut wk = w[k];
        if r.dot(q0) < 0.0 { wk = -wk; }
        let d = Quat::from_xyzw(t.t.x, t.t.y, t.t.z, 0.0) * r * 0.5;
        r = r * wk; real = real + r; dual = dual + d * wk;
    }
    let n = real.length(); if n < 1e-8 { return x[ix[0] as usize].apply(p); }
    let (real, dual) = (real / n, dual / n);
    let t = dual * real.conjugate() * 2.0;
    real * p + Vec3::new(t.x, t.y, t.z)
}

/// Skins every vertex in `verts` (or all when empty) with the binding.
pub fn skin(pos: &[[f32; 3]], a: &Articulation, x: &[Xf], dq: bool, verts: &[u32]) -> Vec<Vec3> {
    let one = |v: usize| { let p = Vec3::from(pos[v]); if dq { dqs(p, &a.influences[v], &a.weights[v], x) } else { lbs(p, &a.influences[v], &a.weights[v], x) } };
    if verts.is_empty() { (0..pos.len()).map(one).collect() } else { verts.iter().map(|&v| one(v as usize)).collect() }
}

pub fn rest_pose(sk: &Skeleton) -> Vec<Quat> { vec![Quat::IDENTITY; sk.joints.len()] }
