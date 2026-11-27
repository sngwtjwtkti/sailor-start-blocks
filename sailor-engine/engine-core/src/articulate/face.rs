//! Dedicated face system: separate eyeballs with corneal bulges, upper/lower dental arches with
//! gums and a tongue (each a distinct semantic part, rigidly bound to head, jaw or eye joints), and
//! the 52 ARKit shape targets as sparse, landmark-anchored deltas on the skin. Shapes are
//! procedural sculpt-falloff deformers, not artist-sculpted targets.
use super::skeleton::Skeleton;
use crate::canon::geometry_bundle::{Articulation, SemanticPart, ShapeTarget};
use crate::forge::assemble::Forged;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::ops::Range;

pub const ARKIT: [&str; 52] = [
    "eyeBlinkLeft", "eyeLookDownLeft", "eyeLookInLeft", "eyeLookOutLeft", "eyeLookUpLeft", "eyeSquintLeft", "eyeWideLeft",
    "eyeBlinkRight", "eyeLookDownRight", "eyeLookInRight", "eyeLookOutRight", "eyeLookUpRight", "eyeSquintRight", "eyeWideRight",
    "jawForward", "jawLeft", "jawRight", "jawOpen", "mouthClose", "mouthFunnel", "mouthPucker", "mouthLeft", "mouthRight",
    "mouthSmileLeft", "mouthSmileRight", "mouthFrownLeft", "mouthFrownRight", "mouthDimpleLeft", "mouthDimpleRight", "mouthStretchLeft", "mouthStretchRight",
    "mouthRollLower", "mouthRollUpper", "mouthShrugLower", "mouthShrugUpper", "mouthPressLeft", "mouthPressRight",
    "mouthLowerDownLeft", "mouthLowerDownRight", "mouthUpperUpLeft", "mouthUpperUpRight",
    "browDownLeft", "browDownRight", "browInnerUp", "browOuterUpLeft", "browOuterUpRight",
    "cheekPuff", "cheekSquintLeft", "cheekSquintRight", "noseSneerLeft", "noseSneerRight", "tongueOut",
];

#[derive(Debug, Clone, PartialEq)]
pub struct FaceParts { pub rigid: Vec<(Range<u32>, usize)>, pub labels: Vec<String>, pub mouth: Vec3, pub marks: Vec<(String, Vec3)>, pub tongue: Range<u32>, pub lower: Vec<Range<u32>>, pub eyeballs: Vec<(Range<u32>, usize)> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceReport {
    pub channels: usize, pub empty_channels: Vec<String>, pub oral_parts: Vec<String>,
    /// Largest fraction of facial skin vertices any one surface channel moves.
    pub max_spread: f32, pub worst_spread_channel: String,
    /// Worst area-weighted |Δ| left/right ratio over mirrored pairs (1 = perfect).
    pub pair_symmetry: f32, pub jaw_open_chin_drop: f32, pub face_vertices: usize,
}

fn sphere(c: Vec3, rad: Vec3, rings: u32, segs: u32, rot: Quat) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>) {
    let (mut p, mut n, mut ix) = (vec![], vec![], vec![]);
    p.push((c + rot * Vec3::new(0.0, rad.y, 0.0)).into()); n.push((rot * Vec3::Y).into());
    for i in 1..rings { let th = PI * i as f32 / rings as f32; for j in 0..segs { let ph = 2.0 * PI * j as f32 / segs as f32;
        let u = Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
        p.push((c + rot * (u * rad)).into()); n.push((rot * (u / rad).normalize()).into()); } }
    p.push((c + rot * Vec3::new(0.0, -rad.y, 0.0)).into()); n.push((rot * -Vec3::Y).into());
    let last = p.len() as u32 - 1; let at = |i: u32, j: u32| 1 + (i - 1) * segs + j % segs;
    for j in 0..segs { ix.extend([0, at(1, j + 1), at(1, j)]); ix.extend([last, at(rings - 1, j), at(rings - 1, j + 1)]); }
    for i in 1..rings - 1 { for j in 0..segs { let (a, b, c2, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)); ix.extend([a, b, c2, a, c2, d]); } }
    (p, n, ix)
}

