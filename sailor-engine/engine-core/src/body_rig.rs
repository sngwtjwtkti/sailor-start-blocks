//! Body rig runtime for the imported CC0 base body: forward kinematics, linear-blend and dual-quaternion skinning,
//! baked corrective shapes (pose-space deformation, `rig_correctives`), and rig quality metrics.
//! Correctives here are baked automatically: the target shape is the dual-quaternion result (no candy-wrapper collapse),
//! the corrective is its difference from linear blending, expressed in rest space and interpolated by RBF over the joint pose.
use crate::anny_import::BodyData;
use crate::rig_correctives::{pose_of, Psd};
use glam::{Mat3, Mat4, Quat, Vec3};

#[derive(Clone)]
pub struct Pose { pub rots: Vec<Quat>, pub root: Vec3 }
impl Pose { pub fn rest(b: &BodyData) -> Self { Pose { rots: vec![Quat::IDENTITY; b.bones.len()], root: Vec3::ZERO } } }

fn head(b: &BodyData, i: usize) -> Vec3 { Vec3::from(b.bones[i].head) }

pub fn world(b: &BodyData, p: &Pose) -> Vec<Mat4> {
    let mut w: Vec<Mat4> = Vec::with_capacity(b.bones.len());
    for (i, bone) in b.bones.iter().enumerate() {
        let local_t = match bone.parent { Some(pa) => head(b, i) - head(b, pa), None => head(b, i) + p.root };
        let local = Mat4::from_rotation_translation(p.rots[i], local_t);
        w.push(match bone.parent { Some(pa) => w[pa] * local, None => local });
    }
    w
}
/// Skinning matrices (world pose * inverse bind).
pub fn skin_mats(b: &BodyData, p: &Pose) -> Vec<Mat4> {
    world(b, p).iter().enumerate().map(|(i, w)| *w * Mat4::from_translation(-head(b, i))).collect()
}

pub fn lbs(b: &BodyData, rest: &[Vec3], m: &[Mat4]) -> Vec<Vec3> {
    rest.iter().zip(&b.skin).map(|(v, s)| s.iter().fold(Vec3::ZERO, |a, (j, w)| if *w > 0.0 { a + m[*j as usize].transform_point3(*v) * *w } else { a })).collect()
}

