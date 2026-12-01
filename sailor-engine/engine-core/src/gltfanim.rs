//! glTF/GLB animation import and retargeting onto Sailor's body rig.
//!
//! Studio mocap (Mixamo, Unreal/Unity exports, VRM, Blender) arrives as a glTF skeleton plus clips. We read the node
//! tree and every clip, sample it at a fixed rate, then retarget by *model-space rotation deltas*: for each bone
//! the rotation it turned from its own bind pose, expressed in model space, is applied to the matching bone of our rig.
//! That works when the two rigs have different bone orientations or extra twist/finger bones. Hip travel is scaled to
//! our character's height. Scale channels, morph weights and cubic-spline tangents are not used (documented limits).
use crate::animctl::{Bone, Clip, Key};
use glam::{Mat4, Quat, Vec3};

/// Our retarget targets, in the order of the body rig's joints 0..15 (hips, chest, head, right arm, left arm, right leg, left leg).
pub const TARGETS: [&str; 15] = ["hips", "chest", "head", "r_shoulder", "r_elbow", "r_hand", "l_shoulder", "l_elbow", "l_hand", "r_hip", "r_knee", "r_foot", "l_hip", "l_knee", "l_foot"];
/// Our body rig's joint count (the strap and tip are secondary-motion joints and are never animated).
pub const BODY_JOINTS: usize = 17;
pub const SAMPLE_FPS: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Interp { Step, Linear }
#[derive(Clone, Debug, Default)]
pub struct Channel { pub times: Vec<f32>, pub vals: Vec<[f32; 4]>, pub step: bool }
#[derive(Clone, Debug, Default)]
pub struct BoneTracks { pub t: Option<Channel>, pub r: Option<Channel> }
#[derive(Clone, Debug)]
pub struct SrcClip { pub name: String, pub duration: f32, pub bones: Vec<BoneTracks> }
#[derive(Clone, Debug)]
pub struct Source { pub names: Vec<String>, pub parent: Vec<Option<usize>>, pub bind_t: Vec<Vec3>, pub bind_r: Vec<Quat>, pub bind_s: Vec<Vec3>, pub clips: Vec<SrcClip> }

#[derive(Debug)]
pub struct ImportError(pub String);
impl std::fmt::Display for ImportError { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "{}", self.0) } }

/// Read a .glb or a .gltf with embedded (data:) buffers.
pub fn import(bytes: &[u8]) -> Result<Source, ImportError> {
    let (doc, buffers, _) = gltf::import_slice(bytes).map_err(|e| ImportError(format!("glTF import failed: {e}")))?;
    // Bones = every node of the scene, parents before children.
    let scene = doc.default_scene().or_else(|| doc.scenes().next()).ok_or_else(|| ImportError("no scene in the file".into()))?;
    let n_nodes = doc.nodes().count();
    let mut idx_of = vec![usize::MAX; n_nodes];
    let (mut names, mut parent, mut bt, mut br, mut bs) = (vec![], vec![], vec![], vec![], vec![]);
    let mut stack: Vec<(gltf::Node, Option<usize>)> = { let mut v: Vec<_> = scene.nodes().map(|n| (n, None)).collect(); v.reverse(); v };
    while let Some((n, p)) = stack.pop() {
        let (t, r, s) = n.transform().decomposed();
        let i = names.len(); idx_of[n.index()] = i;
        names.push(n.name().map(str::to_string).unwrap_or_else(|| format!("node{}", n.index())));
        parent.push(p); bt.push(Vec3::from(t)); br.push(Quat::from_array(r).normalize()); bs.push(Vec3::from(s));
        { let mut cs: Vec<_> = n.children().collect(); cs.reverse(); for c in cs { stack.push((c, Some(i))); } }
    }
    if names.len() > 512 { return Err(ImportError("skeleton has more than 512 nodes".into())); }
    let mut clips = vec![];
    for (ai, a) in doc.animations().enumerate() {
        let mut bones = vec![BoneTracks::default(); names.len()]; let mut duration = 0.0f32;
        for ch in a.channels() {
            let i = idx_of[ch.target().node().index()]; if i == usize::MAX { continue; }
            let r = ch.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let times: Vec<f32> = match r.read_inputs() { Some(t) => t.collect(), None => continue };
            let interp = ch.sampler().interpolation();
            let skip = matches!(interp, gltf::animation::Interpolation::CubicSpline);
            let pick = |v: Vec<[f32; 4]>| -> Vec<[f32; 4]> { if skip { v.into_iter().skip(1).step_by(3).collect() } else { v } };
            let vals: Vec<[f32; 4]> = match r.read_outputs() {
                Some(gltf::animation::util::ReadOutputs::Translations(it)) => pick(it.map(|v| [v[0], v[1], v[2], 0.0]).collect()),
                Some(gltf::animation::util::ReadOutputs::Rotations(it)) => pick(it.into_f32().collect()),
                _ => continue };
            if vals.len() != times.len() || times.is_empty() || times.iter().any(|t| !t.is_finite()) { continue; }
            duration = duration.max(*times.last().unwrap());
            let c = Channel { times, vals, step: matches!(interp, gltf::animation::Interpolation::Step) };
            match ch.target().property() { gltf::animation::Property::Translation => bones[i].t = Some(c), gltf::animation::Property::Rotation => bones[i].r = Some(c), _ => {} }
        }
        if duration > 0.0 { clips.push(SrcClip { name: a.name().map(str::to_string).unwrap_or_else(|| format!("clip{ai}")), duration, bones }); }
    }
    Ok(Source { names, parent, bind_t: bt, bind_r: br, bind_s: bs, clips })
}

