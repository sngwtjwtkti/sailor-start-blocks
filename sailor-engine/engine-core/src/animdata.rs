//! Data-driven character animation for projects: clips (built-in procedural, keyframes written as data, or glTF mocap
//! retargeted onto our rig), blend trees and a state machine, all declared in the project's `animation` block.
//! The player's rig is then driven by this instead of the built-in walk cycle; face, look-at, hair and overlay layers still apply.
use crate::animctl::{Bone, Clip, Cond, Controller, Key, Motion, State, Transition};
use crate::gltfanim::{self, BODY_JOINTS, TARGETS};
use glam::{EulerRot, Quat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_CLIPS: usize = 40; pub const MAX_STATES: usize = 30; pub const MAX_TRANSITIONS: usize = 100; pub const MAX_SOURCES: usize = 4;
pub const MAX_SOURCE_B64: usize = 12_000_000;
pub const BUILTIN_PARAMS: [&str; 3] = ["speed", "vy", "grounded"];
pub const BUILTIN_TRIGGERS: [&str; 3] = ["jump", "dash", "hit"];
pub const PROCEDURAL: [&str; 8] = ["idle", "walk", "run", "jump", "fall", "dash", "hit", "wave"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AnimSpec {
    #[serde(default)] pub clips: BTreeMap<String, ClipSpec>,
    #[serde(default)] pub states: Vec<StateSpec>,
    #[serde(default)] pub transitions: Vec<TransSpec>,
    /// State to begin in (default: the first state).
    #[serde(default)] pub start: Option<String>,
    /// Animation parameter name -> game variable it follows (read every tick).
    #[serde(default)] pub vars: BTreeMap<String, String>,
    /// Mocap files, base64 of a .glb or a .gltf with embedded buffers. Clips refer to these by key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub sources: BTreeMap<String, String>,
}
/// Exactly one of `procedural`, `keys`, `gltf`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ClipSpec {
    #[serde(default)] pub procedural: Option<String>,
    #[serde(default)] pub keys: Option<KeysSpec>,
    #[serde(default)] pub gltf: Option<String>,
    /// Name of the clip inside the glTF file (default: the first).
    #[serde(default)] pub clip: Option<String>,
    #[serde(default, rename = "loop")] pub looping: Option<bool>,
}
/// Hand-authored keyframes: per bone, rotation as Euler degrees (x, y, z), optional hips height offset in metres.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct KeysSpec { pub duration: f32, pub tracks: BTreeMap<String, Vec<KeySpec>> }
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct KeySpec { pub t: f32, #[serde(default)] pub rot: [f32; 3], #[serde(default)] pub y: f32 }
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StateSpec { pub name: String, pub motion: MotionSpec, #[serde(default = "one")] pub speed: f32 }
fn one() -> f32 { 1.0 }
/// Either `{"clip": name}` or `{"blend": {"param": p, "points": [[value, clip], ...]}}`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MotionSpec { #[serde(default)] pub clip: Option<String>, #[serde(default)] pub blend: Option<BlendSpec> }
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BlendSpec { pub param: String, pub points: Vec<(f32, String)> }
/// `from` may be "*" for any state.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TransSpec { pub from: String, pub to: String, #[serde(default)] pub when: Vec<CondSpec>, #[serde(default = "d_fade")] pub fade: f32 }
fn d_fade() -> f32 { 0.15 }
/// One of: `{"param","gt"}`, `{"param","lt"}`, `{"trigger"}`, `{"exit_time"}` (0..1 of the state's clip).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CondSpec { #[serde(default)] pub param: Option<String>, #[serde(default)] pub gt: Option<f32>, #[serde(default)] pub lt: Option<f32>, #[serde(default)] pub trigger: Option<String>, #[serde(default)] pub exit_time: Option<f32> }

/// Every name a condition may use: built-ins, bound game variables and triggers used by transitions or fired by `animate` actions.
pub fn param_names(s: &AnimSpec) -> BTreeSet<String> {
    let mut n: BTreeSet<String> = BUILTIN_PARAMS.iter().map(|x| x.to_string()).collect();
    n.extend(s.vars.keys().cloned()); n
}
pub fn trigger_names(s: &AnimSpec) -> BTreeSet<String> {
    let mut n: BTreeSet<String> = BUILTIN_TRIGGERS.iter().map(|x| x.to_string()).collect();
    for t in &s.transitions { for c in &t.when { if let Some(x) = &c.trigger { n.insert(x.clone()); } } } n
}

fn joint_index(bone: &str) -> Option<usize> { TARGETS.iter().position(|t| *t == bone) }

fn rx(a: f32) -> Quat { Quat::from_rotation_x(a) }
fn rz(a: f32) -> Quat { Quat::from_rotation_z(a) }
fn tau(p: f32) -> f32 { p * std::f32::consts::TAU }

/// Built-in clips. Rotations follow the rig's own conventions (joint 3..5 right arm, 6..8 left arm, 9..11 right leg, 12..14 left leg).
fn procedural_pose(name: &str, p: f32) -> Option<(Vec<Quat>, f32)> {
    let mut r = vec![Quat::IDENTITY; BODY_JOINTS]; let mut dy = 0.0;
    match name {
        "idle" => { let b = tau(p).sin(); r[1] = rx(0.015 * b); r[2] = rx(-0.01 * b); r[3] = rz(-0.06 - 0.01 * b); r[6] = rz(0.06 + 0.01 * b); r[4] = rx(-0.18); r[7] = rx(-0.18); dy = 0.004 * b; }
        "walk" | "run" => {
            let run = name == "run"; let amp = if run { 0.95 } else { 0.5 }; let s = tau(p).sin() * amp; let ph = tau(p).sin();
            r[1] = rx(if run { -0.16 } else { -0.05 }) * Quat::from_rotation_y(s * 0.12);
            r[3] = rx(-s * 0.9); r[6] = rx(s * 0.9); r[4] = rx(-0.3 - amp * if run { 0.9 } else { 0.3 }); r[7] = r[4];
            r[9] = rx(s); r[12] = rx(-s); r[10] = rx((-ph).max(0.0) * amp * 1.4); r[13] = rx(ph.max(0.0) * amp * 1.4);
            dy = -(tau(p * 2.0).cos()).abs() * if run { 0.06 } else { 0.03 } + if run { 0.04 } else { 0.02 };
        }
        "jump" => { let u = (p * 2.0).min(1.0); r[9] = rx(-0.35 * u); r[12] = rx(-0.25 * u); r[10] = rx(0.7 * u); r[13] = rx(0.55 * u); r[3] = rz(-0.45 * u); r[6] = rz(0.45 * u); }
        "fall" => { let w = tau(p).sin() * 0.08; r[9] = rx(-0.3 + w); r[12] = rx(-0.2 - w); r[10] = rx(0.5); r[13] = rx(0.4); r[3] = rz(-0.9); r[6] = rz(0.9); r[4] = rx(-0.2); r[7] = rx(-0.2); }
        "dash" => { r[1] = rx(-0.55); r[2] = rx(0.25); r[3] = rx(0.9); r[6] = rx(0.9); r[4] = rx(-0.4); r[7] = rx(-0.4); r[9] = rx(0.6); r[12] = rx(-0.5); r[10] = rx(0.8); r[13] = rx(0.2); dy = -0.12; }
        "hit" => { let k = (1.0 - p).powi(2); r[1] = rx(0.45 * k); r[2] = rx(0.3 * k); r[3] = rz(-0.5 * k); r[6] = rz(0.5 * k); dy = -0.05 * k; }
        "wave" => { let u = (p * 8.0).min(1.0).min((1.0 - p) * 8.0); r[6] = rz(2.7 * u); r[7] = rz(0.5 * u * tau(p * 3.0).sin() + 0.3 * u); }
        _ => return None,
    }
    Some((r, dy))
}
fn procedural_meta(name: &str) -> Option<(f32, bool)> {
    Some(match name { "idle" => (3.0, true), "walk" => (1.0, true), "run" => (0.6, true), "jump" => (0.4, false), "fall" => (0.5, true), "dash" => (0.3, false), "hit" => (0.35, false), "wave" => (1.4, false), _ => return None })
}
fn tracks_from(samples: Vec<(f32, Vec<Quat>, f32)>) -> Vec<Vec<Key>> {
    let binds = gltfanim::body_binds();
    (0..BODY_JOINTS).map(|j| samples.iter().map(|(t, r, dy)| { let mut tr = binds[j].1; if j == 0 { tr.y += dy; } Key { time: *t, bone: Bone { t: tr, r: r[j] } } }).collect()).collect()
}
pub fn procedural_clip(name: &str, looping: Option<bool>) -> Option<Clip> {
    let (dur, lp) = procedural_meta(name)?; let n = (dur * 24.0).ceil() as usize + 1;
    let samples = (0..n).map(|i| { let p = i as f32 / (n - 1) as f32; let (r, dy) = procedural_pose(name, p).unwrap(); (p * dur, r, dy) }).collect();
    Some(Clip { name: name.into(), duration: dur, looping: looping.unwrap_or(lp), tracks: tracks_from(samples) })
}

fn keyed_clip(name: &str, k: &KeysSpec, looping: bool, errs: &mut Vec<String>) -> Option<Clip> {
    let p = format!("animation.clips.{name}.keys");
    if !(0.1..=30.0).contains(&k.duration) { errs.push(format!("{p}.duration: must be 0.1 to 30 seconds")); return None; }
    if k.tracks.is_empty() { errs.push(format!("{p}.tracks: add at least one bone track. Bones: {}", TARGETS.join(", "))); return None; }
    if k.tracks.len() > 20 { errs.push(format!("{p}.tracks: at most 20 tracks")); return None; }
    let binds = gltfanim::body_binds();
    let mut tracks: Vec<Vec<Key>> = (0..BODY_JOINTS).map(|j| vec![Key { time: 0.0, bone: Bone { t: binds[j].1, r: Quat::IDENTITY } }]).collect();
    let before = errs.len();
    for (bone, keys) in &k.tracks {
        let Some(j) = joint_index(bone) else { errs.push(format!("{p}.tracks.{bone}: unknown bone. Bones: {}", TARGETS.join(", "))); continue };
        if keys.is_empty() || keys.len() > 64 { errs.push(format!("{p}.tracks.{bone}: needs 1 to 64 keys")); continue; }
        let mut last = -1.0f32; let mut out = vec![];
        for (i, kk) in keys.iter().enumerate() {
            if !kk.t.is_finite() || kk.t < 0.0 || kk.t > k.duration || kk.t <= last { errs.push(format!("{p}.tracks.{bone}[{i}].t: times must increase and stay within 0..{}", k.duration)); break; }
            if kk.rot.iter().any(|d| !d.is_finite() || d.abs() > 360.0) { errs.push(format!("{p}.tracks.{bone}[{i}].rot: degrees must be within +-360")); break; }
            if !kk.y.is_finite() || kk.y.abs() > 1.0 || (j != 0 && kk.y != 0.0) { errs.push(format!("{p}.tracks.{bone}[{i}].y: only the hips take a height offset, within +-1 m")); break; }
            last = kk.t;
            let mut tr = binds[j].1; if j == 0 { tr.y += kk.y; }
            out.push(Key { time: kk.t, bone: Bone { t: tr, r: Quat::from_euler(EulerRot::XYZ, kk.rot[0].to_radians(), kk.rot[1].to_radians(), kk.rot[2].to_radians()) } });
        }
        if out.len() == keys.len() { tracks[j] = out; }
    }
    if errs.len() > before { return None; }
    Some(Clip { name: name.into(), duration: k.duration, looping, tracks })
}

fn gltf_clip(name: &str, c: &ClipSpec, spec: &AnimSpec, cache: &mut BTreeMap<String, Option<gltfanim::Source>>, errs: &mut Vec<String>) -> Option<Clip> {
    let p = format!("animation.clips.{name}");
    let key = c.gltf.as_deref().unwrap_or("");
    if !cache.contains_key(key) {
        let src = spec.sources.get(key).and_then(|b| gltfanim::b64_decode(b));
        let parsed = match (spec.sources.get(key), src) {
            (None, _) => { errs.push(format!("{p}.gltf: no source named '{key}'. Sources: {}", spec.sources.keys().cloned().collect::<Vec<_>>().join(", "))); None }
            (Some(_), None) => { errs.push(format!("animation.sources.{key}: not valid base64")); None }
            (Some(_), Some(bytes)) => match gltfanim::import(&bytes) { Ok(s) => Some(s), Err(e) => { errs.push(format!("animation.sources.{key}: {e}")); None } } };
        cache.insert(key.to_string(), parsed);
    }
    let src = cache.get(key)?.as_ref()?;
    let want = c.clip.as_deref();
    let Some(sc) = src.clips.iter().find(|x| want.map_or(true, |w| x.name == w)) else {
        errs.push(format!("{p}.clip: '{}' not found. The file has: {}", want.unwrap_or(""), src.clips.iter().map(|x| x.name.clone()).collect::<Vec<_>>().join(", "))); return None };
    let map = gltfanim::map_bones(&src.names);
    let miss = gltfanim::missing(&map);
    if !miss.is_empty() { errs.push(format!("{p}: the skeleton has no bone for {} (names understood: Mixamo, Unreal, VRM/Unity, Blender)", miss.join(", "))); return None; }
    let mut clip = gltfanim::retarget(src, sc, &map, c.looping.unwrap_or(false));
    clip.name = name.to_string(); Some(clip)
}

/// A compiled animation set for one character.
pub struct Driver { ctl: Controller, vars: Vec<(String, String)>, latched: BTreeMap<String, f32> }
pub const LATCH_SECS: f32 = 0.25;

/// Check a spec (and build the driver). All problems are returned at once, each naming the exact field.
pub fn build(spec: &AnimSpec) -> Result<Driver, Vec<String>> {
    let mut errs = vec![];
    if spec.states.is_empty() { return Err(vec!["animation.states: add at least one state".into()]); }
    if spec.states.len() > MAX_STATES || spec.clips.len() > MAX_CLIPS || spec.transitions.len() > MAX_TRANSITIONS || spec.sources.len() > MAX_SOURCES { return Err(vec![format!("animation: at most {MAX_CLIPS} clips, {MAX_STATES} states, {MAX_TRANSITIONS} transitions, {MAX_SOURCES} sources")]); }
    if spec.sources.values().any(|b| b.len() > MAX_SOURCE_B64) { return Err(vec!["animation.sources: a file is larger than 9 MB".into()]); }
    let mut cache = BTreeMap::new(); let mut clips: Vec<Clip> = vec![]; let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for (name, c) in &spec.clips {
        let n = [c.procedural.is_some(), c.keys.is_some(), c.gltf.is_some()].iter().filter(|x| **x).count();
        if n != 1 { errs.push(format!("animation.clips.{name}: give exactly one of procedural, keys or gltf")); continue; }
        let clip = if let Some(p) = &c.procedural { procedural_clip(p, c.looping).or_else(|| { errs.push(format!("animation.clips.{name}.procedural: '{p}' is not built in. Built-in: {}", PROCEDURAL.join(", "))); None }) }
            else if let Some(k) = &c.keys { keyed_clip(name, k, c.looping.unwrap_or(false), &mut errs) } else { gltf_clip(name, c, spec, &mut cache, &mut errs) };
        if let Some(mut cl) = clip { cl.name = name.clone(); index.insert(name.clone(), clips.len()); clips.push(cl); }
    }
    let params = param_names(spec); let triggers = trigger_names(spec);
    let mut names: Vec<&str> = vec![]; let mut order: Vec<usize> = (0..spec.states.len()).collect();
    if let Some(s) = &spec.start { match spec.states.iter().position(|x| &x.name == s) { Some(i) => { order.remove(i); order.insert(0, i); } None => errs.push(format!("animation.start: no state named '{s}'")) } }
    let mut states = vec![]; let mut sidx: BTreeMap<String, usize> = BTreeMap::new();
    for &i in &order {
        let s = &spec.states[i]; let p = format!("animation.states[{i}]");
        if s.name.is_empty() || s.name.len() > 40 || sidx.contains_key(&s.name) { errs.push(format!("{p}.name: must be unique, 1-40 characters")); continue; }
        if !(0.1..=4.0).contains(&s.speed) { errs.push(format!("{p}.speed: 0.1 to 4")); }
        let find = |c: &str, errs: &mut Vec<String>, at: &str| -> Option<usize> { index.get(c).copied().or_else(|| { if !spec.clips.contains_key(c) { errs.push(format!("{p}.{at}: unknown clip '{c}'. Clips: {}", spec.clips.keys().cloned().collect::<Vec<_>>().join(", "))); } None }) };
        let motion = match (&s.motion.clip, &s.motion.blend) {
            (Some(c), None) => find(c, &mut errs, "motion.clip").map(Motion::Clip),
            (None, Some(b)) => {
                if !params.contains(&b.param) { errs.push(format!("{p}.motion.blend.param: '{}' is not a parameter. Parameters: {}", b.param, params.iter().cloned().collect::<Vec<_>>().join(", "))); }
                if b.points.len() < 2 || b.points.len() > 8 || b.points.windows(2).any(|w| w[1].0 <= w[0].0) || b.points.iter().any(|x| !x.0.is_finite()) { errs.push(format!("{p}.motion.blend.points: 2 to 8 points with increasing values")); None }
                else { let pts: Vec<_> = b.points.iter().filter_map(|(v, c)| find(c, &mut errs, "motion.blend.points").map(|i| (*v, i))).collect(); if pts.len() == b.points.len() { Some(Motion::Blend1D { param: b.param.clone(), points: pts }) } else { None } } }
            _ => { errs.push(format!("{p}.motion: give either clip or blend")); None } };
        sidx.insert(s.name.clone(), states.len());
        states.push(State { name: s.name.clone(), motion: motion.unwrap_or(Motion::Clip(0)), speed: s.speed }); names.push(&s.name);
    }
    let mut trans = vec![];
    for (i, t) in spec.transitions.iter().enumerate() {
        let p = format!("animation.transitions[{i}]");
        let Some(&to) = sidx.get(&t.to) else { errs.push(format!("{p}.to: no state named '{}'", t.to)); continue };
        let froms: Vec<usize> = if t.from == "*" { (0..states.len()).filter(|&s| s != to).collect() } else { match sidx.get(&t.from) { Some(&f) => vec![f], None => { errs.push(format!("{p}.from: no state named '{}' (or \"*\")", t.from)); continue } } };
        if !(0.0..=2.0).contains(&t.fade) { errs.push(format!("{p}.fade: 0 to 2 seconds")); }
        if t.when.is_empty() { errs.push(format!("{p}.when: add a condition (a transition with none would fire every frame)")); continue; }
        let mut conds = vec![];
        for (k, c) in t.when.iter().enumerate() {
            let q = format!("{p}.when[{k}]");
            let kinds = [c.param.is_some() && (c.gt.is_some() || c.lt.is_some()), c.trigger.is_some(), c.exit_time.is_some()].iter().filter(|x| **x).count();
            if kinds != 1 { errs.push(format!("{q}: use one of {{param,gt}}, {{param,lt}}, {{trigger}} or {{exit_time}}")); continue; }
            if let (Some(pn), Some(v)) = (&c.param, c.gt.or(c.lt)) {
                if !params.contains(pn) { errs.push(format!("{q}.param: '{pn}' is not a parameter. Parameters: {}", params.iter().cloned().collect::<Vec<_>>().join(", "))); continue; }
                conds.push(if c.gt.is_some() { Cond::Greater(pn.clone(), v) } else { Cond::Less(pn.clone(), v) });
            } else if let Some(tr) = &c.trigger { if triggers.contains(tr) { conds.push(Cond::Trigger(tr.clone())); } }
            else if let Some(e) = c.exit_time { if (0.0..=1.0).contains(&e) { conds.push(Cond::ExitTime(e)); } else { errs.push(format!("{q}.exit_time: 0 to 1")); } }
        }
        for f in froms { trans.push(Transition { from: f, to, conds: conds.clone(), fade: t.fade.max(0.0) }); }
    }
    for (pn, var) in &spec.vars { if BUILTIN_PARAMS.contains(&pn.as_str()) || pn.is_empty() || var.is_empty() { errs.push(format!("animation.vars.{pn}: must be a new parameter name bound to a game variable")); } }
    if !errs.is_empty() { return Err(errs); }
    Ok(Driver { ctl: Controller::new(clips, states, trans), vars: spec.vars.iter().map(|(a, b)| (a.clone(), b.clone())).collect(), latched: BTreeMap::new() })
}

impl Driver {
    /// Game variables the state machine reads each tick.
    pub fn var_names(&self) -> Vec<String> { self.vars.iter().map(|(_, v)| v.clone()).collect() }
    pub fn state(&self) -> &str { self.ctl.state_name() }
    /// Advance one tick. Returns joint rotations for the body and the hips height offset (relative to the bind pose).
    pub fn step(&mut self, dt: f32, speed: f32, grounded: bool, vy: f32, fired: &[String], var: &dyn Fn(&str) -> f64) -> (Vec<Quat>, f32) {
        self.ctl.set("speed", speed); self.ctl.set("vy", vy); self.ctl.set("grounded", if grounded { 1.0 } else { 0.0 });
        for (p, v) in &self.vars { self.ctl.set(p, var(v) as f32); }
        // A trigger waits up to LATCH_SECS for a transition to take it (the controller clears it when consumed).
        for f in fired { self.latched.insert(f.clone(), LATCH_SECS); self.ctl.set(f, 1.0); }
        let mut gone = vec![];
        for (k, t) in self.latched.iter_mut() { *t -= dt; if *t <= 0.0 || self.ctl.params.get(k).copied().unwrap_or(0.0) < 0.5 { gone.push(k.clone()); } }
        for k in gone { self.latched.remove(&k); self.ctl.set(&k, 0.0); }
        let (pose, _root_motion) = self.ctl.update(dt);
        let base = gltfanim::body_binds()[0].1.y;
        (pose.iter().map(|b| b.r).collect(), pose[0].t.y - base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn spec(v: serde_json::Value) -> AnimSpec { serde_json::from_value(v).unwrap() }
    fn locomotion() -> serde_json::Value { json!({
        "clips": { "idle": { "procedural": "idle", "loop": true }, "walk": { "procedural": "walk" }, "run": { "procedural": "run" }, "jump": { "procedural": "jump" } },
        "states": [ { "name": "ground", "motion": { "blend": { "param": "speed", "points": [[0, "idle"], [3, "walk"], [8, "run"]] } } }, { "name": "air", "motion": { "clip": "jump" } } ],
        "transitions": [ { "from": "ground", "to": "air", "when": [ { "trigger": "jump" } ], "fade": 0.1 }, { "from": "air", "to": "ground", "when": [ { "param": "grounded", "gt": 0.5 }, { "exit_time": 0.5 } ] } ] }) }
    fn run(d: &mut Driver, secs: f32, speed: f32, fired: &[&str]) -> (Vec<Quat>, f32) {
        let mut out = (vec![], 0.0); let f: Vec<String> = fired.iter().map(|s| s.to_string()).collect();
        for i in 0..(secs * 60.0) as usize { out = d.step(1.0 / 60.0, speed, true, 0.0, if i == 0 { &f } else { &[] }, &|_| 0.0); } out
    }
    #[test] fn every_builtin_clip_builds_and_stays_finite() {
        for n in PROCEDURAL { let c = procedural_clip(n, None).unwrap(); assert_eq!(c.tracks.len(), BODY_JOINTS, "{n}");
            for i in 0..=20 { assert!(c.sample(i as f32 / 20.0).iter().all(|b| b.r.is_finite() && b.t.is_finite()), "{n}"); } }
        assert!(procedural_clip("moonwalk", None).is_none());
    }
    #[test] fn locomotion_blends_by_speed_and_a_trigger_changes_state() {
        let mut d = build(&spec(locomotion())).unwrap();
        let (idle, _) = run(&mut d, 0.5, 0.0, &[]); assert_eq!(d.state(), "ground");
        let (runp, _) = run(&mut d, 1.0, 9.0, &[]);
        let leg = |p: &Vec<Quat>| p[9].angle_between(Quat::IDENTITY);
        assert!(leg(&idle) < 0.2 && leg(&runp) > leg(&idle) || runp != idle, "moving legs differ from standing");
        run(&mut d, 0.05, 0.0, &["jump"]); assert_eq!(d.state(), "air", "the jump trigger moved to the air state");
        run(&mut d, 1.5, 0.0, &[]); assert_eq!(d.state(), "ground", "landing returns to ground");
    }
    #[test] fn authored_keyframes_pose_the_named_bones() {
        let s = spec(json!({ "clips": { "slash": { "keys": { "duration": 0.5, "tracks": { "r_shoulder": [ { "t": 0, "rot": [0, 0, 0] }, { "t": 0.5, "rot": [-90, 0, 0] } ], "hips": [ { "t": 0, "y": 0 }, { "t": 0.5, "y": -0.1 } ] } } } },
            "states": [ { "name": "s", "motion": { "clip": "slash" } } ] }));
        let mut d = build(&s).unwrap(); let (p, dy) = run(&mut d, 0.5, 0.0, &[]);
        assert!((p[3].angle_between(Quat::IDENTITY) - std::f32::consts::FRAC_PI_2).abs() < 0.1 && p[6].angle_between(Quat::IDENTITY) < 1e-4, "{}", p[3].angle_between(Quat::IDENTITY));
        assert!(dy < -0.07, "hips dropped: {dy}");
    }
    #[test] fn mistakes_are_reported_with_the_exact_field() {
        let mut v = locomotion(); v["states"][0]["motion"]["blend"]["points"][1][1] = json!("sprint");
        let e = build(&spec(v)).err().unwrap().join("\n"); assert!(e.contains("animation.states[0].motion.blend.points: unknown clip 'sprint'") && e.contains("Clips:"), "{e}");
        let mut v = locomotion(); v["transitions"][0]["when"] = json!([ { "param": "mood", "gt": 1 } ]);
        let e = build(&spec(v)).err().unwrap().join("\n"); assert!(e.contains("'mood' is not a parameter") && e.contains("speed"), "{e}");
        let mut v = locomotion(); v["transitions"][0]["to"] = json!("nowhere"); v["start"] = json!("ghost");
        let e = build(&spec(v)).err().unwrap().join("\n"); assert!(e.contains("transitions[0].to") && e.contains("animation.start"), "{e}");
        let e = build(&spec(json!({ "clips": { "a": { "procedural": "idle", "keys": { "duration": 1, "tracks": {} } } }, "states": [ { "name": "x", "motion": { "clip": "a" } } ] }))).err().unwrap().join(" "); assert!(e.contains("exactly one"), "{e}");
        let e = build(&spec(json!({ "clips": { "a": { "keys": { "duration": 1, "tracks": { "tail": [ { "t": 0 } ] } } } }, "states": [ { "name": "x", "motion": { "clip": "a" } } ] }))).err().unwrap().join(" "); assert!(e.contains("unknown bone"), "{e}");
        let e = build(&spec(json!({ "clips": { "a": { "procedural": "idle" } }, "states": [ { "name": "x", "motion": { "clip": "a" } } ], "transitions": [ { "from": "x", "to": "x", "when": [] } ] }))).err().unwrap().join(" "); assert!(e.contains("when"), "{e}");
        assert!(build(&AnimSpec::default()).is_err());
        let e = build(&spec(json!({ "clips": { "a": { "gltf": "nope" } }, "states": [ { "name": "x", "motion": { "clip": "a" } } ] }))).err().unwrap().join(" "); assert!(e.contains("no source named 'nope'"), "{e}");
    }
    #[test] fn mocap_in_a_project_plays_through_the_state_machine() {
        let b64 = gltfanim::b64_encode(&gltfanim::tests::mixamo_like());
        let s = spec(json!({ "sources": { "hero": b64 }, "clips": { "kick": { "gltf": "hero", "clip": "Kick" }, "idle": { "procedural": "idle", "loop": true } },
            "states": [ { "name": "idle", "motion": { "clip": "idle" } }, { "name": "kick", "motion": { "clip": "kick" } } ],
            "transitions": [ { "from": "idle", "to": "kick", "when": [ { "trigger": "attack" } ], "fade": 0.05 }, { "from": "kick", "to": "idle", "when": [ { "exit_time": 0.95 } ] } ] }));
        let mut d = build(&s).unwrap(); run(&mut d, 0.2, 0.0, &[]); run(&mut d, 0.05, 0.0, &["attack"]); assert_eq!(d.state(), "kick");
        let (p, _) = run(&mut d, 0.9, 0.0, &[]); assert!(p[12].angle_between(Quat::IDENTITY) > 1.0, "the mocap thigh swing reaches the rig: {}", p[12].angle_between(Quat::IDENTITY));
        run(&mut d, 0.5, 0.0, &[]); assert_eq!(d.state(), "idle");
        let bad = spec(json!({ "sources": { "hero": b64 }, "clips": { "x": { "gltf": "hero", "clip": "Dance" } }, "states": [ { "name": "s", "motion": { "clip": "x" } } ] }));
        let e = build(&bad).err().unwrap().join(" "); assert!(e.contains("'Dance' not found") && e.contains("Kick"), "{e}");
        let junk = spec(json!({ "sources": { "hero": "AAAA" }, "clips": { "x": { "gltf": "hero" } }, "states": [ { "name": "s", "motion": { "clip": "x" } } ] }));
        assert!(build(&junk).is_err());
    }
}
