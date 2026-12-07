//! Body rig runtime for the imported CC0 base body: forward kinematics, linear-blend and dual-quaternion skinning,
//! baked corrective shapes (pose-space deformation, `rig_correctives`), and rig quality metrics.
//! Correctives here are baked automatically: the target shape is the dual-quaternion result (no candy-wrapper collapse),
//! the corrective is its difference from linear blending, expressed in rest space and interpolated by RBF over the joint pose.
use crate::anny_import::{Bone, BodyData};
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

// ---------------------------------------------------------------------------------------------------------------
// Animation retargeting onto the body rig (T-pose BVH such as Kimodo's `--bvh_standard_tpose`, Mixamo, CMU).
// World-space method: for each mapped bone the animated source bone direction is reproduced on the target, after
// aligning the target's bind direction (this body is in an A-pose) with the source's bind direction. Limits: twist about
// the bone axis is carried from the source rotation, not solved; no foot-contact IK here (see `plant_feet`).
use crate::mocap_import::{canon, Bvh};

/// Candidate canonical source names for a target bone (Anny/UE naming -> Mixamo/CMU/SOMA-style names).
pub fn source_names(bone: &str) -> Vec<String> {
    let (stem, side) = match bone.strip_suffix("_l") { Some(s) => (s, "l"), None => match bone.strip_suffix("_r") { Some(s) => (s, "r"), None => (bone, "") } };
    let s: Vec<&str> = match stem {
        "Root" | "pelvis" => vec!["hips"],
        "spine_01" => vec!["spine", "spine1"], "spine_02" => vec!["spine1", "spine2", "chest"], "spine_03" => vec!["spine2", "chest", "upperchest"],
        "neck_01" => vec!["neck", "neck1"], "head" => vec!["head"],
        "clavicle" => vec!["clavicle", "shoulder"], "upperarm" => vec!["upperarm", "arm"], "lowerarm" => vec!["forearm", "lowerarm"], "hand" => vec!["hand"],
        "thigh" => vec!["thigh", "upleg", "upperleg"], "calf" => vec!["shin", "leg", "lowerleg", "calf"], "foot" => vec!["foot"], "ball" => vec!["toe", "toebase", "ball"],
        f if f.contains('_') => { let (name, n) = f.split_once('_').unwrap(); let n = n.trim_start_matches('0'); return vec![canon(&format!("{side}hand{name}{n}"))]; }
        o => vec![o],
    };
    s.into_iter().map(|n| if side.is_empty() { canon(n) } else { canon(&format!("{}{}", if side == "l" { "left" } else { "right" }, n)) }).collect()
}

fn src_world(src: &Bvh, frame: usize) -> Vec<Quat> {
    let mut w: Vec<Quat> = Vec::with_capacity(src.names.len());
    for i in 0..src.names.len() { let l = src.rots[frame][i]; w.push(match src.parent[i] { Some(p) => w[p] * l, None => l }); }
    w
}
/// Bind direction of a source joint: toward its first child (world == local offsets, zero-rotation bind).
fn src_bind_world_dir(src: &Bvh) -> Vec<Vec3> {
    let n = src.names.len(); let mut wp = vec![Vec3::ZERO; n];
    for i in 0..n { wp[i] = src.parent[i].map_or(Vec3::ZERO, |p| wp[p]) + src.offset[i]; }
    (0..n).map(|i| (0..n).find(|&c| src.parent[c] == Some(i)).map_or(Vec3::ZERO, |c| (wp[c] - wp[i]).normalize_or_zero())).collect()
}

pub struct Retargeted { pub poses: Vec<Pose>, pub fps: f32, pub mapped: usize, pub unmapped_bones: Vec<String> }

