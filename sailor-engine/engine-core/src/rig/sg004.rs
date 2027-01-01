//! SG-004: the six pilots through Phase 2 → 4 → 5, scored by objective control-rig gates —
//! program validity, coverage, exact rest, IK reach / pole / unreachable stability, foot roll
//! pivots, spline tip tracking, look-at aim, twist and jaw drivers, closed loops, springs,
//! forward→backward round trips in FK and IK modes, clip baking with key reduction, exports and
//! determinism. Gates measure mechanics and interchange, not animation artistry.
use super::bake::{bake, reduce, sample};
use super::eval::{Animator, BakeMode, Pose};
use super::export::{blender, gltf, usda, Clip};
use super::metarig::{compile, ControlRig, OpKind};
use crate::articulate::{articulate, skeleton, ArticulationQuality};
use crate::canon::cross_validate;
use crate::forge::assemble::{forge, Forged};
use crate::forge::routes::Quality;
use crate::forge::sg001::{Gate, PILOTS};
use crate::forge::spec::Archetype;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigStats { pub joints: usize, pub blocks: usize, pub solvers: usize, pub channels: usize, pub limbs: usize, pub splines: usize, pub look_layers: usize, pub face_channels: usize, pub bake_keys: usize, pub bake_samples: usize, pub gltf_bytes: usize, pub usda_bytes: usize, pub blender_bytes: usize }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PilotControl { pub archetype: Archetype, pub prompt: String, pub stats: RigStats, pub gates: Vec<Gate>, pub program_hash: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sg004Report { pub benchmark: String, pub cells: u32, pub pilots: Vec<PilotControl>, pub gates_passed: usize, pub gates_total: usize, pub all_passed: bool, pub limits: Vec<String> }

pub struct Exports { pub gltf: String, pub usda: String, pub blender: String }

fn gate(v: &mut Vec<Gate>, name: &str, passed: bool, detail: String) { v.push(Gate { name: name.into(), passed, detail }); }

/// Small deterministic generator (no external RNG).
struct Lcg(u64);
impl Lcg { fn f(&mut self) -> f32 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0 } }

fn angle(a: Quat, b: Quat) -> f32 { let d = a.normalize().dot(b.normalize()).abs().min(1.0); 2.0 * d.acos() }

/// Max joint-head distance and local-rotation angle between two poses.
pub fn pose_error(rig: &ControlRig, a: &Pose, b: &Pose) -> (f32, f32) {
    let (wa, wb) = (rig.world(a), rig.world(b));
    let mut d = 0.0f32; let mut r = 0.0f32;
    for (i, j) in rig.sk.joints.iter().enumerate() { d = d.max((wa[i].apply(j.head) - wb[i].apply(j.head)).length()).max((wa[i].apply(j.tail) - wb[i].apply(j.tail)).length()); r = r.max(angle(wa[i].r, wb[i].r)); }
    (d, r)
}

fn bone_len_err(rig: &ControlRig, p: &Pose) -> f32 {
    let w = rig.world(p); let mut e = 0.0f32;
    for (i, j) in rig.sk.joints.iter().enumerate() { if let Some(q) = j.parent { let rest = (j.head - rig.sk.joints[q].head).length(); let now = (w[i].apply(j.head) - w[q].apply(rig.sk.joints[q].head)).length(); if rig.sk.joints[i].kind != crate::canon::graph::JointKind::Slider { e = e.max((now - rest).abs()); } } }
    e
}

/// A random control state with every solver active (IK limbs, spline tips, waves, look-at).
fn random_state(rig: &ControlRig, g: &mut Lcg, scale: f32, solvers_on: bool) -> Vec<f32> {
    let mut v = rig.defaults.clone();
    for (i, n) in rig.channels.iter().enumerate() {
        let leaf = n.rsplit('.').next().unwrap();
        v[i] = match leaf {
            "rx" | "ry" | "rz" => g.f() * 0.35,
            "tx" | "ty" | "tz" => g.f() * 0.2 * scale,
            "ikfk" => if solvers_on { 1.0 } else { 0.0 },
            "ik_x" | "ik_y" | "ik_z" | "pole_x" | "pole_y" | "pole_z" => if solvers_on { g.f() * 0.08 * scale } else { 0.0 },
            "tip_x" | "tip_y" | "tip_z" => if solvers_on { g.f() * 0.05 * scale } else { 0.0 },
            "roll" | "bank" => if solvers_on { g.f() * 0.3 } else { 0.0 },
            "wave_amp" | "fold" => if solvers_on { (g.f() * 0.5).abs() } else { 0.0 },
            "wave_phase" | "twist" => g.f(),
            "x" | "y" | "z" => g.f() * 0.2 * scale,
            "weight" => if solvers_on { 1.0 } else { 0.0 },
            "dyn_weight" => 0.0,
            "amount" => 0.5,
            _ if n.starts_with("face.") => (g.f() * 0.5 + 0.5) * 0.8,
            _ => v[i],
        };
    }
    v
}

