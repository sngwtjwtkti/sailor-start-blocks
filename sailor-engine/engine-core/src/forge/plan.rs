//! Parametric body plan: segments + chains derived from spec counts and
//! proportions. Upright, horizontal and axial layouts cover bipeds, any-legged
//! walkers, centaurs, winged forms, mechs and serpents with one code path each.
use super::spec::{Archetype, CharacterSpec, Surface};
use crate::canon::graph::{JointKind, Side};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape { Capsule, Box }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub name: String,
    pub parent: Option<usize>,
    /// Open morphology vocabulary: torso, neck, head, leg, foot, arm, hand, wing, tail.
    pub part: String,
    pub side: Side,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub r0: f32,
    pub r1: f32,
    pub joint: JointKind,
    pub shape: Shape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainKind { Spine, Neck, Head, Leg, Arm, Wing, Tail }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chain { pub name: String, pub kind: ChainKind, pub side: Side, pub segments: Vec<usize> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyPlan {
    pub segments: Vec<Segment>,
    pub chains: Vec<Chain>,
    /// Smooth-union radius in metres (0 = hard union).
    pub blend: f32,
    pub head: Option<usize>,
}

impl BodyPlan {
    pub fn mirror_of(&self, i: usize) -> Option<usize> {
        let s = &self.segments[i];
        let other = match s.side { Side::Left => s.name.replace(".l", ".r"), Side::Right => s.name.replace(".r", ".l"), Side::Center => return None };
        self.segments.iter().position(|o| o.name == other)
    }
    pub fn transform(&mut self, offset: [f32; 3], scale: f32) {
        let f = |p: &mut [f32; 3]| { for k in 0..3 { p[k] = (p[k] + offset[k]) * scale; } };
        for s in &mut self.segments { f(&mut s.a); f(&mut s.b); s.r0 *= scale; s.r1 *= scale; }
        self.blend *= scale;
    }
    pub fn count(&self, kind: ChainKind) -> usize { self.chains.iter().filter(|c| c.kind == kind).count() }
}

struct B { segs: Vec<Segment>, chains: Vec<Chain>, shape: Shape }
impl B {
    fn seg(&mut self, name: &str, parent: Option<usize>, part: &str, side: Side, a: Vec3, b: Vec3, r0: f32, r1: f32, joint: JointKind) -> usize {
        self.segs.push(Segment { name: name.into(), parent, part: part.into(), side, a: a.into(), b: b.into(), r0, r1, joint, shape: self.shape });
        self.segs.len() - 1
    }
    /// Chain of `n` segments along a polyline of points.
    fn chain(&mut self, name: &str, kind: ChainKind, side: Side, parent: Option<usize>, part: &str, pts: &[Vec3], r0: f32, r1: f32, joints: &[JointKind]) -> usize {
        let sfx = match side { Side::Left => ".l", Side::Right => ".r", Side::Center => "" };
        let mut ids = vec![]; let mut p = parent; let n = pts.len() - 1;
        for i in 0..n {
            let t0 = i as f32 / n as f32; let t1 = (i + 1) as f32 / n as f32;
            let j = *joints.get(i).unwrap_or(joints.last().unwrap());
            let id = self.seg(&format!("{name}_{i}{sfx}"), p, part, side, pts[i], pts[i + 1], r0 + (r1 - r0) * t0, r0 + (r1 - r0) * t1, j);
            ids.push(id); p = Some(id);
        }
        self.chains.push(Chain { name: format!("{name}{sfx}"), kind, side, segments: ids.clone() });
        *ids.last().unwrap()
    }
}

fn mirror(v: Vec3, side: Side) -> Vec3 { if side == Side::Right { Vec3::new(-v.x, v.y, v.z) } else { v } }
const SIDES: [Side; 2] = [Side::Left, Side::Right];

fn arms(b: &mut B, spec: &CharacterSpec, chest: usize, top: Vec3, width: f32, h: f32, thick: f32) {
    for k in 0..spec.arms as usize / 2 {
        let y = top.y - k as f32 * h * 0.09;
        for side in SIDES {
            let s = mirror(Vec3::new(width, y, top.z), side);
            let e = mirror(Vec3::new(width + h * 0.07, y - h * 0.17, top.z + h * 0.01), side);
            let w = mirror(Vec3::new(width + h * 0.11, y - h * 0.33, top.z - h * 0.01), side);
            let hand = mirror(Vec3::new(width + h * 0.125, y - h * 0.40, top.z - h * 0.015), side);
            let name = if k == 0 { "arm".to_string() } else { format!("arm{k}") };
            let last = b.chain(&name, ChainKind::Arm, side, Some(chest), "arm", &[s, e, w], thick, thick * 0.75, &[JointKind::Ball, JointKind::Hinge]);
            b.seg(&format!("hand{k}{}", if side == Side::Left { ".l" } else { ".r" }), Some(last), "hand", side, w, hand, thick * 0.8, thick * 0.6, JointKind::Ball);
        }
    }
}

fn wings(b: &mut B, spec: &CharacterSpec, chest: usize, root: Vec3, h: f32) {
    for k in 0..spec.wings as usize / 2 {
        for side in SIDES {
            let span = h * (0.55 + 0.15 * k as f32);
            let y = root.y - k as f32 * h * 0.05;
            let p0 = mirror(Vec3::new(root.x, y, root.z + k as f32 * h * 0.12), side);
            let p1 = mirror(Vec3::new(root.x + span * 0.35, y + h * 0.18, root.z + h * 0.05), side);
            let p2 = mirror(Vec3::new(root.x + span * 0.7, y + h * 0.24, root.z + h * 0.12), side);
            let p3 = mirror(Vec3::new(root.x + span, y + h * 0.12, root.z + h * 0.25), side);
            let name = if k == 0 { "wing".to_string() } else { format!("wing{k}") };
            b.chain(&name, ChainKind::Wing, side, Some(chest), "wing", &[p0, p1, p2, p3], h * 0.045, h * 0.02, &[JointKind::Ball, JointKind::Hinge, JointKind::Hinge]);
        }
    }
}

fn tail(b: &mut B, spec: &CharacterSpec, parent: usize, start: Vec3, dir: Vec3, len: f32, r: f32) {
    let n = spec.tail_segments as usize; if n == 0 { return; }
    let pts: Vec<Vec3> = (0..=n).map(|i| { let t = i as f32 / n as f32; start + dir * len * t + Vec3::new(0.0, -len * 0.25 * t * t, 0.0) }).collect();
    b.chain("tail", ChainKind::Tail, Side::Center, Some(parent), "tail", &pts, r, r * 0.25, &[JointKind::Spline]);
}

fn head(b: &mut B, parent: usize, at: Vec3, r: f32) -> usize {
    let i = b.seg("head", Some(parent), "head", Side::Center, at, at + Vec3::new(0.0, r * 0.25, -r * 0.1), r, r * 0.92, JointKind::Ball);
    b.chains.push(Chain { name: "head".into(), kind: ChainKind::Head, side: Side::Center, segments: vec![i] });
    i
}

fn upright(spec: &CharacterSpec, b: &mut B) -> Option<usize> {
    let h = spec.height_m; let st = spec.stylization; let bk = 0.7 + 0.6 * spec.bulk;
    let head_r = h * (0.062 + 0.05 * st + 0.25 * (st - 0.75).max(0.0));
    let hip_y = h * (0.50 - 0.07 * st);
    let neck_len = h * 0.06;
    let shoulder_y = h - 2.0 * head_r - neck_len;
    let torso_r = h * 0.075 * bk;
    let n = spec.body_segments.max(1) as usize;
    let spine: Vec<Vec3> = (0..=n).map(|i| Vec3::new(0.0, hip_y + (shoulder_y - torso_r * 0.7 - hip_y) * i as f32 / n as f32, 0.0)).collect();
    let chest = b.chain("spine", ChainKind::Spine, Side::Center, None, "torso", &spine, torso_r * 0.95, torso_r * 1.05, &[JointKind::Free, JointKind::Ball]);
    let neck = b.chain("neck", ChainKind::Neck, Side::Center, Some(chest), "neck", &[Vec3::new(0.0, shoulder_y - torso_r * 0.7, 0.0), Vec3::new(0.0, shoulder_y + neck_len, -h * 0.005)], torso_r * 0.4, torso_r * 0.35, &[JointKind::Ball]);
    let hd = if spec.head { Some(head(b, neck, Vec3::new(0.0, h - head_r * 1.05, -h * 0.01), head_r)) } else { None };
    let limb = h * 0.032 * bk * (1.0 - 0.25 * st);
    arms(b, spec, chest, Vec3::new(0.0, shoulder_y - torso_r * 0.3, 0.0), torso_r * 1.15, h, limb);
    let pairs = (spec.legs / 2) as usize;
    for k in 0..pairs {
        let z = (k as f32 - (pairs as f32 - 1.0) * 0.5) * h * 0.12;
        for side in SIDES {
            let x = h * 0.055 * bk;
            let hip = mirror(Vec3::new(x, hip_y, z), side);
            let knee = mirror(Vec3::new(x * 0.95, hip_y * 0.52, z - h * 0.012), side);
            let ankle = mirror(Vec3::new(x * 0.9, h * 0.045, z), side);
            let toe = mirror(Vec3::new(x * 0.9, h * 0.022, z - h * 0.085), side);
            let name = if k == 0 { "leg".to_string() } else { format!("leg{k}") };
            let last = b.chain(&name, ChainKind::Leg, side, Some(0), "leg", &[hip, knee, ankle], limb * 1.45, limb * 0.95, &[JointKind::Ball, JointKind::Hinge]);
            b.seg(&format!("foot{k}{}", if side == Side::Left { ".l" } else { ".r" }), Some(last), "foot", side, ankle, toe, limb * 0.9, limb * 0.7, JointKind::Hinge);
        }
    }
    wings(b, spec, chest, Vec3::new(torso_r * 0.4, shoulder_y - h * 0.04, torso_r * 0.8), h);
    tail(b, spec, 0, Vec3::new(0.0, hip_y, torso_r * 0.8), Vec3::new(0.0, -0.2, 1.0).normalize(), h * 0.45, torso_r * 0.35);
    hd
}

fn horizontal(spec: &CharacterSpec, b: &mut B) -> Option<usize> {
    let h = spec.height_m; let bk = 0.7 + 0.6 * spec.bulk;
    let many = spec.legs > 4;
    let l = h * if many { 0.7 } else { 1.05 };
    let y_t = h * if many { 0.4 } else { 0.62 };
    let r_t = h * 0.15 * bk;
    let n = spec.body_segments.max(1) as usize;
    // Torso runs rear (+Z) → front (−Z).
    let spine: Vec<Vec3> = (0..=n).map(|i| Vec3::new(0.0, y_t, l * 0.5 - l * i as f32 / n as f32)).collect();
    let chest = b.chain("spine", ChainKind::Spine, Side::Center, None, "torso", &spine, r_t, r_t * 1.05, &[JointKind::Free, JointKind::Ball]);
    let front = Vec3::new(0.0, y_t, -l * 0.5);
    let neck_top = front + Vec3::new(0.0, h * 0.28, -h * 0.18);
    let neck = b.chain("neck", ChainKind::Neck, Side::Center, Some(chest), "neck", &[front + Vec3::new(0.0, r_t * 0.3, 0.0), neck_top], r_t * 0.55, r_t * 0.4, &[JointKind::Ball]);
    let head_r = h * (0.08 + 0.04 * spec.stylization);
    let hd = if spec.head { Some(head(b, neck, neck_top + Vec3::new(0.0, head_r * 0.3, -head_r * 0.8), head_r)) } else { None };
    let pairs = (spec.legs / 2) as usize;
    let limb = h * 0.045 * bk;
    for k in 0..pairs {
        let t = if pairs == 1 { 0.5 } else { k as f32 / (pairs - 1) as f32 };
        let z = -l * 0.42 + l * 0.84 * t;
        let parent = if t < 0.5 { chest } else { 0 };
        for side in SIDES {
            let splay = if many { h * 0.35 } else { 0.0 };
            let x = r_t * 0.65;
            let hip = mirror(Vec3::new(x, y_t - r_t * 0.35, z), side);
            let knee = mirror(Vec3::new(x + splay, y_t * 0.5 + splay * 0.6, z - h * 0.03), side);
            let ankle = mirror(Vec3::new(x + splay * 1.4, h * 0.07, z + h * 0.02), side);
            let toe = mirror(Vec3::new(x + splay * 1.5, h * 0.03, z - h * 0.04), side);
            let name = if k == 0 { "leg".to_string() } else { format!("leg{k}") };
            let last = b.chain(&name, ChainKind::Leg, side, Some(parent), "leg", &[hip, knee, ankle], limb * 1.3, limb * 0.8, &[JointKind::Ball, JointKind::Hinge]);
            b.seg(&format!("foot{k}{}", if side == Side::Left { ".l" } else { ".r" }), Some(last), "foot", side, ankle, toe, limb * 0.85, limb * 0.75, JointKind::Hinge);
        }
    }
    if spec.arms > 0 {
        // Centaur-style upper body rising from the front of the torso.
        let top = front + Vec3::new(0.0, h * 0.45, 0.0);
        let up = b.chain("chest", ChainKind::Spine, Side::Center, Some(chest), "torso", &[front, top], r_t * 0.7, r_t * 0.6, &[JointKind::Ball]);
        arms(b, spec, up, top, r_t * 0.7, h, limb * 0.8);
    }
    wings(b, spec, chest, Vec3::new(r_t * 0.5, y_t + r_t * 0.6, -l * 0.25), h);
    tail(b, spec, 0, Vec3::new(0.0, y_t + r_t * 0.2, l * 0.5), Vec3::new(0.0, 0.1, 1.0).normalize(), h * 0.9, r_t * 0.4);
    hd
}

fn axial(spec: &CharacterSpec, b: &mut B) -> Option<usize> {
    let len = spec.height_m; let n = spec.body_segments.max(4) as usize;
    let r = len * 0.035 * (0.7 + 0.6 * spec.bulk);
    let pts: Vec<Vec3> = (0..=n).map(|i| { let t = i as f32 / n as f32; Vec3::new((t * std::f32::consts::TAU * 1.25).sin() * len * 0.08, r * 1.05, len * 0.5 - len * 0.9 * t) }).collect();
    // Thicker toward the head, thin tail tip; rebuilt so the root is the head end.
    let rev: Vec<Vec3> = pts.iter().rev().cloned().collect();
    let tip = b.chain("spine", ChainKind::Spine, Side::Center, None, "torso", &rev, r, r * 0.2, &[JointKind::Free, JointKind::Spline]);
    let _ = tip;
    let front = rev[0];
    let neck_top = front + Vec3::new(0.0, r * 1.2, -r * 1.5);
    let neck = b.chain("neck", ChainKind::Neck, Side::Center, Some(0), "neck", &[front, neck_top], r * 0.95, r * 0.85, &[JointKind::Ball]);
    let hd = if spec.head { Some(head(b, neck, neck_top + Vec3::new(0.0, 0.0, -r * 1.2), r * 1.35)) } else { None };
    arms(b, spec, 0, front + Vec3::new(0.0, r, 0.0), r, len * 0.4, r * 0.4);
    wings(b, spec, 0, front + Vec3::new(r * 0.5, r, r * 2.0), len * 0.4);
    hd
}

pub fn plan(spec: &CharacterSpec) -> BodyPlan {
    let mut b = B { segs: vec![], chains: vec![], shape: if spec.surface == Surface::HardSurface { Shape::Box } else { Shape::Capsule } };
    let head = match spec.archetype {
        Archetype::Serpentine => axial(spec, &mut b),
        _ if spec.legs == 0 && spec.arms == 0 => axial(spec, &mut b),
        Archetype::Quadruped | Archetype::WingedCreature if spec.legs != 2 => horizontal(spec, &mut b),
        _ if spec.legs > 4 => horizontal(spec, &mut b),
        Archetype::WingedCreature => horizontal(spec, &mut b),
        _ => upright(spec, &mut b),
    };
    // Explicit asymmetry requests alter one side's proportions and placement;
    // the default remains mirrored so symmetry is not changed accidentally.
    let prompt = spec.prompt.to_lowercase();
    if ["asymmetric", "asymmetrical", "uneven", "one-sided", "lopsided"]
        .iter().any(|term| prompt.contains(term)) {
        for segment in &mut b.segs {
            if segment.side != Side::Right { continue; }
            let (x_scale, y_offset, z_offset, radius_scale) = match segment.part.as_str() {
                "wing" => (1.22, spec.height_m * 0.035, spec.height_m * 0.025, 0.92),
                "arm" | "hand" => (1.12, -spec.height_m * 0.025, spec.height_m * 0.015, 0.96),
                "leg" | "foot" => (1.08, spec.height_m * 0.015, -spec.height_m * 0.02, 1.04),
                _ => (1.05, 0.0, spec.height_m * 0.01, 1.0),
            };
            for point in [&mut segment.a, &mut segment.b] {
                point[0] *= x_scale;
                point[1] += y_offset;
                point[2] += z_offset;
            }
            segment.r0 *= radius_scale;
            segment.r1 *= radius_scale;
        }
    }
    // Heads and joints stay rounded even on hard-surface forms.
    if let Some(h) = head { if spec.surface == Surface::HardSurface { b.segs[h].shape = Shape::Box; } }
    let blend = match spec.surface { Surface::Organic => spec.height_m * 0.025, Surface::HardSurface => 0.0 };
    BodyPlan { segments: b.segs, chains: b.chains, blend, head }
}
