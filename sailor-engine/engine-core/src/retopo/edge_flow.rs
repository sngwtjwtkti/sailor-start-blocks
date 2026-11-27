//! Semantic edge-flow planner. Reads the body plan, face landmarks and surface type of a
//! forged character and decides where loops must run: concentric rings around eyes and mouth,
//! three-loop bands across every articulating joint (elbow, knee, wing, tail vertebra),
//! limb-axis flow along segments, star-pole zones at limb roots, and a size field that puts
//! more edges where the character deforms or emotes. Nothing here is a template: every guide
//! comes from the plan's own segments and landmarks, so six legs or four wings just work.
use crate::forge::assemble::Forged;
use crate::forge::plan::ChainKind;
use crate::forge::spec::Surface;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopKind { Joint, Orbital, Oral }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoopGuide {
    pub kind: LoopKind,
    pub label: String,
    pub center: [f32; 3],
    /// Joint: bend axis of the limb (loops run perpendicular to it). Orbital/oral: outward surface normal.
    pub axis: [f32; 3],
    pub radius: f32,
    /// Half-width of the deformation band along the axis (joints) or ring radius limit (face).
    pub band: f32,
    pub rings: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone { pub label: String, pub center: [f32; 3], pub radius: f32, pub factor: f32 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limb { pub a: [f32; 3], pub b: [f32; 3], pub r: f32 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowPlan {
    pub hard_surface: bool,
    pub base_edge: f32,
    pub loops: Vec<LoopGuide>,
    pub limbs: Vec<Limb>,
    /// Where irregular vertices are acceptable (low deformation: limb roots on the torso).
    pub pole_zones: Vec<Zone>,
    /// Size-field refinement zones (factor < 1 = denser).
    pub density: Vec<Zone>,
}

const FACE_ORDER: [&str; 9] = ["eye.l", "eye.r", "brow.l", "brow.r", "nose_tip", "mouth.l", "mouth.r", "chin", "forehead"];

impl LoopGuide {
    pub fn c(&self) -> Vec3 { Vec3::from(self.center) }
    pub fn ax(&self) -> Vec3 { Vec3::from(self.axis).normalize_or(Vec3::Y) }
    /// Is `p` inside this guide's deformation band?
    pub fn contains(&self, p: Vec3) -> bool {
        let d = p - self.c(); let ax = self.ax();
        match self.kind {
            LoopKind::Joint => { let along = d.dot(ax); along.abs() <= self.band && (d - ax * along).length() <= self.radius * 1.6 }
            _ => d.length() <= self.band,
        }
    }
}

impl FlowPlan {
    /// Target edge length at `p` (smallest factor of the zones that contain it).
    pub fn size(&self, p: Vec3) -> f32 {
        let mut f = 1.0f32;
        for z in &self.density { let d = p.distance(Vec3::from(z.center)); if d < z.radius { f = f.min(z.factor + (1.0 - z.factor) * (d / z.radius).powi(2)); } }
        self.base_edge * f
    }
    /// Cross-field anchor at surface point `p` with normal `n`: a tangent direction and a weight.
    pub fn anchor(&self, p: Vec3, n: Vec3) -> Option<(Vec3, f32)> {
        let tan = |v: Vec3| { let t = v - n * v.dot(n); if t.length_squared() > 1e-10 { Some(t.normalize()) } else { None } };
        // Face rings first: radial direction ⇒ (4-RoSy) concentric loops around eyes and mouth.
        for g in &self.loops { if g.kind != LoopKind::Joint && g.contains(p) { if let Some(t) = tan(p - g.c()) { if (p - g.c()).length() > g.radius * 0.25 { return Some((t, 4.0)); } } } }
        for g in &self.loops { if g.kind == LoopKind::Joint && g.contains(p) { if let Some(t) = tan(g.ax()) { return Some((t, 3.0)); } } }
        // Otherwise follow the nearest limb axis (rings around limbs, lines along them).
        let mut best: Option<(f32, Vec3)> = None;
        for l in &self.limbs { let (a, b) = (Vec3::from(l.a), Vec3::from(l.b)); let ab = b - a; let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
            let d = (p - (a + ab * t)).length() - l.r; if best.map_or(true, |x| d < x.0) { best = Some((d, ab)); } }
        let (_, ab) = best?; let t = tan(ab)?; let w = (ab.normalize().cross(n)).length(); // weak at caps where the axis is along the normal
        if w > 0.5 { Some((t, if self.hard_surface { 2.0 } else { 1.0 } * w)) } else { None }
    }
}

pub fn plan_flow(f: &Forged, base_edge: f32) -> FlowPlan {
    let hard = f.spec.surface == Surface::HardSurface;
    let segs = &f.plan.segments;
    let mut loops = vec![]; let mut pole_zones = vec![]; let mut density = vec![];
    let limbs = segs.iter().map(|s| Limb { a: s.a, b: s.b, r: (s.r0 + s.r1) * 0.5 }).collect();
    for ch in &f.plan.chains {
        let limb = matches!(ch.kind, ChainKind::Leg | ChainKind::Arm | ChainKind::Wing | ChainKind::Tail | ChainKind::Neck);
        for (k, &si) in ch.segments.iter().enumerate() {
            let s = &segs[si]; let a = Vec3::from(s.a); let dir = (Vec3::from(s.b) - a).normalize_or(Vec3::Y);
            if k == 0 {
                if limb { pole_zones.push(Zone { label: format!("{}.root", ch.name), center: s.a, radius: s.r0.max(s.r1) * 1.8, factor: 1.0 }); }
                continue;
            }
            if !limb && ch.kind != ChainKind::Spine { continue; }
            let prev = &segs[ch.segments[k - 1]]; let pdir = (Vec3::from(prev.b) - Vec3::from(prev.a)).normalize_or(dir);
            let axis = (pdir + dir).normalize_or(dir); let r = s.r0.max(prev.r1);
            loops.push(LoopGuide { kind: LoopKind::Joint, label: s.name.clone(), center: s.a, axis: axis.into(), radius: r, band: (r * 1.1).max(base_edge * 1.6), rings: 3 });
            density.push(Zone { label: s.name.clone(), center: s.a, radius: r * 2.2, factor: 0.75 });
        }
        if matches!(ch.kind, ChainKind::Arm | ChainKind::Leg) { if let Some(&last) = ch.segments.last() { let s = &segs[last];
            density.push(Zone { label: format!("{}.tip", ch.name), center: s.b, radius: s.r1.max(s.r0) * 2.5, factor: 0.6 }); } }
    }
    if !hard {
        if let (Some(pc), Some(h)) = (f.bundle.point_clouds.iter().find(|p| p.name == "face_bed"), f.plan.head) {
            if pc.positions.len() >= FACE_ORDER.len() && pc.normals.len() == pc.positions.len() {
                let p = |i: usize| Vec3::from(pc.positions[i]); let n = |i: usize| Vec3::from(pc.normals[i]);
                let eye_gap = p(0).distance(p(1)); let mouth_w = p(5).distance(p(6));
                for (i, lab) in [(0usize, "eye.l"), (1, "eye.r")] { loops.push(LoopGuide { kind: LoopKind::Orbital, label: lab.into(), center: pc.positions[i], axis: pc.normals[i], radius: eye_gap * 0.3, band: eye_gap * 0.48, rings: 3 }); }
                let mc = (p(5) + p(6)) * 0.5; let mn = (n(5) + n(6)).normalize_or(Vec3::NEG_Z);
                loops.push(LoopGuide { kind: LoopKind::Oral, label: "mouth".into(), center: mc.into(), axis: mn.into(), radius: mouth_w * 0.55, band: mouth_w * 0.95, rings: 3 });
                let hr = segs[h].r0.max(segs[h].r1);
                density.push(Zone { label: "face".into(), center: p(4).into(), radius: hr * 1.1, factor: 0.5 });
            }
        }
    }
    FlowPlan { hard_surface: hard, base_edge, loops, limbs, pole_zones, density }
}
