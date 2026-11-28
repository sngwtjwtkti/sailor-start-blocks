//! Kinematic graph compiler: body-plan segments become joints with typed DOFs. Long limb bones get
//! twist helpers, spline chains (tails, serpent bodies) get per-link bend limits, heads get a jaw
//! hinge and two ball-jointed eyes. Bones are checked for containment inside the body's SDF.
use crate::canon::graph::{Dof, JointKind};
use crate::forge::assemble::Forged;
use crate::forge::plan::ChainKind;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role { Body, Twist, Jaw, Eye }

#[derive(Debug, Clone, PartialEq)]
pub struct SkJoint { pub name: String, pub parent: Option<usize>, pub head: Vec3, pub tail: Vec3, pub radius: f32, pub kind: JointKind, pub dofs: Vec<Dof>, pub segment: Option<usize>, pub role: Role, pub twist: Option<usize> }

#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton { pub joints: Vec<SkJoint>, pub loops: Vec<(usize, usize)>, pub jaw: Option<usize>, pub eyes: Vec<usize> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkeletonReport {
    pub joints: usize, pub body: usize, pub twist: usize, pub spline: usize, pub hinge: usize, pub slider: usize, pub ball: usize,
    pub has_jaw: bool, pub eyes: usize, pub roots: usize, pub topological: bool, pub loops: usize,
    /// Fraction of bone sample points inside the surface (body bones only).
    pub containment: f32, pub worst_bone: String, pub worst_containment: f32,
}

fn dof(axis: Vec3, min: f32, max: f32) -> Dof { Dof { axis: axis.into(), min, max, rest: 0.0 } }

impl Skeleton {
    pub fn index(&self, name: &str) -> Option<usize> { self.joints.iter().position(|j| j.name == name) }
    pub fn children(&self, i: usize) -> impl Iterator<Item = usize> + '_ { self.joints.iter().enumerate().filter(move |(_, j)| j.parent == Some(i)).map(|(k, _)| k) }
    /// Adds a loop-closure constraint (piston, linkage, two hands on one prop). Rejects trivial
    /// loops between a joint and its own ancestor chain, which the tree already constrains.
    pub fn close_loop(&mut self, a: usize, b: usize) -> Result<(), String> {
        if a == b || a >= self.joints.len() || b >= self.joints.len() { return Err("loop needs two distinct joints".into()); }
        let anc = |mut x: usize, y: usize| { while let Some(p) = self.joints[x].parent { if p == y { return true; } x = p; } false };
        if anc(a, b) || anc(b, a) { return Err(format!("{} and {} are already on one chain", self.joints[a].name, self.joints[b].name)); }
        if !self.loops.contains(&(a, b)) { self.loops.push((a, b)); }
        Ok(())
    }
}