fn landmarks(f: &Forged) -> Vec<(String, Vec3)> {
    let names = ["eye.l", "eye.r", "brow.l", "brow.r", "nose_tip", "mouth.l", "mouth.r", "chin", "forehead"];
    let h = f.plan.head.unwrap(); let s = &f.plan.segments[h]; let c = Vec3::from(s.a); let r = s.r0;
    let dflt = [Vec3::new(0.38, 0.12, -0.92), Vec3::new(-0.38, 0.12, -0.92), Vec3::new(0.38, 0.38, -0.85), Vec3::new(-0.38, 0.38, -0.85), Vec3::new(0.0, -0.08, -1.0), Vec3::new(0.25, -0.42, -0.87), Vec3::new(-0.25, -0.42, -0.87), Vec3::new(0.0, -0.75, -0.66), Vec3::new(0.0, 0.65, -0.76)];
    let pc = f.bundle.point_clouds.iter().find(|p| p.name == "face_bed");
    names.iter().enumerate().map(|(i, n)| (n.to_string(), pc.map_or(c + dflt[i] * r, |p| Vec3::from(p.positions[i])))).collect()
}

/// Appends eyeballs, corneas, teeth, gums and tongue to the production mesh as their own parts.
pub fn add_oral_and_eyes(f: &mut Forged, sk: &Skeleton) -> Result<FaceParts, String> {
    let h = f.plan.head.ok_or("no head")?; let jaw = sk.jaw.ok_or("no jaw")?;
    let s = &f.plan.segments[h]; let c = Vec3::from(s.a); let r = s.r0;
    let marks = landmarks(f); let mk = |n: &str| marks.iter().find(|m| m.0 == n).unwrap().1;
    let mouth = (mk("mouth.l") + mk("mouth.r")) * 0.5; let half = (mk("mouth.l") - mk("mouth.r")).length() * 0.5;
    let morph = Some(f.graph.id(crate::canon::graph::Domain::Morphology, &s.name).0);
    let m = f.bundle.mesh.as_mut().ok_or("bundle has no production mesh")?;
    let mut rigid = vec![]; let mut labels = vec![]; let mut lower = vec![]; let mut eyeballs = vec![];
    let mut tongue = 0..0;
    let mut add = |m: &mut crate::canon::geometry_bundle::ProductionMesh, parts: &mut Vec<SemanticPart>, label: &str, mat: &str, geo: Vec<(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>)>, joint: usize, tags: &[&str]| -> Range<u32> {
        let part = parts.len() as u32; parts.push(SemanticPart { label: label.into(), morph_node: morph.clone(), tags: tags.iter().map(|t| t.to_string()).collect() });
        let mi = match m.materials.iter().position(|x| x == mat) { Some(i) => i, None => { m.materials.push(mat.into()); m.materials.len() - 1 } } as u32;
        let start = m.positions.len() as u32;
        for (p, n, ix) in geo { let base = m.positions.len() as u32; let k = p.len();
            m.positions.extend(p); m.normals.extend(n); if !m.uvs.is_empty() { m.uvs.extend(std::iter::repeat([0.5, 0.5]).take(k)); }
            for t in ix.chunks(3) { m.indices.extend(t.iter().map(|i| i + base)); m.triangle_parts.push(part); m.triangle_materials.push(mi); } }
        let rng = start..m.positions.len() as u32; rigid.push((rng.clone(), joint)); labels.push(label.to_string()); rng
    };
    let parts = &mut f.bundle.parts;
    for (k, side) in ["l", "r"].iter().enumerate() {
        let e = &sk.joints[sk.eyes[k]]; let er = e.radius; let fwd = (e.tail - e.head).normalize_or_zero();
        let rot = Quat::from_rotation_arc(Vec3::Y, -fwd);
        let ball = add(m, parts, &format!("eyeball.{side}"), "eye", vec![sphere(e.head, Vec3::splat(er), 16, 24, rot)], sk.eyes[k], &["eye", "optical"]);
        eyeballs.push((ball, sk.eyes[k]));
        add(m, parts, &format!("cornea.{side}"), "cornea", vec![sphere(e.head + fwd * er * 0.52, Vec3::new(er * 0.56, er * 0.56, er * 0.56), 10, 20, rot)], sk.eyes[k], &["eye", "cornea", "refractive"]);
    }
    let inside = (c - mouth).normalize_or_zero(); let ac = mouth + inside * (half * 1.05);
    let arch = |y: f32, size: f32| -> Vec<(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>)> { (0..14).map(|i| { let a = -1.7 + 3.4 * i as f32 / 13.0;
        let p = ac + Vec3::new(a.sin() * half * 0.95, y, -a.cos() * half * 0.95); sphere(p, Vec3::new(size, size * 1.3, size * 0.8), 5, 8, Quat::from_rotation_y(-a)) }).collect() };
    let gum = |y: f32| -> Vec<(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>)> { (0..10).map(|i| { let a = -1.7 + 3.4 * i as f32 / 9.0;
        let p = ac + Vec3::new(a.sin() * half * 0.95, y, -a.cos() * half * 0.95); sphere(p, Vec3::new(half * 0.24, r * 0.035, half * 0.18), 5, 8, Quat::from_rotation_y(-a)) }).collect() };
    let (ty, ts) = (r * 0.035, half * 0.11);
    add(m, parts, "teeth.upper", "teeth", arch(ty, ts), h, &["oral", "teeth"]);
    add(m, parts, "gums.upper", "gum", gum(ty + ts * 1.4), h, &["oral", "gum"]);
    lower.push(add(m, parts, "teeth.lower", "teeth", arch(-ty, ts), jaw, &["oral", "teeth"]));
    lower.push(add(m, parts, "gums.lower", "gum", gum(-ty - ts * 1.4), jaw, &["oral", "gum"]));
    tongue = add(m, parts, "tongue", "tongue", vec![sphere(ac + Vec3::new(0.0, -ty - ts * 0.6, half * 0.25), Vec3::new(half * 0.6, r * 0.05, half * 0.9), 8, 14, Quat::IDENTITY)], jaw, &["oral", "tongue"]);
    lower.push(tongue.clone());
    let _ = &mut tongue;
    Ok(FaceParts { rigid, labels, mouth, marks, tongue, lower, eyeballs })
}