fn sample(c: &Channel, t: f32) -> [f32; 4] {
    let n = c.times.len();
    if n == 1 || t <= c.times[0] { return c.vals[0]; }
    if t >= c.times[n - 1] { return c.vals[n - 1]; }
    let i = c.times.partition_point(|&x| x <= t).saturating_sub(1).min(n - 2);
    if c.step { return c.vals[i]; }
    let u = (t - c.times[i]) / (c.times[i + 1] - c.times[i]).max(1e-9);
    c.vals[i].iter().zip(&c.vals[i + 1]).map(|(a, b)| a + (b - a) * u).collect::<Vec<_>>().try_into().unwrap()
}
fn sample_q(c: &Channel, t: f32) -> Quat {
    let n = c.times.len();
    if n == 1 || t <= c.times[0] { return Quat::from_array(c.vals[0]).normalize(); }
    if t >= c.times[n - 1] { return Quat::from_array(c.vals[n - 1]).normalize(); }
    let i = c.times.partition_point(|&x| x <= t).saturating_sub(1).min(n - 2);
    let a = Quat::from_array(c.vals[i]).normalize();
    if c.step { return a; }
    let u = (t - c.times[i]) / (c.times[i + 1] - c.times[i]).max(1e-9);
    a.slerp(Quat::from_array(c.vals[i + 1]).normalize(), u)
}