pub fn retarget_to_body(src: &Bvh, body: &BodyData) -> Retargeted {
    let sn: Vec<String> = src.names.iter().map(|n| canon(n)).collect();
    let map: Vec<Option<usize>> = body.bones.iter().map(|b| source_names(&b.name).iter().find_map(|c| sn.iter().position(|s| s == c))).collect();
    let (sd, scale) = (src_bind_world_dir(src), {
        let hip_src = src.root.first().map_or(1.0, |r| r.y.abs()).max(1e-3);
        let hip_tgt = bone_index(body, "pelvis").map_or(1.0, |i| body.bones[i].head[1]).max(1e-3);
        hip_tgt / hip_src
    });
    let mut poses = Vec::with_capacity(src.rots.len());
    for f in 0..src.rots.len() {
        let sw = src_world(src, f);
        let mut wrot: Vec<Quat> = Vec::with_capacity(body.bones.len()); let mut p = Pose::rest(body);
        for (i, bone) in body.bones.iter().enumerate() {
            let parent_w = bone.parent.map_or(Quat::IDENTITY, |pa| wrot[pa]);
            let w = match map[i] {
                Some(j) if sd[j].length() > 0.5 && bone_dir(body, i).length() > 0.5 => sw[j] * Quat::from_rotation_arc(bone_dir(body, i), sd[j]),
                Some(j) => sw[j],
                None => parent_w,
            };
            p.rots[i] = (parent_w.inverse() * w).normalize(); wrot.push(w);
        }
        let r0 = src.root.first().copied().unwrap_or(Vec3::ZERO);
        p.root = (src.root.get(f).copied().unwrap_or(Vec3::ZERO) - r0) * scale;
        poses.push(p);
    }
    Retargeted { poses, fps: src.fps, mapped: map.iter().flatten().count(), unmapped_bones: body.bones.iter().zip(&map).filter(|(_, m)| m.is_none()).map(|(b, _)| b.name.clone()).collect() }
}

#[cfg(test)]
mod retarget_tests {
    use super::*;
    /// A Mixamo-style T-pose chain with the left arm raised 90 degrees in the second frame.
    fn bvh() -> Bvh {
        let names: Vec<String> = ["Hips", "Spine", "LeftShoulder", "LeftArm", "LeftForeArm", "LeftHand"].iter().map(|s| s.to_string()).collect();
        let parent = vec![None, Some(0), Some(1), Some(2), Some(3), Some(4)];
        let offset = vec![Vec3::ZERO, Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.05, 0.3, 0.0), Vec3::new(0.1, 0.0, 0.0), Vec3::new(0.28, 0.0, 0.0), Vec3::new(0.25, 0.0, 0.0)];
        let id = vec![Quat::IDENTITY; 6]; let mut f1 = id.clone(); f1[3] = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        Bvh { names, parent, offset, fps: 30.0, root: vec![Vec3::new(0.0, 1.0, 0.0); 2], rots: vec![id, f1] }
    }
    #[test] fn arm_direction_follows_source_after_ab_pose_alignment() {
        let Ok(d) = std::env::var("SAILOR_ANNY_DIR") else { return };
        let b = crate::anny_import::load_dir(&d).unwrap();
        let rt = retarget_to_body(&bvh(), &b);
        assert!(rt.mapped >= 5, "mapped {} unmapped {:?}", rt.mapped, rt.unmapped_bones);
        let ua = bone_index(&b, "upperarm_l").unwrap();
        let dir_at = |p: &Pose| { let w = world(&b, p); let rot = Quat::from_mat4(&w[ua]); rot * bone_dir(&b, ua) };
        let d0 = dir_at(&rt.poses[0]); let d1 = dir_at(&rt.poses[1]);
        assert!(d0.dot(Vec3::X) > 0.99, "frame 0 should be T-pose along +X, got {d0:?}");
        assert!(d1.dot(Vec3::Y) > 0.99, "frame 1 should point up (+Y), got {d1:?}");
    }
    #[test] fn name_table_covers_fingers_and_legs() {
        assert!(source_names("index_02_l").contains(&canon("LeftHandIndex2")));
        assert!(source_names("thigh_r").contains(&canon("RightUpLeg")));
        assert!(source_names("pelvis").contains(&"hips".to_string()));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Foot planting: removes foot sliding. Contact = foot near the ground; during a contact run the ankle is pinned where it
// landed and each leg is re-solved with analytic two-bone IK (`rig::solve::two_bone`). Bone lengths are preserved.
use crate::rig::solve::two_bone;

fn world_rt(b: &BodyData, p: &Pose) -> (Vec<Quat>, Vec<Vec3>) {
    let w = world(b, p);
    (w.iter().map(|m| Quat::from_mat4(m)).collect(), w.iter().map(|m| m.w_axis.truncate()).collect())
}
/// Rotate bone `i` by the world-space swing `q`, keeping the local rotations of its children's world orientation.
fn swing_bone(b: &BodyData, p: &mut Pose, i: usize, q: Quat) {
    let (wr, _) = world_rt(b, p);
    let parent_w = b.bones[i].parent.map_or(Quat::IDENTITY, |pa| wr[pa]);
    p.rots[i] = (parent_w.inverse() * (q * wr[i])).normalize();
}