struct Feat { anchor: Vec3, rad: f32, disp: Vec3, pinch: f32 }
enum Kind { Surface(Vec<Feat>), JawRotate(f32), JawShift(Vec3), Tongue(Vec3) }

fn mirror(n: &str) -> String { n.replace("Left", "\u{0}").replace("Right", "Left").replace('\u{0}', "Right") }

pub fn shapes(f: &Forged, sk: &Skeleton, a: &mut Articulation, fp: &FaceParts) -> Result<FaceReport, String> {
    let h = f.plan.head.unwrap(); let jaw = sk.jaw.unwrap(); let r = f.plan.segments[h].r0;
    let m = f.bundle.mesh.as_ref().unwrap(); let rigid_end = fp.rigid.iter().map(|x| x.0.start).min().unwrap_or(m.positions.len() as u32) as usize;
    let mk = |n: &str| fp.marks.iter().find(|m| m.0 == n).unwrap().1;
    let wof = |v: usize, j: usize| (0..4).filter(|&k| a.influences[v][k] as usize == j).map(|k| a.weights[v][k]).sum::<f32>();
    let face: Vec<usize> = (0..rigid_end).filter(|&v| wof(v, h) + wof(v, jaw) >= 0.5).collect();
    let mo = fp.mouth;
    let sided = |side: &str, x: f32| -> Vec<(&'static str, Kind)> {
        let e = mk(&format!("eye.{side}")); let b = mk(&format!("brow.{side}")); let ml = mk(&format!("mouth.{side}")); let n = mk("nose_tip");
        let v = |x0: f32, y: f32, z: f32| Vec3::new(x0 * x, y, z) * r;
        let s = |anchor: Vec3, rad: f32, disp: Vec3| Kind::Surface(vec![Feat { anchor, rad, disp, pinch: 0.0 }]);
        vec![
            ("eyeBlink", s(e + v(0.0, 0.07, 0.0), 0.12, v(0.0, -0.09, 0.0))), ("eyeLookDown", s(e + v(0.0, 0.06, 0.0), 0.12, v(0.0, -0.025, 0.0))),
            ("eyeLookIn", s(e, 0.13, v(-0.015, 0.0, 0.0))), ("eyeLookOut", s(e, 0.13, v(0.015, 0.0, 0.0))), ("eyeLookUp", s(e + v(0.0, 0.06, 0.0), 0.12, v(0.0, 0.025, 0.0))),
            ("eyeSquint", s(e + v(0.0, -0.07, 0.0), 0.12, v(0.0, 0.04, 0.0))), ("eyeWide", s(e + v(0.0, 0.08, 0.0), 0.12, v(0.0, 0.04, -0.005))),
            ("mouthSmile", s(ml, 0.14, v(0.03, 0.05, 0.02))), ("mouthFrown", s(ml, 0.14, v(0.0, -0.05, 0.0))), ("mouthDimple", s(ml, 0.1, v(0.02, 0.0, 0.03))),
            ("mouthStretch", s(ml, 0.14, v(0.04, -0.02, 0.0))), ("mouthPress", s(ml + v(-0.08, 0.0, 0.0), 0.1, v(0.0, 0.0, 0.015))),
            ("mouthLowerDown", s(ml + v(-0.1, -0.05, 0.0), 0.1, v(0.0, -0.04, 0.0))), ("mouthUpperUp", s(ml + v(-0.1, 0.05, 0.0), 0.1, v(0.0, 0.04, 0.0))),
            ("browDown", s(b, 0.15, v(-0.01, -0.04, 0.0))), ("browOuterUp", s(b + v(0.1, 0.0, 0.0), 0.13, v(0.0, 0.05, 0.0))),
            ("cheekSquint", s(e + v(0.05, -0.18, 0.0), 0.13, v(0.0, 0.035, -0.01))), ("noseSneer", s(n + v(0.06, 0.1, 0.05), 0.1, v(0.0, 0.03, 0.0))),
        ]
    };
    let s = |anchor: Vec3, rad: f32, disp: Vec3, pinch: f32| Kind::Surface(vec![Feat { anchor, rad, disp: disp * r, pinch }]);
    let mut list: Vec<(String, Kind)> = vec![];
    for (n, k) in sided("l", 1.0) { list.push((format!("{n}Left"), k)); }
    for (n, k) in sided("r", -1.0) { list.push((format!("{n}Right"), k)); }
    let cheek = |x: f32| Feat { anchor: mk(if x > 0.0 { "mouth.l" } else { "mouth.r" }) + Vec3::new(0.1 * x, 0.08, 0.0) * r, rad: 0.16, disp: Vec3::new(0.03 * x, 0.0, -0.01) * r, pinch: 0.0 };
    let bi = (mk("brow.l") + mk("brow.r")) * 0.5;
    list.extend([
        ("jawOpen".to_string(), Kind::JawRotate(-0.35)), ("jawForward".into(), Kind::JawShift(Vec3::new(0.0, 0.0, -0.05) * r)),
        ("jawLeft".into(), Kind::JawShift(Vec3::new(0.04, 0.0, 0.0) * r)), ("jawRight".into(), Kind::JawShift(Vec3::new(-0.04, 0.0, 0.0) * r)),
        ("mouthClose".into(), s(mo + Vec3::new(0.0, -0.04, 0.0) * r, 0.12, Vec3::new(0.0, 0.03, 0.0), 0.0)), ("mouthFunnel".into(), s(mo, 0.14, Vec3::new(0.0, 0.0, -0.03), 0.15)),
        ("mouthPucker".into(), s(mo, 0.16, Vec3::new(0.0, 0.0, -0.02), 0.35)), ("mouthLeft".into(), s(mo, 0.2, Vec3::new(0.04, 0.0, 0.0), 0.0)), ("mouthRight".into(), s(mo, 0.2, Vec3::new(-0.04, 0.0, 0.0), 0.0)),
        ("mouthRollLower".into(), s(mo + Vec3::new(0.0, -0.05, 0.0) * r, 0.09, Vec3::new(0.0, 0.01, 0.02), 0.0)), ("mouthRollUpper".into(), s(mo + Vec3::new(0.0, 0.05, 0.0) * r, 0.09, Vec3::new(0.0, -0.01, 0.02), 0.0)),
        ("mouthShrugLower".into(), s(mo + Vec3::new(0.0, -0.09, 0.0) * r, 0.12, Vec3::new(0.0, 0.03, 0.0), 0.0)), ("mouthShrugUpper".into(), s(mo + Vec3::new(0.0, 0.07, 0.0) * r, 0.1, Vec3::new(0.0, 0.02, 0.0), 0.0)),
        ("browInnerUp".into(), s(bi, 0.16, Vec3::new(0.0, 0.05, 0.0), 0.0)), ("cheekPuff".into(), Kind::Surface(vec![cheek(1.0), cheek(-1.0)])),
        ("tongueOut".into(), Kind::Tongue(Vec3::new(0.0, -0.02, -0.25) * r)),
    ]);
    let jh = sk.joints[jaw].head;
    let mut out = vec![]; let (mut spread, mut worst) = (0.0f32, String::new());
    for (name, k) in &list {
        let mut d: Vec<(u32, Vec3)> = vec![];
        match k {
            Kind::Surface(fs) => { for &v in &face { let p = Vec3::from(m.positions[v]); let mut acc = Vec3::ZERO;
                for ft in fs { let q = (p - ft.anchor).length() / (ft.rad * r); if q > 2.5 { continue; } let w = (-q * q * 1.5).exp(); let mut pin = (ft.anchor - p) * ft.pinch; pin.y *= 0.3; pin.z = 0.0; acc += (ft.disp + pin) * w; }
                if acc.length() > 1e-5 * r { d.push((v as u32, acc)); } }
                let fr = d.len() as f32 / face.len().max(1) as f32; if fr > spread { spread = fr; worst = name.clone(); } }
            Kind::JawRotate(ang) => { let q = Quat::from_axis_angle(Vec3::X, *ang);
                for v in 0..m.positions.len() { let w = if fp.lower.iter().any(|rg| rg.contains(&(v as u32))) { 1.0 } else if v < rigid_end { wof(v, jaw) } else { 0.0 };
                    if w > 1e-3 { let p = Vec3::from(m.positions[v]); let dd = (q * (p - jh) + jh - p) * w; if dd.length() > 1e-6 { d.push((v as u32, dd)); } } } }
            Kind::JawShift(t) => { for v in 0..m.positions.len() { let w = if fp.lower.iter().any(|rg| rg.contains(&(v as u32))) { 1.0 } else if v < rigid_end { wof(v, jaw) } else { 0.0 }; if w > 1e-3 { d.push((v as u32, *t * w)); } } }
            Kind::Tongue(t) => { for v in fp.tongue.clone() { let p = Vec3::from(m.positions[v as usize]); let front = ((jh.z + r - p.z) / r).clamp(0.2, 1.0); d.push((v, *t * front)); } }
        }
        out.push(ShapeTarget { channel: name.clone(), indices: d.iter().map(|x| x.0).collect(), deltas: d.iter().map(|x| x.1.into()).collect() });
    }
    let ord = |n: &str| ARKIT.iter().position(|x| *x == n).unwrap_or(99); out.sort_by_key(|s| ord(&s.channel));
    // Area-weighted displacement integral: independent of how densely the mesher sampled each side.
    let mut area = vec![0.0f32; m.positions.len()];
    for t in m.indices.chunks(3) { let (p0, p1, p2) = (Vec3::from(m.positions[t[0] as usize]), Vec3::from(m.positions[t[1] as usize]), Vec3::from(m.positions[t[2] as usize])); let ar = (p1 - p0).cross(p2 - p0).length() / 6.0; for &v in t { area[v as usize] += ar; } }
    let mag = |s: &ShapeTarget| s.indices.iter().zip(&s.deltas).map(|(&i, d)| Vec3::from(*d).length() * area[i as usize]).sum::<f32>();
    let mut sym = 1.0f32;
    for s in out.iter().filter(|s| s.channel.ends_with("Left")) { if let Some(o) = out.iter().find(|o| o.channel == mirror(&s.channel)) { let (x, y) = (mag(s), mag(o)); if x.max(y) > 0.0 { sym = sym.min(x.min(y) / x.max(y)); } } }
    let jo = out.iter().find(|s| s.channel == "jawOpen").unwrap(); let chin = mk("chin");
    let cv = (0..rigid_end).min_by(|&x, &y| (Vec3::from(m.positions[x]) - chin).length().partial_cmp(&(Vec3::from(m.positions[y]) - chin).length()).unwrap());
    let drop = cv.and_then(|cv| jo.indices.iter().position(|&i| i as usize == cv).map(|k| -jo.deltas[k][1] / r)).unwrap_or(0.0);
    let empty = out.iter().filter(|s| s.indices.is_empty()).map(|s| s.channel.clone()).collect();
    let rep = FaceReport { channels: out.len(), empty_channels: empty, oral_parts: fp.labels.clone(), max_spread: spread, worst_spread_channel: worst, pair_symmetry: sym, jaw_open_chin_drop: drop, face_vertices: face.len() };
    a.shapes = out; Ok(rep)
}