/// Which target (index into TARGETS) a source bone name stands for, with a rank so the best of several candidates wins
/// (for example Spine2 beats Spine for "chest"). Understands Mixamo, Unreal, Unity/VRM and Blender naming.
pub fn classify(name: &str) -> Option<(usize, u8)> {
    let base = name.rsplit(':').next().unwrap_or(name);
    // split camelCase and separators into lowercase tokens
    let mut toks: Vec<String> = vec![]; let mut cur = String::new(); let mut prev_lower = false;
    for ch in base.chars() {
        if !ch.is_ascii_alphanumeric() { if !cur.is_empty() { toks.push(std::mem::take(&mut cur)); } prev_lower = false; continue; }
        if ch.is_ascii_uppercase() && prev_lower && !cur.is_empty() { toks.push(std::mem::take(&mut cur)); }
        prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit(); cur.push(ch.to_ascii_lowercase());
    }
    if !cur.is_empty() { toks.push(cur); }
    if toks.first().is_some_and(|t| t == "bip01" || t == "cc" || t == "j" || t == "bip") { toks.retain(|t| !matches!(t.as_str(), "bip01" | "bip" | "cc" | "base" | "j")); }
    let mut side: Option<bool> = None; // Some(true) = left
    toks.retain(|t| match t.as_str() { "left" | "l" => { side = Some(true); false } "right" | "r" => { side = Some(false); false } _ => true });
    let part = toks.join("");
    let (tgt, rank): (&str, u8) = match part.as_str() {
        "hips" | "pelvis" | "hip" | "root" if side.is_none() && part != "root" => ("hips", 1),
        "spine" => ("chest", 1), "spine1" | "spine01" => ("chest", 2), "chest" => ("chest", 3), "spine2" | "spine02" => ("chest", 4), "spine3" | "spine03" => ("chest", 5), "upperchest" => ("chest", 6),
        "head" => ("head", 1),
        "arm" | "upperarm" => ("shoulder", 1), "forearm" | "lowerarm" => ("elbow", 1), "hand" => ("hand", 1),
        "upleg" | "upperleg" | "thigh" => ("hip", 1), "leg" | "lowerleg" | "calf" | "shin" => ("knee", 1), "foot" => ("foot", 1),
        _ => return None };
    let full = match (tgt, side) {
        ("hips", None) => "hips", ("chest", None) => "chest", ("head", None) => "head",
        ("shoulder" | "elbow" | "hand" | "hip" | "knee" | "foot", Some(l)) => { let p = if l { "l_" } else { "r_" }; return TARGETS.iter().position(|t| *t == format!("{p}{tgt}")).map(|i| (i, rank)); }
        _ => return None };
    TARGETS.iter().position(|t| *t == full).map(|i| (i, rank))
}

/// For each of our 15 targets, the source bone index that drives it (best-ranked match).
pub fn map_bones(names: &[String]) -> [Option<usize>; 15] {
    let mut out = [None; 15]; let mut best = [0u8; 15];
    for (i, n) in names.iter().enumerate() { if let Some((t, r)) = classify(n) { if r > best[t] { best[t] = r; out[t] = Some(i); } } }
    out
}

/// Names of required bones a source lacks (hips + both legs + both arms + head), so authors get a clear message.
pub fn missing(map: &[Option<usize>; 15]) -> Vec<&'static str> {
    TARGETS.iter().enumerate().filter(|(i, t)| map[*i].is_none() && !t.ends_with("_hand") && !t.ends_with("_foot") && **t != "chest").map(|(_, t)| *t).collect()
}

/// Our body rig's bind data: (parent, local bind translation) for joints 0..17.
pub fn body_binds() -> Vec<(Option<usize>, Vec3)> {
    let r = crate::animation::Rig::body();
    (0..r.joints.len()).map(|i| (r.joints[i].parent, r.joints[i].local_bind.w_axis.truncate())).collect()
}

fn global_mats(src: &Source, t: &[Vec3], r: &[Quat]) -> Vec<Mat4> {
    let mut g: Vec<Mat4> = Vec::with_capacity(t.len());
    for i in 0..t.len() { let l = Mat4::from_scale_rotation_translation(src.bind_s[i], r[i], t[i]); g.push(src.parent[i].map_or(l, |p| g[p] * l)); }
    g
}
fn rot_of(m: &Mat4) -> Quat { let (_, r, _) = m.to_scale_rotation_translation(); r }