pub struct FootReport { pub contact_frames: usize, pub slide_before: f32, pub slide_after: f32 }

/// `ground_y`: world height of the ankle when planted. `tol`: contact height threshold above it.
pub fn plant_feet(b: &BodyData, poses: &mut [Pose], ground_y: f32, tol: f32) -> FootReport {
    let (mut contact_frames, mut slide_before, mut slide_after) = (0usize, 0.0f32, 0.0f32);
    for side in ["l", "r"] {
        let (Some(th), Some(ca), Some(ft)) = (bone_index(b, &format!("thigh_{side}")), bone_index(b, &format!("calf_{side}")), bone_index(b, &format!("foot_{side}"))) else { continue };
        let mut pin: Option<Vec3> = None; let mut run_start: Option<Vec3> = None;
        for f in 0..poses.len() {
            let (_, pos) = world_rt(b, &poses[f]);
            let foot = pos[ft];
            let on_ground = foot.y < ground_y + tol;
            if !on_ground { pin = None; run_start = None; continue; }
            contact_frames += 1;
            let target = *pin.get_or_insert(Vec3::new(foot.x, ground_y.max(foot.y.min(ground_y + tol)), foot.z));
            let r0 = *run_start.get_or_insert(foot);
            slide_before += Vec3::new(foot.x - r0.x, 0.0, foot.z - r0.z).length();
            // knee pole: the knee's current offset from the thigh->foot line keeps the bend direction stable
            let (a, m, c) = (pos[th], pos[ca], pos[ft]);
            let pole = m + (m - (a + c) * 0.5) * 2.0 + Vec3::Z * 0.05;
            let (m2, c2, _) = two_bone(a, m, c, target, pole);
            let q1 = Quat::from_rotation_arc((m - a).normalize_or_zero(), (m2 - a).normalize_or_zero());
            swing_bone(b, &mut poses[f], th, q1);
            let (_, pos2) = world_rt(b, &poses[f]);
            let q2 = Quat::from_rotation_arc((pos2[ft] - pos2[ca]).normalize_or_zero(), (c2 - pos2[ca]).normalize_or_zero());
            swing_bone(b, &mut poses[f], ca, q2);
            let (_, pos3) = world_rt(b, &poses[f]);
            slide_after += Vec3::new(pos3[ft].x - target.x, 0.0, pos3[ft].z - target.z).length();
        }
    }
    FootReport { contact_frames, slide_before, slide_after }
}