pub fn compile(f: &Forged) -> Result<Skeleton, String> {
    let plan = &f.plan; let segs = &plan.segments;
    if segs.is_empty() { return Err("body plan has no segments".into()); }
    // Soft tentacles bend like a tail: a smooth curve spread over many small hinges, never one ball joint
    // that would have to swing the whole appendage from its root.
    let soft_tentacles = super::intelligence::is_soft_tentacle_prompt(f);
    let spline_seg: Vec<bool> = (0..segs.len()).map(|i| plan.chains.iter().any(|c| (matches!(c.kind, ChainKind::Tail | ChainKind::Spine) || (soft_tentacles && c.kind == ChainKind::Arm)) && c.segments.contains(&i))).collect();
    let mut joints: Vec<SkJoint> = segs.iter().enumerate().map(|(i, s)| {
        let g = &f.graph.kinematic[i];
        let (a, b) = (Vec3::from(s.a), Vec3::from(s.b));
        let mut kind = g.kind; let mut dofs = g.dofs.clone();
        if (kind == JointKind::Spline || (spline_seg[i] && (dofs.is_empty() || (soft_tentacles && s.part == "arm")))) && s.parent.is_some() {
            // Per-link bend: a smooth curve spreads a large bend over many small hinges.
            kind = JointKind::Spline; dofs = vec![dof(Vec3::X, -0.35, 0.35), dof(Vec3::Y, -0.45, 0.45)];
        }
        SkJoint { name: s.name.clone(), parent: s.parent, head: a, tail: b, radius: s.r0.max(s.r1), kind, dofs, segment: Some(i), role: Role::Body, twist: None }
    }).collect();
    // Twist helpers on long, round limb bones (organic only — mechs roll through rigid plates).
    if f.spec.surface == crate::forge::spec::Surface::Organic {
        for i in 0..segs.len() {
            let s = &segs[i]; let len = (Vec3::from(s.b) - Vec3::from(s.a)).length();
            if !matches!(s.part.as_str(), "arm" | "leg") || len < s.r0.max(s.r1) * 2.5 { continue; }
            let (a, b) = (joints[i].head, joints[i].tail); let axis = (b - a).normalize_or_zero();
            let k = joints.len();
            joints.push(SkJoint { name: format!("{}.twist", s.name), parent: Some(i), head: a.lerp(b, 0.5), tail: b, radius: joints[i].radius, kind: JointKind::Hinge,
                dofs: vec![dof(axis, -1.4, 1.4)], segment: Some(i), role: Role::Twist, twist: None });
            joints[i].twist = Some(k);
        }
    }
    let (mut jaw, mut eyes) = (None, vec![]);
    if let Some(h) = plan.head { if f.spec.surface == crate::forge::spec::Surface::Organic {
        let c = joints[h].head; let r = segs[h].r0.max(1e-3);
        let mark = |n: &str| -> Option<Vec3> { let pc = f.bundle.point_clouds.iter().find(|p| p.name == "face_bed")?; let names = ["eye.l", "eye.r", "brow.l", "brow.r", "nose_tip", "mouth.l", "mouth.r", "chin", "forehead"]; names.iter().position(|x| *x == n).map(|i| Vec3::from(pc.positions[i])) };
        let chin = mark("chin").unwrap_or(c + Vec3::new(0.0, -0.75, -0.66) * r);
        let k = joints.len();
        joints.push(SkJoint { name: "jaw".into(), parent: Some(h), head: c + Vec3::new(0.0, -0.15 * r, 0.15 * r), tail: chin, radius: r * 0.4, kind: JointKind::Hinge, dofs: vec![dof(Vec3::X, -0.45, 0.05)], segment: None, role: Role::Jaw, twist: None });
        jaw = Some(k);
        for (side, x) in [("l", 1.0f32), ("r", -1.0)] {
            let surf = mark(&format!("eye.{side}")).unwrap_or(c + Vec3::new(0.38 * x, 0.12, -0.92) * r);
            let er = r * 0.17; let center = surf + (c - surf).normalize_or_zero() * er * 0.55;
            let k = joints.len();
            joints.push(SkJoint { name: format!("eye.{side}"), parent: Some(h), head: center, tail: center + Vec3::new(0.0, 0.0, -er), radius: er, kind: JointKind::Universal, dofs: vec![dof(Vec3::X, -0.5, 0.5), dof(Vec3::Y, -0.7, 0.7)], segment: None, role: Role::Eye, twist: None });
            eyes.push(k);
        }
    } }
    Ok(Skeleton { joints, loops: vec![], jaw, eyes })
}

pub fn sdf(f: &Forged, p: Vec3) -> Option<f32> {
    let im = f.bundle.implicit.as_ref()?; let o = Vec3::from(im.origin); let h = im.voxel_size; let d = im.dims;
    let g = (p - o) / h; if g.min_element() < 0.0 || g.x >= (d[0] - 1) as f32 || g.y >= (d[1] - 1) as f32 || g.z >= (d[2] - 1) as f32 { return Some(1.0); }
    let (i, j, k) = (g.x as usize, g.y as usize, g.z as usize); let (fx, fy, fz) = (g.x.fract(), g.y.fract(), g.z.fract());
    let at = |a: usize, b: usize, c: usize| im.values[a + (b + c * d[1] as usize) * d[0] as usize];
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    Some(l(l(l(at(i, j, k), at(i + 1, j, k), fx), l(at(i, j + 1, k), at(i + 1, j + 1, k), fx), fy), l(l(at(i, j, k + 1), at(i + 1, j, k + 1), fx), l(at(i, j + 1, k + 1), at(i + 1, j + 1, k + 1), fx), fy), fz))
}


pub fn report(sk: &Skeleton, f: &Forged) -> SkeletonReport {
    let c = |k: JointKind| sk.joints.iter().filter(|j| j.kind == k).count();
    let topological = sk.joints.iter().enumerate().all(|(i, j)| j.parent.map_or(true, |p| p < i));
    let (mut inside, mut total) = (0usize, 0usize); let (mut worst, mut wv) = (String::new(), 1.0f32);
    for j in sk.joints.iter().filter(|j| j.role == Role::Body) {
        let (mut ii, n) = (0, 9);
        for s in 0..n { let p = j.head.lerp(j.tail, s as f32 / (n - 1) as f32); if sdf(f, p).map_or(true, |d| d < 0.0) { ii += 1; } }
        inside += ii; total += n; let r = ii as f32 / n as f32; if r < wv { wv = r; worst = j.name.clone(); }
    }
    SkeletonReport { joints: sk.joints.len(), body: sk.joints.iter().filter(|j| j.role == Role::Body).count(), twist: sk.joints.iter().filter(|j| j.role == Role::Twist).count(),
        spline: c(JointKind::Spline), hinge: c(JointKind::Hinge), slider: c(JointKind::Slider), ball: c(JointKind::Ball), has_jaw: sk.jaw.is_some(), eyes: sk.eyes.len(),
        roots: sk.joints.iter().filter(|j| j.parent.is_none()).count(), topological, loops: sk.loops.len(),
        containment: inside as f32 / total.max(1) as f32, worst_bone: worst, worst_containment: wv }
}