/// Retarget one source clip to our body rig. Returns an animctl clip with one track per body joint (17).
pub fn retarget(src: &Source, clip: &SrcClip, map: &[Option<usize>; 15], looping: bool) -> Clip {
    let binds = body_binds();
    let n = BODY_JOINTS;
    let frames = ((clip.duration * SAMPLE_FPS).ceil() as usize).max(1) + 1;
    let g_bind = global_mats(src, &src.bind_t, &src.bind_r);
    let bind_rot_inv: Vec<Quat> = g_bind.iter().map(|m| rot_of(m).inverse()).collect();
    let hips_src = map[0];
    let ratio = hips_src.map(|h| { let y = g_bind[h].w_axis.y; if y > 0.05 { binds[0].1.y / y } else { 1.0 } }).unwrap_or(1.0);
    let mut tracks: Vec<Vec<Key>> = (0..n).map(|_| Vec::with_capacity(frames)).collect();
    for f in 0..frames {
        let time = (f as f32 / SAMPLE_FPS).min(clip.duration);
        let (mut t, mut r) = (src.bind_t.clone(), src.bind_r.clone());
        for (i, b) in clip.bones.iter().enumerate() {
            if let Some(c) = &b.t { let v = sample(c, time); t[i] = Vec3::new(v[0], v[1], v[2]); }
            if let Some(c) = &b.r { r[i] = sample_q(c, time); }
        }
        let g = global_mats(src, &t, &r);
        // target global rotations, parent before child
        let mut tg = vec![Quat::IDENTITY; n]; let mut local = vec![Quat::IDENTITY; n];
        for j in 0..n {
            if j < 15 { if let Some(s) = map[j] { tg[j] = (rot_of(&g[s]) * bind_rot_inv[s]).normalize(); } else { tg[j] = binds[j].0.map_or(Quat::IDENTITY, |p| tg[p]); } }
            else { tg[j] = binds[j].0.map_or(Quat::IDENTITY, |p| tg[p]); }
            local[j] = binds[j].0.map_or(tg[j], |p| (tg[p].inverse() * tg[j]).normalize());
        }
        let mut root_off = Vec3::ZERO;
        if let Some(h) = hips_src { root_off = (g[h].w_axis.truncate() - g_bind[h].w_axis.truncate()) * ratio; }
        for j in 0..n {
            let mut tr = binds[j].1; if j == 0 { tr += root_off; }
            tracks[j].push(Key { time, bone: Bone { t: tr, r: local[j] } });
        }
    }
    Clip { name: clip.name.clone(), duration: clip.duration, looping, tracks }
}