#[derive(Clone, Copy)] struct Dq { r: Quat, d: Quat }
fn dq_of(m: &Mat4) -> Dq {
    let (_, r, t) = m.to_scale_rotation_translation(); let r = r.normalize();
    let tq = Quat::from_xyzw(t.x, t.y, t.z, 0.0);
    let d = tq * r; Dq { r, d: Quat::from_xyzw(d.x * 0.5, d.y * 0.5, d.z * 0.5, d.w * 0.5) }
}
fn qadd(a: Quat, b: Quat, w: f32) -> Quat { Quat::from_xyzw(a.x + b.x * w, a.y + b.y * w, a.z + b.z * w, a.w + b.w * w) }
pub fn dqs(b: &BodyData, rest: &[Vec3], m: &[Mat4]) -> Vec<Vec3> {
    let dqs: Vec<Dq> = m.iter().map(dq_of).collect();
    rest.iter().zip(&b.skin).map(|(v, s)| {
        let pivot = dqs[s[0].0 as usize].r;
        let (mut r, mut d) = (Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
        for (j, w) in s { if *w <= 0.0 { continue; } let q = dqs[*j as usize]; let sg = if pivot.dot(q.r) < 0.0 { -1.0 } else { 1.0 }; r = qadd(r, q.r, sg * w); d = qadd(d, q.d, sg * w); }
        let n = r.length(); if n < 1e-9 { return *v; }
        let (r, d) = (Quat::from_xyzw(r.x / n, r.y / n, r.z / n, r.w / n), Quat::from_xyzw(d.x / n, d.y / n, d.z / n, d.w / n));
        let t = (d * r.conjugate()) * 2.0; r * *v + Vec3::new(t.x, t.y, t.z)
    }).collect()
}

/// Rest-space corrective exemplars for one joint: for each rotation, (DQS - LBS) mapped back through the blended skin transform.
pub fn bake_exemplars(b: &BodyData, rest: &[Vec3], joint: usize, rots: &[Quat]) -> Vec<([f32; 3], Vec<Vec3>)> {
    rots.iter().map(|q| {
        let mut p = Pose::rest(b); p.rots[joint] = *q;
        let m = skin_mats(b, &p); let (l, d) = (lbs(b, rest, &m), dqs(b, rest, &m));
        let off = rest.iter().enumerate().map(|(i, _)| {
            let lin = b.skin[i].iter().fold(Mat3::ZERO, |a, (j, w)| a + Mat3::from_mat4(m[*j as usize]) * *w);
            if lin.determinant().abs() < 1e-6 { Vec3::ZERO } else { lin.inverse() * (d[i] - l[i]) }
        }).collect();
        (pose_of(*q), off)
    }).collect()
}

pub struct Correctives { pub joint: usize, pub psd: Psd }
/// Skin with linear blending plus the baked correctives (rest-space offsets added before skinning).
pub fn skin_corrected(b: &BodyData, rest: &[Vec3], p: &Pose, cs: &[Correctives]) -> Vec<Vec3> {
    let mut r = rest.to_vec();
    for c in cs { for (v, d) in r.iter_mut().zip(c.psd.eval(pose_of(p.rots[c.joint]))) { *v += d; } }
    lbs(b, &r, &skin_mats(b, p))
}

pub fn rest_positions(b: &BodyData) -> Vec<Vec3> { b.positions.iter().map(|p| Vec3::from(*p)).collect() }
pub fn bone_index(b: &BodyData, name: &str) -> Option<usize> { b.bones.iter().position(|x| x.name == name) }
pub fn bone_dir(b: &BodyData, i: usize) -> Vec3 { (Vec3::from(b.bones[i].tail) - Vec3::from(b.bones[i].head)).normalize_or_zero() }

/// Mean radial distance of the given vertices from an axis (point + unit direction).
pub fn mean_radius(pos: &[Vec3], ids: &[usize], o: Vec3, dir: Vec3) -> f32 {
    ids.iter().map(|&i| { let v = pos[i] - o; (v - dir * v.dot(dir)).length() }).sum::<f32>() / ids.len().max(1) as f32
}
/// Vertices partly weighted to `bone` (a joint seam, where candy-wrapper collapse happens).
pub fn seam_vertices(b: &BodyData, bone: usize) -> Vec<usize> {
    (0..b.skin.len()).filter(|&i| { let w: f32 = b.skin[i].iter().filter(|x| x.0 as usize == bone).map(|x| x.1).sum(); w > 0.15 && w < 0.85 }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body() -> Option<BodyData> { let d = std::env::var("SAILOR_ANNY_DIR").ok()?; Some(crate::anny_import::load_dir(&d).unwrap()) }
    #[test] fn rest_pose_is_identity() {
        let Some(b) = body() else { return };
        let rest = rest_positions(&b); let m = skin_mats(&b, &Pose::rest(&b));
        for (a, c) in lbs(&b, &rest, &m).iter().zip(&rest) { assert!((*a - *c).length() < 1e-4); }
        for (a, c) in dqs(&b, &rest, &m).iter().zip(&rest) { assert!((*a - *c).length() < 1e-4); }
    }
    /// The classic candy-wrapper test: twist the hand 150 degrees about the forearm axis.
    #[test] fn dqs_and_correctives_fix_wrist_twist_collapse() {
        let Some(b) = body() else { return };
        let rest = rest_positions(&b);
        let hand = bone_index(&b, "hand_l").unwrap(); let axis = bone_dir(&b, bone_index(&b, "lowerarm_l").unwrap());
        let seam = seam_vertices(&b, hand); assert!(seam.len() > 20, "seam {}", seam.len());
        let o = Vec3::from(b.bones[hand].head);
        let r0 = mean_radius(&rest, &seam, o, axis);
        let ang = |d: f32| Quat::from_axis_angle(axis, d.to_radians());
        let ex = bake_exemplars(&b, &rest, hand, &[ang(40.0), ang(90.0), ang(130.0), ang(170.0)]);
        let cs = [Correctives { joint: hand, psd: Psd::solve(&ex, 1.2).unwrap() }];
        let mut p = Pose::rest(&b); p.rots[hand] = ang(150.0); // held-out pose, not an exemplar
        let m = skin_mats(&b, &p);
        let (rl, rd, rc) = (mean_radius(&lbs(&b, &rest, &m), &seam, o, axis) / r0, mean_radius(&dqs(&b, &rest, &m), &seam, o, axis) / r0, mean_radius(&skin_corrected(&b, &rest, &p, &cs), &seam, o, axis) / r0);
        eprintln!("seam radius ratio: lbs {rl:.3} dqs {rd:.3} corrected-lbs {rc:.3}");
        assert!(rl < 0.9, "LBS should show collapse, got {rl}");
        assert!(rd > rl + 0.05 && rc > rl + 0.05, "dqs {rd} corrected {rc} vs lbs {rl}");
        assert!(rc.is_finite() && rc < 1.2);
    }
}