#[cfg(test)]
mod foot_tests {
    use super::*;
    #[test] fn planting_removes_sliding_and_keeps_bone_lengths() {
        let Ok(d) = std::env::var("SAILOR_ANNY_DIR") else { return };
        let b = crate::anny_import::load_dir(&d).unwrap();
        let ft = bone_index(&b, "foot_l").unwrap(); let (th, ca) = (bone_index(&b, "thigh_l").unwrap(), bone_index(&b, "calf_l").unwrap());
        let ground = world_rt(&b, &Pose::rest(&b)).1[ft].y;
        // standing, hips drift sideways 8 cm over 20 frames: the feet are dragged along (sliding)
        let mut poses: Vec<Pose> = (0..20).map(|f| { let mut p = Pose::rest(&b); p.root = Vec3::new(0.0, 0.0, 0.08 * f as f32 / 19.0); p }).collect();
        let len = |p: &Pose| { let (_, w) = world_rt(&b, p); ((w[ca] - w[th]).length(), (w[ft] - w[ca]).length()) };
        let l0 = len(&poses[0]);
        let rep = plant_feet(&b, &mut poses, ground, 0.05);
        eprintln!("contact {} slide before {:.4} after {:.4}", rep.contact_frames, rep.slide_before, rep.slide_after);
        assert!(rep.contact_frames >= 30, "feet should be in contact");
        assert!(rep.slide_before > 0.05, "test must start with sliding, got {}", rep.slide_before);
        assert!(rep.slide_after < rep.slide_before * 0.05 + 1e-3, "after {}", rep.slide_after);
        for p in &poses { let l = len(p); assert!((l.0 - l0.0).abs() < 1e-3 && (l.1 - l0.1).abs() < 1e-3, "bone lengths changed {l:?} vs {l0:?}"); }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Twist bones. Each limb segment (upperarm, lowerarm, thigh, calf) gets three twist bones at 1/4, 1/2 and 3/4 of its length.
// Skin weight the segment held is redistributed along its axis; at runtime each twist bone takes a fraction of the child
// joint's twist about the segment axis (0.25/0.5/0.75), so twisting the wrist spreads over the forearm instead of pinching.
use crate::rig::solve::twist as swing_twist;

pub const TWIST_FRACTIONS: [f32; 3] = [0.25, 0.5, 0.75];
/// (segment, child that supplies the twist)
pub const TWIST_LIMBS: [(&str, &str); 4] = [("upperarm", "lowerarm"), ("lowerarm", "hand"), ("thigh", "calf"), ("calf", "foot")];

pub struct TwistSet { pub bone: usize, pub driver: usize, pub fraction: f32 }

pub fn add_twist_bones(b: &BodyData) -> (BodyData, Vec<TwistSet>) {
    let mut out = b.clone(); let mut sets = vec![];
    let rest = rest_positions(b);
    for side in ["l", "r"] { for (seg, child) in TWIST_LIMBS {
        let (Some(si), Some(ci)) = (bone_index(b, &format!("{seg}_{side}")), bone_index(b, &format!("{child}_{side}"))) else { continue };
        let (h, t) = (Vec3::from(b.bones[si].head), Vec3::from(b.bones[ci].head));
        let len = (t - h).length(); if len < 1e-4 { continue; }
        let dir = (t - h) / len;
        let ids: Vec<usize> = TWIST_FRACTIONS.iter().map(|f| {
            let id = out.bones.len(); let p = h + dir * (len * f);
            out.bones.push(Bone { name: format!("{seg}_twist_{}_{side}", (f * 4.0) as u32), parent: Some(si), head: p.to_array(), tail: (p + dir * (len * 0.25)).to_array() });
            sets.push(TwistSet { bone: id, driver: ci, fraction: *f }); id
        }).collect();
        // nodes along the segment: the segment itself (t=0) then the three twist bones
        let nodes = [(0.0, si), (TWIST_FRACTIONS[0], ids[0]), (TWIST_FRACTIONS[1], ids[1]), (TWIST_FRACTIONS[2], ids[2])];
        for (vi, infl) in b.skin.iter().enumerate() {
            let w_seg: f32 = infl.iter().filter(|x| x.0 as usize == si).map(|x| x.1).sum();
            if w_seg <= 0.0 { continue; }
            let t = ((rest[vi] - h).dot(dir) / len).clamp(0.0, 1.0);
            let mut list: Vec<(u16, f32)> = infl.iter().filter(|x| x.0 as usize != si && x.1 > 0.0).copied().collect();
            let k = nodes.iter().rposition(|n| n.0 <= t).unwrap_or(0);
            if k + 1 < nodes.len() {
                let a = (t - nodes[k].0) / (nodes[k + 1].0 - nodes[k].0);
                list.push((nodes[k].1 as u16, w_seg * (1.0 - a))); list.push((nodes[k + 1].1 as u16, w_seg * a));
            } else { list.push((nodes[k].1 as u16, w_seg)); }
            list.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap()); list.truncate(4);
            let tot: f32 = list.iter().map(|x| x.1).sum();
            let mut o = [(0u16, 0.0f32); 4]; for (j, x) in list.iter().enumerate() { o[j] = (x.0, x.1 / tot); }
            out.skin[vi] = o;
        }
    } }
    (out, sets)
}

/// Set every twist bone's rotation from its driver's twist about the segment axis.
pub fn drive_twist(b: &BodyData, sets: &[TwistSet], p: &mut Pose) {
    for s in sets {
        let parent = b.bones[s.bone].parent.unwrap();
        let tw = swing_twist(p.rots[s.driver], bone_dir(b, parent));
        p.rots[s.bone] = Quat::IDENTITY.slerp(tw, s.fraction);
    }
}

pub fn drive_twist_all(b: &BodyData, sets: &[TwistSet], poses: &mut [Pose]) { for p in poses { drive_twist(b, sets, p); } }