// ---- tiny base64 (project files carry binary glb as text) ----
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn b64_encode(d: &[u8]) -> String {
    let mut s = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(B64[(n >> 18) as usize & 63] as char); s.push(B64[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' }); s.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    s
}
pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4); let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = B64.iter().position(|&x| x == ch)? as u32; acc = acc << 6 | v; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    fn f32s(v: &[f32]) -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() }
    /// A Mixamo-style skeleton (prefix, Armature scaled 0.01 and turned) with one clip: left thigh swings 90 degrees about X
    /// over one second while the hips rise 20 units (cm). Returned as a self-contained .gltf.
    pub fn mixamo_like() -> Vec<u8> {
        let q = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let mut buf = f32s(&[0.0, 1.0]);               // 0..8 times
        buf.extend(f32s(&[0.0, 0.0, 0.0, 1.0, q.x, q.y, q.z, q.w])); // 8..40 rotation
        buf.extend(f32s(&[0.0, 100.0, 0.0, 0.0, 120.0, 0.0])); // 40..64 translation of hips (cm)
        let b64 = b64_encode(&buf);
        let nodes = r#"[
          {"name":"Armature","children":[1],"scale":[0.01,0.01,0.01]},
          {"name":"mixamorig:Hips","translation":[0,100,0],"children":[2,3,5,7,9,11]},
          {"name":"mixamorig:Spine","translation":[0,10,0],"children":[]},
          {"name":"mixamorig:LeftUpLeg","translation":[10,-5,0],"children":[4]},
          {"name":"mixamorig:LeftLeg","translation":[0,-40,0]},
          {"name":"mixamorig:RightUpLeg","translation":[-10,-5,0],"children":[6]},
          {"name":"mixamorig:RightLeg","translation":[0,-40,0]},
          {"name":"mixamorig:LeftArm","translation":[20,60,0],"children":[8]},
          {"name":"mixamorig:LeftForeArm","translation":[0,-25,0]},
          {"name":"mixamorig:RightArm","translation":[-20,60,0],"children":[10]},
          {"name":"mixamorig:RightForeArm","translation":[0,-25,0]},
          {"name":"mixamorig:Head","translation":[0,70,0]} ]"#;
        let json = format!(r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":{nodes},
          "buffers":[{{"byteLength":{len},"uri":"data:application/octet-stream;base64,{b64}"}}],
          "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":8}},{{"buffer":0,"byteOffset":8,"byteLength":32}},{{"buffer":0,"byteOffset":40,"byteLength":24}}],
          "accessors":[{{"bufferView":0,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]}},{{"bufferView":1,"componentType":5126,"count":2,"type":"VEC4"}},{{"bufferView":2,"componentType":5126,"count":2,"type":"VEC3"}}],
          "animations":[{{"name":"Kick","samplers":[{{"input":0,"output":1}},{{"input":0,"output":2}}],"channels":[{{"sampler":0,"target":{{"node":3,"path":"rotation"}}}},{{"sampler":1,"target":{{"node":1,"path":"translation"}}}}]}}]}}"#, len = buf.len());
        json.into_bytes()
    }
    #[test] fn base64_round_trips() { for n in 0..40 { let d: Vec<u8> = (0..n as u8).collect(); assert_eq!(b64_decode(&b64_encode(&d)).unwrap(), d); } assert!(b64_decode("a*b").is_none()); }
    #[test] fn bone_names_from_every_common_rig_resolve() {
        let l = |n| classify(n).map(|(i, _)| TARGETS[i]);
        assert_eq!(l("mixamorig:LeftUpLeg"), Some("l_hip")); assert_eq!(l("mixamorig:LeftLeg"), Some("l_knee")); assert_eq!(l("mixamorig:RightForeArm"), Some("r_elbow"));
        assert_eq!(l("leftUpperArm"), Some("l_shoulder")); assert_eq!(l("rightLowerLeg"), Some("r_knee")); assert_eq!(l("J_Bip_L_Hand"), Some("l_hand"));
        assert_eq!(l("upperarm_l"), Some("l_shoulder")); assert_eq!(l("thigh_r"), Some("r_hip")); assert_eq!(l("calf_l"), Some("l_knee")); assert_eq!(l("pelvis"), Some("hips"));
        assert_eq!(l("upper_arm.R"), Some("r_shoulder")); assert_eq!(l("Bip01 L Foot"), Some("l_foot"));
        assert_eq!(l("mixamorig:LeftHandThumb1"), None); assert_eq!(l("mixamorig:LeftShoulder"), None); assert_eq!(l("Armature"), None);
        let m = map_bones(&["Hips".into(), "Spine".into(), "Spine1".into(), "Spine2".into(), "Head".into()]); assert_eq!(m[1], Some(3), "Spine2 beats Spine for chest");
    }
    #[test] fn imports_a_skeleton_and_its_clip() {
        let s = import(&mixamo_like()).unwrap();
        assert_eq!(s.clips.len(), 1); assert_eq!(s.clips[0].name, "Kick"); assert!((s.clips[0].duration - 1.0).abs() < 1e-6);
        assert_eq!(s.names[0], "Armature"); assert!(s.names.iter().any(|n| n == "mixamorig:LeftUpLeg"));
        let m = map_bones(&s.names); assert!(!missing(&m).contains(&"l_hip") && !missing(&m).contains(&"l_hand"), "hands and feet are optional");
        assert!(missing(&map_bones(&["Hips".into()])).contains(&"l_knee"));
        assert!(import(b"not a gltf").is_err());
    }
    #[test] fn retargeting_carries_the_motion_and_scales_the_hips() {
        let s = import(&mixamo_like()).unwrap(); let m = map_bones(&s.names);
        let c = retarget(&s, &s.clips[0], &m, false);
        assert_eq!(c.tracks.len(), BODY_JOINTS); assert!((c.duration - 1.0).abs() < 1e-6);
        let first = c.sample(0.0); let last = c.sample(1.0);
        // l_hip is joint 12: starts at rest, ends 90 degrees about X
        assert!(first[12].r.angle_between(Quat::IDENTITY) < 1e-4, "rest at t=0");
        assert!((last[12].r.angle_between(Quat::IDENTITY) - std::f32::consts::FRAC_PI_2).abs() < 0.02, "{}", last[12].r.angle_between(Quat::IDENTITY));
        assert!(last[9].r.angle_between(Quat::IDENTITY) < 1e-4, "the other leg did not move");
        // hips rose 20 cm on a 1 m source hip height -> 0.2 * our 0.94 m hip height
        assert!(((last[0].t.y - first[0].t.y) - 0.2 * 0.94).abs() < 0.01, "{}", last[0].t.y - first[0].t.y);
        assert!(c.tracks.iter().flatten().all(|k| k.bone.r.is_finite() && k.bone.t.is_finite()));
    }
}