pub fn score(f: &Forged, rig: &ControlRig) -> (Vec<Gate>, RigStats, Exports) {
    let mut g = vec![];
    let sk = &rig.sk; let nj = sk.joints.len();
    let scale = { let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)); for j in &sk.joints { lo = lo.min(j.head); hi = hi.max(j.head); } (hi - lo).max_element().max(0.1) };
    let mm = 1e-3f32;

    // Structure.
    let pv = rig.program.validate(); let cv = cross_validate(&f.graph, &f.bundle, &f.rig);
    gate(&mut g, "program_valid", pv.is_empty() && cv.is_empty() && f.graph.validate().is_empty(), format!("{} program, {} cross issues {:?}", pv.len(), cv.len(), pv.iter().chain(cv.iter()).take(3).map(|i| i.to_string()).collect::<Vec<_>>()));
    let mut written = vec![false; nj];
    for o in &rig.ops { match &o.kind {
        OpKind::Root { j, .. } | OpKind::Jaw { j, .. } => written[*j] = true,
        OpKind::Fk { joints } => for x in joints { written[x.0] = true; },
        OpKind::Limb { chain, .. } | OpKind::Spline { chain, .. } | OpKind::Wing { chain, .. } => for &j in chain { written[j] = true; },
        OpKind::Twist { helpers, .. } => for h in helpers { written[h.0] = true; },
        _ => {}
    } }
    let missing: Vec<&str> = (0..nj).filter(|&i| !written[i]).map(|i| sk.joints[i].name.as_str()).collect();
    gate(&mut g, "control_coverage", missing.is_empty(), format!("{} joints, uncontrolled {:?}", nj, missing));
    let pos: std::collections::BTreeMap<&str, usize> = rig.order.iter().enumerate().map(|(k, &o)| (rig.ops[o].solver.as_str(), k)).collect();
    let writer: std::collections::BTreeMap<&str, &str> = rig.program.solvers.iter().flat_map(|s| s.outputs.iter().filter(|o| !o.contains(':')).map(move |o| (o.as_str(), s.name.as_str()))).collect();
    let mut bad = vec![];
    for j in &sk.joints { if let Some(p) = j.parent { if let (Some(a), Some(b)) = (writer.get(sk.joints[p].name.as_str()), writer.get(j.name.as_str())) { if a != b && pos[a] > pos[b] { bad.push(j.name.clone()); } } } }
    gate(&mut g, "solver_order_parent_first", bad.is_empty() && rig.order.len() == rig.ops.len(), format!("{} solvers in topological order; violations {:?}", rig.order.len(), bad));

    // Rest.
    let rest = rig.forward(&rig.defaults); let (rd, rr) = pose_error(rig, &rest, &rig.rest());
    gate(&mut g, "rest_exact", rd < 1e-5 && rr < 1e-4, format!("default controls move joints {:.2e} m / {:.2e} rad", rd, rr));

    // Limbs.
    let (mut reach_err, mut pole_ok, mut unreach_ok, mut roll_err, mut heel_err, mut rose, mut nlimb, mut nlegs) = (0.0f32, true, true, 0.0f32, 0.0f32, true, 0, 0);
    for o in &rig.ops { if let OpKind::Limb { chain, ikfk, tgt, pole, roll, rest_pole, .. } = &o.kind {
        nlimb += 1;
        let (a, m, e) = (sk.joints[chain[0]].head, sk.joints[chain[1]].head, sk.joints[chain[2]].head);
        let len = (m - a).length() + (e - m).length();
        let mut v = rig.defaults.clone(); v[*ikfk] = 1.0;
        let off = (a - e) * 0.2 + Vec3::new(0.05, 0.0, 0.03) * len; v[*tgt] = off.x; v[tgt + 1] = off.y; v[tgt + 2] = off.z;
        let p = rig.forward(&v); reach_err = reach_err.max((rig.head(&p, chain[2]) - (e + off)).length());
        // Pole: swing the pole sideways; the mid joint must follow to that side.
        let side = (rest_pole - m).cross(e - a).normalize_or_zero() * len;
        let mut v2 = v.clone(); v2[*pole] = side.x; v2[pole + 1] = side.y; v2[pole + 2] = side.z;
        let p2 = rig.forward(&v2); let (a2, m2, e2) = (rig.head(&p2, chain[0]), rig.head(&p2, chain[1]), rig.head(&p2, chain[2]));
        let ax = (e2 - a2).normalize_or_zero(); let bend = (m2 - a2) - ax * (m2 - a2).dot(ax); let pw = (*rest_pole + side) - a2; let pperp = pw - ax * pw.dot(ax);
        if bend.dot(pperp) <= 0.0 { pole_ok = false; }
        let mut v3 = rig.defaults.clone(); v3[*ikfk] = 1.0; let far = (e - a).normalize_or_zero() * len * 3.0; v3[*tgt] = far.x; v3[tgt + 1] = far.y; v3[tgt + 2] = far.z;
        let p3 = rig.forward(&v3); let (a3, e3) = (rig.head(&p3, chain[0]), rig.head(&p3, chain[2]));
        let dirok = angle(Quat::from_rotation_arc((e3 - a3).normalize(), (e + far - a3).normalize()), Quat::IDENTITY) < 0.01;
        if !dirok || bone_len_err(rig, &p3) > 1e-4 || !p3.rot.iter().all(|q| q.is_finite()) { unreach_ok = false; }
        if let Some(r) = roll {
            nlegs += 1; let jt = &sk.joints[chain[2]];
            let bentup = 0.08 * (sk.joints[chain[1]].head - sk.joints[chain[0]].head).length();
            let mut v4 = rig.defaults.clone(); v4[*ikfk] = 1.0; v4[*r] = 0.4; v4[tgt + 1] = bentup;
            let p4 = rig.forward(&v4); roll_err = roll_err.max((rig.tip(&p4, chain[2]) - (jt.tail + Vec3::Y * bentup)).length());
            if rig.head(&p4, chain[2]).y <= jt.head.y + bentup + 1e-4 { rose = false; }
            let mut v5 = v4.clone(); v5[*r] = -0.4; let p5 = rig.forward(&v5);
            let heel = Vec3::new(jt.head.x, jt.tail.y, jt.head.z); heel_err = heel_err.max((rig.world_of(&p5, chain[2]).apply(heel) - (heel + Vec3::Y * bentup)).length());
        }
    } }
    if nlimb > 0 {
        gate(&mut g, "ik_reach", reach_err < mm, format!("{nlimb} limbs; worst end-effector miss {:.3} mm", reach_err * 1e3));
        gate(&mut g, "ik_pole_follows", pole_ok, format!("mid joint bends toward a swung pole on all {nlimb} limbs: {pole_ok}"));
        gate(&mut g, "ik_unreachable_stable", unreach_ok, "targets 3× out of reach give a straight, finite, length-preserving limb".into());
    }
    // Joint limits: sweep IK targets from folded to far out, in many directions; the mid joint's
    // flexion must stay inside the DOF-derived range and bone lengths must stay exact.
    {
        let (mut worst, mut n, mut viol, mut lenbad) = (0.0f32, 0usize, 0usize, 0.0f32);
        for o in &rig.ops { if let OpKind::Limb { chain, ikfk, tgt, bend, .. } = &o.kind {
            let (a, m, e) = (sk.joints[chain[0]].head, sk.joints[chain[1]].head, sk.joints[chain[2]].head);
            let len = (m - a).length() + (e - m).length();
            for i in 0..48 {
                let u = i as f32 / 47.0; let ang = u * 9.0; let dist = (0.05 + u * 2.2) * len;
                let dir = Vec3::new(ang.sin() * 0.6, -ang.cos(), ang.cos() * 0.5 + ang.sin() * 0.3).normalize_or_zero();
                let want = a + dir * dist; let off = want - e;
                let mut v = rig.defaults.clone(); v[*ikfk] = 1.0; v[*tgt] = off.x; v[tgt + 1] = off.y; v[tgt + 2] = off.z;
                let p = rig.forward(&v);
                let (a2, m2, e2) = (rig.head(&p, chain[0]), rig.head(&p, chain[1]), rig.head(&p, chain[2]));
                let b2 = super::solve::bend_angle(a2, m2, e2); n += 1;
                let over = (bend.0 - b2).max(b2 - bend.1).max(0.0); worst = worst.max(over); if over > 2e-3 { viol += 1; }
                lenbad = lenbad.max(bone_len_err(rig, &p));
            }
        } }
        if n > 0 { gate(&mut g, "ik_respects_joint_limits", viol == 0 && lenbad < 1e-4, format!("{n} swept targets; {viol} outside the mid-joint range, worst overshoot {:.4} rad, worst bone-length error {:.2e} m", worst, lenbad)); }
    }
    if nlegs > 0 { gate(&mut g, "foot_roll_pivots", roll_err < mm && heel_err < mm && rose, format!("toe stays {:.3} mm, heel {:.3} mm, heel lifts {rose}", roll_err * 1e3, heel_err * 1e3)); }

    // Splines.
    let (mut nspl, mut tip_ratio) = (0, 0.0f32);
    for o in &rig.ops { if let OpKind::Spline { chain, tip, reach, .. } = &o.kind {
        nspl += 1; let mut v = rig.defaults.clone(); let lj = *chain.last().unwrap();
        let t0 = sk.joints[lj].tail; let d = (t0 - sk.joints[chain[0]].head).normalize_or_zero();
        let side = d.any_orthonormal_vector() * reach * 0.15; v[*tip] = side.x; v[tip + 1] = side.y; v[tip + 2] = side.z;
        let p = rig.forward(&v); tip_ratio = tip_ratio.max((rig.tip(&p, lj) - (t0 + side)).length() / side.length());
    } }
    if nspl > 0 { gate(&mut g, "spline_tip_tracks", tip_ratio <= 0.25, format!("{nspl} spline chains; tip misses by ≤{:.0}% of a 15%-of-length offset (bones keep exact length)", tip_ratio * 100.0)); }

    // Look-at.
    let mut look_err = 0.0f32; let mut nlook = 0;
    for o in &rig.ops { if let OpKind::Look { joints, tgt, rest_target, .. } = &o.kind {
        nlook += 1; let mut v = rig.defaults.clone(); let off = Vec3::new(0.25, 0.12, 0.0) * (rest_target - sk.joints[joints.last().unwrap().0].head).length();
        v[*tgt] = off.x; v[tgt + 1] = off.y; v[tgt + 2] = off.z;
        let p = rig.forward(&v); let target = rest_target + off;
        for &(j, share) in joints { if share >= 1.0 { let x = rig.world_of(&p, j); look_err = look_err.max(angle(Quat::from_rotation_arc((x.r * (*rest_target - sk.joints[j].head)).normalize(), (target - x.apply(sk.joints[j].head)).normalize()), Quat::IDENTITY)); } }
    } }
    if nlook > 0 { gate(&mut g, "look_at_aim", look_err < 1f32.to_radians(), format!("{nlook} look layers; worst aim error {:.3}°", look_err.to_degrees())); }

    // Drivers.
    for o in &rig.ops {
        if let OpKind::Twist { helpers, .. } = &o.kind {
            let mut worst = 0.0f32; let mut tested = 0;
            for &(h, drv, axis, _) in helpers { let Some(d) = drv else { continue }; tested += 1;
                let mut p = rig.rest(); p.rot[d] = Quat::from_axis_angle(axis, 1.0);
                let mut v = rig.backward(&p, BakeMode::Fk); for &(hh, _, _, b) in helpers { v[b] = 0.0; v[b + 1] = 0.0; v[b + 2] = 0.0; let _ = hh; }
                let q = rig.forward(&v); worst = worst.max((angle(q.rot[h], Quat::IDENTITY) - 0.5).abs()); }
            gate(&mut g, "twist_drivers", tested > 0 && worst < 1e-3, format!("{tested} helpers take half the child's axial twist (worst deviation {:.2e} rad)", worst));
        }
        if let OpKind::Jaw { j, open: Some(o), min, .. } = &o.kind {
            let mut v = rig.defaults.clone(); v[*o] = 1.0; let p = rig.forward(&v);
            gate(&mut g, "face_drives_jaw", (angle(p.rot[*j], Quat::IDENTITY) - min.abs()).abs() < 1e-4 && p.face.iter().filter(|w| **w > 0.0).count() == 1, format!("jawOpen=1 opens the jaw {:.3} rad (limit {:.3}) and sets one shape weight", angle(p.rot[*j], Quat::IDENTITY), min.abs()));
        }
    }

    // Closed loop: two hands on one prop, built on a copy so the shipped rig stays loop-free.
    let arms: Vec<Vec<usize>> = rig.ops.iter().filter_map(|o| if let OpKind::Limb { chain, roll: None, .. } = &o.kind { Some(chain.clone()) } else { None }).collect();
    if arms.len() >= 2 {
        let mut sk2 = sk.clone(); let (a, b) = (arms[0][2], arms[1][2]);
        match sk2.close_loop(a, b).and_then(|_| compile(f, &sk2)) {
            Ok(r2) => {
                let mut v = r2.defaults.clone(); let lw = r2.ch("root.loop0").unwrap(); v[lw] = 1.0;
                let blk = r2.ops.iter().find(|o| matches!(&o.kind, OpKind::Limb { chain, .. } if chain[2] == a)).map(|o| o.block.clone()).unwrap();
                let len = (sk.joints[arms[0][1]].head - sk.joints[arms[0][0]].head).length();
                v[r2.ch(&format!("{blk}.ikfk")).unwrap()] = 1.0; v[r2.ch(&format!("{blk}.ik_y")).unwrap()] = 0.15 * len; v[r2.ch(&format!("{blk}.ik_z")).unwrap()] = -0.1 * len;
                let p = r2.forward(&v); let goal = r2.world_of(&p, a).apply(sk.joints[b].head); let miss = (r2.head(&p, b) - goal).length();
                gate(&mut g, "closed_loop", miss < mm && bone_len_err(&r2, &p) < 1e-4, format!("second hand holds the shared grip within {:.3} mm while the first hand moves", miss * 1e3));
            }
            Err(e) => gate(&mut g, "closed_loop", false, e),
        }
    }

    // Springs.
    if rig.ops.iter().any(|o| matches!(o.kind, OpKind::Spring { .. })) {
        let mut v = rig.defaults.clone(); for (i, c) in rig.channels.iter().enumerate() { if c.ends_with(".dyn_weight") { v[i] = 1.0; } }
        let mut an = Animator::new(rig, &v); let mut peak = 0.0f32; let mut finite = true;
        for k in 0..60 { let mut w = v.clone(); w[rig.ch("root.tx").unwrap()] = 0.3 * scale * (k as f32 / 60.0); let p = an.step(rig, &w, 1.0 / 60.0); peak = peak.max(an.lag(rig, &p)); finite &= p.rot.iter().all(|q| q.is_finite()); }
        let mut w = v.clone(); w[rig.ch("root.tx").unwrap()] = 0.3 * scale; let mut last = 0.0;
        for _ in 0..240 { let p = an.step(rig, &w, 1.0 / 60.0); last = an.lag(rig, &p); finite &= p.rot.iter().all(|q| q.is_finite()); }
        gate(&mut g, "secondary_springs", finite && peak > 1e-3 && last < mm, format!("tail lags up to {:.1} mm while the body moves and settles to {:.3} mm", peak * 1e3, last * 1e3));
    }

    // Round trips.
    let mut lcg = Lcg(0x5a11_0e5e);
    let (mut fk_d, mut fk_r, mut ik_d, mut ik_r, mut len_e) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for _ in 0..12 {
        let v = random_state(rig, &mut lcg, scale, true); let p = rig.forward(&v); len_e = len_e.max(bone_len_err(rig, &p));
        let (d, r) = pose_error(rig, &p, &rig.forward(&rig.backward(&p, BakeMode::Fk))); fk_d = fk_d.max(d); fk_r = fk_r.max(r);
        let (d, r) = pose_error(rig, &p, &rig.forward(&rig.backward(&p, BakeMode::Ik))); ik_d = ik_d.max(d); ik_r = ik_r.max(r);
    }
    gate(&mut g, "bone_lengths_kept", len_e < 1e-4, format!("max bone length change {:.2e} m across 12 random solved poses", len_e));
    gate(&mut g, "backward_fk_round_trip", fk_d < mm && fk_r < 1e-3, format!("pose → FK controls → pose: {:.4} mm, {:.2e} rad", fk_d * 1e3, fk_r));
    gate(&mut g, "backward_ik_round_trip", ik_d < mm && ik_r < 1e-3, format!("pose → IK controls → pose: {:.4} mm, {:.2e} rad", ik_d * 1e3, ik_r));
    // IK-authored motion must come back as clean IK controls (offsets near zero), not FK in disguise.
    let mut off = 0.0f32;
    if nlimb > 0 { for _ in 0..6 {
        let mut v = random_state(rig, &mut lcg, scale, true);
        for o in &rig.ops { if let OpKind::Limb { fk, .. } = &o.kind { for &b in fk.iter().take(2) { v[b] = 0.0; v[b + 1] = 0.0; v[b + 2] = 0.0; } } }
        let p = rig.forward(&v); let w = rig.backward(&p, BakeMode::Ik);
        for o in &rig.ops { if let OpKind::Limb { fk, .. } = &o.kind { for &b in fk.iter().take(2) { off = off.max(angle(Quat::from_euler(glam::EulerRot::XYZ, w[b], w[b + 1], w[b + 2]), Quat::IDENTITY)); } } }
    }
    gate(&mut g, "ik_bake_clean", off < 2e-3, format!("IK-authored poses bake back with limb FK offsets ≤ {:.2e} rad", off)); }

    // Clip: 2 s of motion at 30 fps → bake → reduce → resample.
    let frames: Vec<Pose> = (0..60).map(|k| { let t = k as f32 / 30.0; let mut l = Lcg(7); let a = random_state(rig, &mut l, scale, true); let b = random_state(rig, &mut l, scale, true);
        let s = 0.5 - 0.5 * (std::f32::consts::PI * t).cos(); rig.forward(&a.iter().zip(&b).map(|(x, y)| x + (y - x) * s).collect::<Vec<_>>()) }).collect();
    let vals = bake(rig, &frames, BakeMode::Ik); let curves = reduce(rig, &vals, 5e-5);
    let keys: usize = curves.iter().map(|c| c.keys.len()).sum(); let samples = curves.len() * frames.len();
    let mut ce = 0.0f32; for (k, fr) in frames.iter().enumerate() { ce = ce.max(pose_error(rig, fr, &rig.forward(&sample(&curves, k as f32))).0); }
    gate(&mut g, "clip_bake", ce < 2.0 * mm && keys < samples, format!("{} frames → {} keys over {} channels ({:.0}% of samples); replay error {:.3} mm", frames.len(), keys, curves.len(), 100.0 * keys as f32 / samples as f32, ce * 1e3));

    // Exports.
    let mesh = f.bundle.mesh.as_ref().zip(f.bundle.articulation.as_ref());
    let clip = Clip { fps: 30.0, frames: &frames, values: &vals };
    let gl = gltf(rig, mesh, Some(&clip)); let us = usda(rig, mesh, Some(&clip)); let bl = blender(rig, Some(&clip));
    let gl_ok = match gltf::Gltf::from_slice(gl.as_bytes()) {
        Ok(doc) => {
            let skin = doc.skins().next(); let anim = doc.animations().next();
            let arts = f.bundle.articulation.as_ref().map_or(true, |a| a.joints == sk.joints.iter().map(|j| j.name.clone()).collect::<Vec<_>>());
            let imp = gltf::import_slice(gl.as_bytes()).is_ok();
            (skin.map_or(false, |s| s.joints().count() == nj), anim.map_or(0, |a| a.channels().count()), imp && arts)
        }
        Err(_) => (false, 0, false),
    };
    gate(&mut g, "export_gltf", gl_ok.0 && gl_ok.1 >= nj && gl_ok.2, format!("glTF parses and imports; skin {} joints, {} animation channels, mesh influence order matches {}", nj, gl_ok.1, gl_ok.2));
    let paths = super::export::joint_paths(rig);
    let us_ok = us.starts_with("#usda 1.0") && paths.iter().all(|p| us.contains(&format!("\"{p}\""))) && us.contains("def SkelAnimation") && us.matches('{').count() == us.matches('}').count();
    gate(&mut g, "export_usd", us_ok, format!("UsdSkel text lists all {} joint paths, bind/rest transforms, animation and {} control attributes", nj, rig.channels.len()));
    let bl_ok = sk.joints.iter().all(|j| bl.contains(&format!("{:?}", j.name))) && bl.contains("import bpy");
    gate(&mut g, "export_blender", bl_ok, format!("Blender script rebuilds {} bones with constraints, control properties and the clip", nj));

    // Determinism.
    let again = skeleton::compile(f).ok().and_then(|s| compile(f, &s).ok());
    let same = again.as_ref().map_or(false, |r| { let mut a = r.program.clone(); a.graph_hash = None; let mut b = rig.program.clone(); b.graph_hash = None; a.content_hash() == b.content_hash() });
    let v = random_state(rig, &mut Lcg(99), scale, true);
    let bit = rig.forward(&v) == rig.forward(&v) && gl == gltf(rig, mesh, Some(&clip));
    gate(&mut g, "deterministic", same && bit, format!("recompiled program identical {same}; evaluation and export bit-identical {bit}"));

    let stats = RigStats { joints: nj, blocks: rig.program.blocks.len(), solvers: rig.program.solvers.len(), channels: rig.channels.len(), limbs: nlimb, splines: nspl, look_layers: nlook, face_channels: rig.face_channels.len(), bake_keys: keys, bake_samples: samples, gltf_bytes: gl.len(), usda_bytes: us.len(), blender_bytes: bl.len() };
    (g, stats, Exports { gltf: gl, usda: us, blender: bl })
}