#[cfg(test)]
mod twist_tests {
    use super::*;
    #[test] fn twist_bones_spread_wrist_twist_and_keep_weights_valid() {
        let Ok(d) = std::env::var("SAILOR_ANNY_DIR") else { return };
        let b0 = crate::anny_import::load_dir(&d).unwrap();
        let (b, sets) = add_twist_bones(&b0);
        assert_eq!(b.bones.len(), b0.bones.len() + 24); assert_eq!(sets.len(), 24);
        assert!(b.bones.iter().enumerate().all(|(i, x)| x.parent.map_or(true, |p| p < i)));
        for s in &b.skin { assert!((s.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-3); }
        let rest = rest_positions(&b);
        let hand = bone_index(&b, "hand_l").unwrap(); let axis = bone_dir(&b, bone_index(&b, "lowerarm_l").unwrap());
        let seam = seam_vertices(&b0, hand); let o = Vec3::from(b.bones[hand].head);
        let r0 = mean_radius(&rest, &seam, o, axis);
        let mut p = Pose::rest(&b); p.rots[hand] = Quat::from_axis_angle(axis, 150f32.to_radians());
        let plain = mean_radius(&lbs(&b0, &rest_positions(&b0), &skin_mats(&b0, &{ let mut q = Pose::rest(&b0); q.rots[hand] = p.rots[hand]; q })), &seam, o, axis) / r0;
        drive_twist(&b, &sets, &mut p);
        let driven = mean_radius(&lbs(&b, &rest, &skin_mats(&b, &p)), &seam, o, axis) / r0;
        eprintln!("wrist twist 150: plain LBS {plain:.3}, twist bones {driven:.3}");
        assert!(driven > plain + 0.1 && driven > 0.93, "plain {plain} driven {driven}");
        // rest pose is still identity
        let m = skin_mats(&b, &Pose::rest(&b)); for (a, c) in lbs(&b, &rest, &m).iter().zip(&rest) { assert!((*a - *c).length() < 1e-4); }
    }
}

// ---------------------------------------------------------------------------------------------------------------
/// Joints that get automatically baked correctives, with the sampled rotation angles (degrees) about each local axis.
pub const CORRECTIVE_JOINTS: [&str; 6] = ["upperarm", "lowerarm", "thigh", "calf", "clavicle", "hand"];

/// Bake correctives for the main joints on both sides plus the spine and neck. Exemplars: +/-(40,80,120) deg on each axis.
pub fn bake_standard_correctives(b: &BodyData, rest: &[Vec3]) -> Vec<Correctives> {
    let mut names: Vec<String> = vec!["spine_01".into(), "spine_02".into(), "spine_03".into(), "neck_01".into()];
    for s in ["l", "r"] { for j in CORRECTIVE_JOINTS { names.push(format!("{j}_{s}")); } }
    names.iter().filter_map(|n| {
        let j = bone_index(b, n)?;
        let mut rots = vec![];
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] { for a in [-120.0f32, -80.0, -40.0, 40.0, 80.0, 120.0] { rots.push(Quat::from_axis_angle(axis, a.to_radians())); } }
        let ex = bake_exemplars(b, rest, j, &rots);
        Some(Correctives { joint: j, psd: Psd::solve(&ex, 1.0).ok()? })
    }).collect()
}

#[cfg(test)]
mod bake_tests {
    use super::*;
    #[test] fn standard_correctives_reduce_error_vs_dqs_on_held_out_poses() {
        let Ok(d) = std::env::var("SAILOR_ANNY_DIR") else { return };
        let b = crate::anny_import::load_dir(&d).unwrap(); let rest = rest_positions(&b);
        let cs = bake_standard_correctives(&b, &rest);
        assert!(cs.len() >= 16, "baked {}", cs.len());
        let mut worse = 0; let mut total = 0;
        for name in ["lowerarm_l", "calf_r", "upperarm_l", "thigh_r", "neck_01", "spine_02"] {
            let j = bone_index(&b, name).unwrap();
            for (axis, a) in [(Vec3::X, 100.0f32), (Vec3::Z, -60.0), (Vec3::Y, 100.0)] {
                let mut p = Pose::rest(&b); p.rots[j] = Quat::from_axis_angle(axis, a.to_radians()); // none of these is an exemplar
                let m = skin_mats(&b, &p); let (l, q) = (lbs(&b, &rest, &m), dqs(&b, &rest, &m)); let c = skin_corrected(&b, &rest, &p, &cs);
                let err = |x: &[Vec3]| x.iter().zip(&q).map(|(u, v)| (*u - *v).length()).sum::<f32>() / x.len() as f32;
                let (e0, e1) = (err(&l), err(&c)); total += 1; if e1 > e0 * 1.05 { worse += 1; }
                eprintln!("{name} {axis:?} {a}: mean dist to DQS target  lbs {e0:.5}  corrected {e1:.5}");
            }
        }
        assert!(worse == 0, "{worse}/{total} held-out poses got worse");
    }
}
