//! SG-005: every pilot through Phase 2 → 4 → 5 → 6 performs a set of actions chosen from its
//! own abilities, scored by fixed physical gates — foot slide under 2 cm in every stance, no
//! ground penetration over 1 cm, joint accelerations under 25 g, exact ballistic flight and
//! conserved horizontal momentum, centre of mass over the support polygon when standing, obstacle
//! clearance, heading/progress, style differentiation, layering with contacts kept, transition
//! continuity, curve editing, bake/reduce fidelity, glTF clip export, determinism and honest
//! learned-prior reporting. Gates measure physics and mechanics, not acting quality.
use super::action::compile;
use super::layers::{Blend, EditCurve, Layer, LayerStack, Source, StateMachine, Tangent};
use super::physics::{com, support_distance, G};
use super::priors;
use super::rigmap::RigMap;
use super::synth::{synthesize, Motion};
use crate::articulate::{articulate, ArticulationQuality};
use crate::forge::assemble::forge;
use crate::forge::routes::Quality;
use crate::forge::sg001::{Gate, PILOTS};
use crate::forge::spec::Archetype;
use crate::rig::bake::{reduce, sample};
use crate::rig::eval::Pose;
use crate::rig::export::{gltf, Clip};
use crate::rig::metarig::ControlRig;
use crate::rig::sg004::pose_error;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub const FPS: f32 = 30.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionStats { pub name: String, pub text: String, pub phases: Vec<String>, pub frames: usize, pub foot_slide_m: f32, pub penetration_m: f32, pub max_accel_g: f32, pub distance_m: f32, pub heading_deg: f32, pub log: Vec<String> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PilotMotion { pub archetype: Archetype, pub prompt: String, pub legs: usize, pub arms: usize, pub wings: usize, pub tails: usize, pub scale_m: f32, pub actions: Vec<ActionStats>, pub gates: Vec<Gate> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sg005Report { pub benchmark: String, pub fps: f32, pub route: String, pub prior_log: Vec<String>, pub pilots: Vec<PilotMotion>, pub gates_passed: usize, pub gates_total: usize, pub all_passed: bool, pub limits: Vec<String> }

fn gate(v: &mut Vec<Gate>, name: &str, passed: bool, detail: String) { v.push(Gate { name: name.into(), passed, detail }); }

pub fn foot_slide(rig: &ControlRig, map: &RigMap, m: &Motion, poses: &[Pose]) -> f32 {
    let mut s = 0.0f32;
    for (li, lg) in map.legs.iter().enumerate() { for c in &m.contacts[li] {
        let a = rig.head(&poses[c.start], lg.chain[2]);
        for k in c.start..c.end { s = s.max((rig.head(&poses[k], lg.chain[2]) - a).length()); }
    } }
    s
}
pub fn penetration(rig: &ControlRig, map: &RigMap, poses: &[Pose]) -> f32 {
    let mut lo = 0.0f32;
    for p in poses { let w = rig.world(p); for (i, j) in rig.sk.joints.iter().enumerate() { lo = lo.min(w[i].apply(j.head).y - map.ground).min(w[i].apply(j.tail).y - map.ground); } }
    -lo
}
pub fn max_accel(rig: &ControlRig, poses: &[Pose], fps: f32) -> f32 {
    let pts: Vec<Vec<Vec3>> = poses.iter().map(|p| { let w = rig.world(p); rig.sk.joints.iter().enumerate().map(|(i, j)| w[i].apply(j.head)).collect() }).collect();
    let mut a = 0.0f32;
    for k in 1..pts.len().saturating_sub(1) { for i in 0..pts[k].len() { a = a.max((pts[k + 1][i] - 2.0 * pts[k][i] + pts[k - 1][i]).length() * fps * fps); } }
    if crate::envx::var("SG005_DEBUG").is_ok() {
        let mut best = (0.0f32, 0, 0);
        for k in 1..pts.len().saturating_sub(1) { for i in 0..pts[k].len() { let x = (pts[k + 1][i] - 2.0 * pts[k][i] + pts[k - 1][i]).length() * fps * fps; if x > best.0 { best = (x, k, i); } } }
        eprintln!("  accel peak {:.1} g at frame {} joint {}", best.0 / G, best.1, rig.sk.joints[best.2].name);
    }
    a / G
}

struct Run { name: &'static str, m: Motion }

pub fn score(rig: &ControlRig, map: &RigMap) -> (Vec<Gate>, Vec<ActionStats>) {
    let mut g = vec![]; let l = map.scale; let legged = !map.legs.is_empty();
    let mut acts: Vec<(&'static str, &'static str)> = vec![("idle", "idle, breathing for 2s"), ("walk_turn", "walk forward for 2.5s, turn left, then stop"), ("run", "energetic run for 2s, then stop"), ("obstacle", "walk past a rock for 4s, then stop")];
    if legged { acts.push(("jump", "anticipation → takeoff → flight → landing impact")); }
    if !map.wings.is_empty() { acts.push(("fly", "anticipation → takeoff → flight cycle for 2s → landing")); }
    let mut runs = vec![]; let mut stats = vec![];
    for (name, text) in &acts {
        let spec = compile(text);
        gate(&mut g, &format!("{name}.compiles"), spec.unknown.is_empty() && !spec.phases.is_empty(), format!("{} phases, unknown {:?}", spec.phases.len(), spec.unknown));
        match synthesize(rig, map, &spec, FPS) {
            Ok(m) => runs.push(Run { name, m }),
            Err(e) => { gate(&mut g, &format!("{name}.synthesizes"), false, e); }
        }
    }
    let cm = 0.01f32;
    for r in &runs {
        let m = &r.m; let n = r.name; let poses = &m.poses;
        if crate::envx::var("SG005_TRACE").map_or(false, |t| t == n) {
            eprintln!("obstacles {:?} scale {}", m.spec.obstacles, l);
            for k in 0..poses.len() {
                let mut line = format!("{k:3} {:14} x{:.2} z{:.2} hd{:.2} ry {:.3} v{:.2}", m.phases[m.phase_of[k]].label, m.root[k].x, m.root[k].z, m.heading[k], m.root[k].y, if k > 0 { (m.root[k] - m.root[k - 1]).length() * m.fps } else { 0.0 });
                for (li, lg) in map.legs.iter().enumerate() { let a = rig.head(&poses[k], lg.chain[2]); let h = rig.head(&poses[k], lg.chain[0]); let st = m.contacts[li].iter().any(|c| c.start <= k && k < c.end);
                    line += &format!(" | {} err{:.3} reach{:.2} ty{:.2}", if st { "S" } else { "w" }, (a - m.targets[li][k]).length(), (h - m.targets[li][k]).length() / lg.len, m.targets[li][k].y); }
                eprintln!("{line}");
            }
        }
        let slide = foot_slide(rig, map, m, poses); let pen = penetration(rig, map, poses); let acc = max_accel(rig, poses, m.fps);
        let start = m.root[0]; let end = *m.root.last().unwrap(); let dist = Vec2::new(end.x - start.x, end.z - start.z).length();
        let hdg = (m.heading.last().unwrap() - m.heading[0]).to_degrees();
        if legged { gate(&mut g, &format!("{n}.foot_slide"), slide < 2.0 * cm, format!("max planted-ankle drift {:.2} mm over {} contacts", slide * 1e3, m.contacts.iter().map(|c| c.len()).sum::<usize>())); }
        gate(&mut g, &format!("{n}.ground"), pen < 1.0 * cm, format!("deepest joint {:.2} mm below ground", pen * 1e3));
        gate(&mut g, &format!("{n}.accel_continuity"), acc < 25.0, format!("peak joint acceleration {:.1} g", acc));
        stats.push(ActionStats { name: n.into(), text: m.spec.text.clone(), phases: m.phases.iter().map(|p| p.label.clone()).collect(), frames: poses.len(), foot_slide_m: slide, penetration_m: pen, max_accel_g: acc, distance_m: dist, heading_deg: hdg, log: m.log.clone() });
        match n {
            "walk_turn" => {
                gate(&mut g, "walk_turn.heading", (hdg - 90.0).abs() < 5.0, format!("turned {hdg:.1}°, asked 90°"));
                if !legged && !map.spines.is_empty() {
                    // Lateral undulation without slip: body points move along the body, not sideways.
                    let js: Vec<usize> = map.spines.iter().flat_map(|s| s.chain.iter().copied()).collect();
                    let (mut sum, mut cnt) = (0.0f32, 0usize);
                    for k in 1..poses.len() { for w in js.windows(2) {
                        let (a0, a1) = (rig.head(&poses[k - 1], w[0]), rig.head(&poses[k], w[0])); let vel = (a1 - a0) * m.fps;
                        if vel.length() < 0.1 { continue; }
                        let t = (rig.head(&poses[k], w[1]) - a1).normalize_or_zero(); sum += (vel - t * vel.dot(t)).length() / vel.length(); cnt += 1; } }
                    let mean = if cnt > 0 { sum / cnt as f32 } else { 1.0 };
                    gate(&mut g, "slither.no_lateral_slip", cnt > 0 && mean < 0.2, format!("mean sideways share of body-point velocity {:.1}% over {cnt} samples", mean * 100.0));
                }
                gate(&mut g, "walk_turn.progress", dist > 0.6 * (0.25 * G * l).sqrt() * 2.0, format!("travelled {dist:.2} m"));
            }
            "run" => { let w = runs.iter().find(|x| x.name == "walk_turn").map(|x| Vec2::new(x.m.root[(1.5 * FPS) as usize].x - x.m.root[0].x, x.m.root[(1.5 * FPS) as usize].z - x.m.root[0].z).length()).unwrap_or(0.0);
                let rr = Vec2::new(m.root[(1.5 * FPS) as usize].x - start.x, m.root[(1.5 * FPS) as usize].z - start.z).length();
                gate(&mut g, "run.faster_than_walk", rr > 1.4 * w, format!("first 1.5 s: run {rr:.2} m vs walk {w:.2} m")); }
            "jump" | "fly" if n == "jump" || !map.wings.is_empty() => {
                if n == "jump" {
                    let (mut ae, mut me, mut cnt) = (0.0f32, 0.0f32, 0);
                    for k in 1..poses.len() - 1 { if m.ballistic[k - 1] && m.ballistic[k] && m.ballistic[k + 1] { cnt += 1;
                        let ay = (m.root[k + 1].y - 2.0 * m.root[k].y + m.root[k - 1].y) * m.fps * m.fps; ae = ae.max((ay + G).abs() / G);
                        let v1 = Vec2::new(m.root[k + 1].x - m.root[k].x, m.root[k + 1].z - m.root[k].z); let v0 = Vec2::new(m.root[k].x - m.root[k - 1].x, m.root[k].z - m.root[k - 1].z); me = me.max((v1 - v0).length() * m.fps); } }
                    let apex = m.root.iter().map(|r| r.y).fold(f32::MIN, f32::max) - m.root[0].y;
                    gate(&mut g, "jump.ballistic", cnt > 3 && ae < 0.02, format!("{cnt} flight frames, vertical accel error {:.2}% of g", ae * 100.0));
                    gate(&mut g, "jump.momentum", cnt > 3 && me < 1e-3, format!("horizontal velocity change in flight {:.2e} m/s", me));
                    gate(&mut g, "jump.clears_ground", apex > 0.15 * l, format!("root apex {:.3} m above start (leg {:.2} m)", apex, l));
                } else {
                    let alt = m.root.iter().map(|r| r.y).fold(f32::MIN, f32::max) - m.root[0].y;
                    gate(&mut g, "fly.altitude", alt > 0.8 * l, format!("cruise {:.2} m above start", alt));
                }
            }
            "obstacle" => {
                let obs: Vec<(Vec2, f32)> = { let front = rig.sk.joints.iter().map(|j| -(j.head.z.min(j.tail.z))).fold(0.0f32, f32::max); m.spec.obstacles.iter().map(|o| (Vec2::new(o.x * l, o.z * l - front), o.radius * l)).collect() };
                let mut clear = f32::MAX;
                for p in poses { let w = rig.world(p); for (i, j) in rig.sk.joints.iter().enumerate() { for q in [w[i].apply(j.head), w[i].apply(j.tail)] { for (c, r) in &obs { let d = (Vec2::new(q.x, q.z) - *c).length() - r - j.radius; if d < clear { clear = d; if crate::envx::var("SG005_DEBUG").is_ok() && d < 0.0 { eprintln!("  hit {} d {:.3}", j.name, d); } } } } } }
                gate(&mut g, "obstacle.clearance", !obs.is_empty() && clear > 0.0, format!("closest body surface {:.3} m from the rock", clear));
                gate(&mut g, "obstacle.passes", end.z < obs.first().map_or(0.0, |o| o.0.y) , format!("ended at z {:.2}, rock at z {:.2}", end.z, obs.first().map_or(0.0, |o| o.0.y)));
            }
            "idle" if legged => {
                let mut worst = f32::MIN; let mut run_len = 0;
                for k in 0..poses.len() { if !m.static_[k] { run_len = 0; continue; } run_len += 1; if run_len < (0.2 * FPS) as usize { continue; }
                    let c = com(rig, &map.mass, &poses[k]);
                    let pts: Vec<Vec2> = map.legs.iter().map(|lg| { let a = rig.head(&poses[k], lg.chain[2]); Vec2::new(a.x, a.z) }).collect();
                    let margin = map.legs.iter().map(|lg| rig.sk.joints[lg.chain[2]].radius).fold(0.0, f32::max) * 1.5;
                    worst = worst.max(support_distance(&pts, margin, Vec2::new(c.x, c.z))); }
                gate(&mut g, "idle.balance", worst <= 0.0, format!("centre of mass {:.3} m inside (negative) the support polygon at worst", worst));
            }
            _ => {}
        }
    }
    // Style differentiation.
    if let (Ok(a), Ok(b)) = (synthesize(rig, map, &compile("walk for 2s"), FPS), synthesize(rig, map, &compile("sneaky walk for 2s"), FPS)) {
        let d = |m: &Motion| Vec2::new(m.root.last().unwrap().x - m.root[0].x, m.root.last().unwrap().z - m.root[0].z).length();
        let low = |m: &Motion| m.root.iter().map(|r| r.y).sum::<f32>() / m.root.len() as f32;
        gate(&mut g, "style.sneaky_differs", d(&b) < 0.85 * d(&a) && (!legged || low(&b) < low(&a) - 0.02 * l), format!("sneaky {:.2} m / root {:.3} vs neutral {:.2} m / {:.3}", d(&b), low(&b), d(&a), low(&a)));
        gate(&mut g, "determinism", synthesize(rig, map, &compile("walk for 2s"), FPS).map(|c| c.values == a.values).unwrap_or(false), "identical channel values on re-synthesis".into());
    }
    // Layers.
    if let Some(idle) = runs.iter().find(|r| r.name == "idle") {
        let m = &idle.m;
        let zero = LayerStack { layers: vec![Layer { name: "breath".into(), blend: Blend::Additive, weight: 0.0, mask: None, source: Source::Breath { rate_hz: 0.25, depth: 1.0 } }] };
        let (zv, _) = zero.apply_motion(rig, map, m);
        gate(&mut g, "layer.additive_zero_exact", zv == m.values, "weight-0 additive layer leaves every channel unchanged".into());
        let st = LayerStack { layers: vec![
            Layer { name: "breath".into(), blend: Blend::Additive, weight: 1.0, mask: None, source: Source::Breath { rate_hz: 0.25, depth: 1.0 } },
            Layer { name: "fidget".into(), blend: Blend::Additive, weight: 1.0, mask: None, source: Source::Fidget { seed: 7, amount: 1.0 } } ] };
        let (_, lp) = st.apply_motion(rig, map, m);
        let mut moved = 0.0f32; for k in 0..lp.len() { moved = moved.max(pose_error(rig, &lp[k], &m.poses[k]).0); }
        let slide = foot_slide(rig, map, m, &lp);
        gate(&mut g, "layer.breath_fidget_live", moved > 0.002 * l.max(0.5), format!("layers move the body up to {:.1} mm", moved * 1e3));
        if legged { gate(&mut g, "layer.contacts_kept", slide < 0.02, format!("planted ankles drift {:.2} mm with layers on", slide * 1e3)); }
    }
    // Runtime transition walk → idle (in place: root motion is extracted, as runtimes do).
    if let (Some(w), Some(i)) = (runs.iter().find(|r| r.name == "walk_turn"), runs.iter().find(|r| r.name == "idle")) {
        let inplace = |m: &Motion| -> Vec<Vec<f32>> { m.values.iter().map(|v| { let mut v = v.clone(); let c = map.root_ch; v[c] = 0.0; v[c + 2] = 0.0; v[c + 4] = 0.0; for lg in &map.legs { v[lg.ikfk] = 0.0; } v }).collect() };
        let mut sm = StateMachine::new(vec![("walk".into(), FPS, inplace(&w.m), false), ("idle".into(), FPS, inplace(&i.m), true)]);
        let mut poses = vec![]; for k in 0..60 { if k == 30 { sm.go(1, 0.35); } poses.push(rig.forward(&sm.step(rig, 1.0 / FPS))); }
        let acc = max_accel(rig, &poses, FPS);
        gate(&mut g, "transition.continuity", acc < 25.0 && sm.current == 1, format!("walk→idle crossfade peak {:.1} g, ended in state {}", acc, sm.states[sm.current].0));
    }
    // Curves: bake/reduce fidelity, then animator edits.
    if let Some(w) = runs.iter().find(|r| r.name == "walk_turn") {
        let m = &w.m; let curves = reduce(rig, &m.values, 1e-4);
        let keys: usize = curves.iter().map(|c| c.keys.len()).sum(); let samples = curves.len() * m.values.len();
        let mut err = 0.0f32; for k in 0..m.values.len() { let mut v = sample(&curves, k as f32); let tk: Vec<_> = (0..map.legs.len()).map(|li| m.targets[li][k]).collect(); let _ = tk; let p = rig.forward(&mut v); err = err.max(pose_error(rig, &p, &m.poses[k]).0); }
        gate(&mut g, "bake.reduced_curves", err < 0.005 && keys < samples, format!("{keys} keys for {samples} samples, max error {:.2} mm", err * 1e3));
        let c = curves.iter().max_by_key(|c| c.keys.len()).unwrap();
        let mut e = EditCurve::from_curve(c, Tangent::Linear);
        let before: Vec<f32> = (0..m.values.len()).map(|f| e.at(f as f32)).collect();
        let lin_ok = c.keys.iter().all(|&(f, v)| (e.at(f as f32) - v).abs() < 1e-6) && (0..m.values.len()).all(|f| (before[f] - c.at(f as f32)).abs() < 1e-5);
        let mid = (m.values.len() / 2) as f32 + 0.5; let i = e.insert(mid, Tangent::Linear);
        let ins_ok = (0..m.values.len()).all(|f| (e.at(f as f32) - before[f]).abs() < 1e-5);
        let (lo, hi) = (e.keys[i - 1].frame, e.keys[i + 1].frame); e.set(i, e.keys[i].value + 0.3);
        let local = (0..m.values.len()).all(|f| { let f = f as f32; if f <= lo || f >= hi { (e.at(f) - before[f as usize]).abs() < 1e-5 } else { true } }) && (e.at(mid) - before[mid as usize]).abs() > 0.1;
        let mut a = EditCurve::from_curve(c, Tangent::Auto); let mut over = false;
        for w2 in a.keys.windows(2) { let (x, y) = (w2[0], w2[1]); let (mn, mx) = (x.value.min(y.value), x.value.max(y.value)); for s in 1..8 { let f = x.frame + (y.frame - x.frame) * s as f32 / 8.0; let v = a.at(f); if v < mn - 1e-5 || v > mx + 1e-5 { over = true; } } }
        let mv = if a.keys.len() > 2 { a.move_key(1, a.keys[2].frame + 1.0).is_err() } else { true };
        a.delete(0);
        gate(&mut g, "curve_editor", lin_ok && ins_ok && local && !over && mv, format!("linear exact {lin_ok}, insert keeps shape {ins_ok}, edit stays local {local}, auto tangents overshoot {over}, keys cannot cross {mv}"));
        let ex = gltf(rig, None, Some(&Clip { fps: m.fps, frames: &m.poses, values: &m.values }));
        let ok = gltf::Gltf::from_slice(ex.as_bytes()).map(|d| d.animations().count() > 0).unwrap_or(false);
        gate(&mut g, "export.gltf_clip", ok, format!("{} bytes, parsed with an animation", ex.len()));
    }
    let (route, plog) = priors::route();
    gate(&mut g, "priors_honest", route == "sailor-procedural" && plog.len() == 4, plog.join("; "));
    (g, stats)
}

pub fn pilot(arch: Archetype, prompt: &str, cq: Quality, aq: ArticulationQuality) -> Result<PilotMotion, String> {
    let mut f = forge(prompt, cq)?; articulate(&mut f, aq)?;
    let rig = crate::rig::compile_and_install(&mut f)?; let map = RigMap::analyze(&rig)?;
    let (gates, actions) = score(&rig, &map);
    Ok(PilotMotion { archetype: arch, prompt: prompt.into(), legs: map.legs.len(), arms: map.arms.len(), wings: map.wings.len(), tails: map.tails.len(), scale_m: map.scale, actions, gates })
}

pub fn report(pilots: Vec<PilotMotion>) -> Sg005Report {
    let total = pilots.iter().map(|p| p.gates.len()).sum(); let passed = pilots.iter().map(|p| p.gates.iter().filter(|g| g.passed).count()).sum();
    let (route, prior_log) = priors::route();
    Sg005Report { benchmark: "SG-005".into(), fps: FPS, route, prior_log, pilots, gates_passed: passed, gates_total: total, all_passed: passed == total, limits: limits() }
}

pub fn run_all(cq: Quality, aq: ArticulationQuality) -> Result<Sg005Report, String> { Ok(report(PILOTS.iter().map(|(a, p)| pilot(*a, p, cq, aq)).collect::<Result<Vec<_>, _>>()?)) }

pub fn limits() -> Vec<String> { vec![
    "Motion is procedural (gait clocks, contact plants, Hermite and ballistic profiles); the JCA, ARDY and GenRA adapters report unavailable because no model weights or inference runtime are connected.".into(),
    "Physics is kinematic: ballistic flight and horizontal momentum are exact, balance is static (centre of mass over the support polygon when standing); there is no full-body dynamics or torque simulation.".into(),
    "Feet lock at the ankle with yaw held; toes do not bend because the pilot body plans have no toe joints.".into(),
    "Obstacle avoidance steers the root around cylinders; it is not a navigation-mesh planner.".into(),
    "Runtime crossfades blend in-place control values; planted feet are re-solved only for layered clips, not during crossfades.".into(),
    "Gates measure physical plausibility and mechanics, not acting, timing taste or appeal.".into(),
] }