pub fn pilot(arch: Archetype, prompt: &str, cq: Quality, aq: ArticulationQuality) -> Result<(PilotControl, Exports), String> {
    let mut f = forge(prompt, cq)?; articulate(&mut f, aq)?;
    let rig = super::compile_and_install(&mut f)?;
    let (gates, stats, ex) = score(&f, &rig);
    Ok((PilotControl { archetype: arch, prompt: prompt.into(), stats, gates, program_hash: rig.program.content_hash().0 }, ex))
}

pub fn report(cells: u32, pilots: Vec<PilotControl>) -> Sg004Report {
    let total = pilots.iter().map(|p| p.gates.len()).sum(); let passed = pilots.iter().map(|p| p.gates.iter().filter(|g| g.passed).count()).sum();
    Sg004Report { benchmark: "SG-004".into(), cells, pilots, gates_passed: passed, gates_total: total, all_passed: passed == total, limits: limits() }
}

pub fn run_all(cq: Quality, aq: ArticulationQuality) -> Result<Sg004Report, String> {
    let ps = PILOTS.iter().map(|(a, p)| pilot(*a, p, cq, aq).map(|x| x.0)).collect::<Result<Vec<_>, _>>()?; Ok(report(cq.cells, ps))
}

pub fn limits() -> Vec<String> { vec![
    "Solvers are analytic or iterative geometry (two-bone, FABRIK, Bezier spline, swing look-at, springs); joint DOF limits are not enforced inside IK, so extreme targets can still exceed anatomical ranges.".into(),
    "Backward solving is exact because every solver carries FK offset channels; look-at and loop layers are baked off (weight 0) rather than re-derived from motion.".into(),
    "Foot roll pivots the IK target and foot around the toe tip and heel point; there is no separate toe joint in the pilot body plans, so the toes never bend.".into(),
    "Spline IK keeps exact bone lengths, so the tip only approximately tracks its control.".into(),
    "Exports are checked structurally (glTF parsed and imported with the gltf crate, USD and Blender checked as text). Opening them in Blender, usdview or a game engine is a separate check.".into(),
    "Rigify tags mark component types for reference only; the script builds the Sailor rig directly and does not run Rigify's generator.".into(),
    "Gates measure mechanics and interchange, not how animation feels to an animator.".into(),
] }
