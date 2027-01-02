//! Mocap in: BVH parser + name-based retarget, and a loader for 52-channel ARKit curve files
//! (the same JSON `face_perf::bake_json` writes, which a GPU worker converts Audio2Face-3D output into).
//! Retarget limits (honest): assumes both skeletons share a rest pose (T/A-pose) and copies local rotations by joint name;
//! it does not do bone-length IK retargeting or foot-contact cleanup. FBX is not parsed (export BVH/GLB first).
use crate::facial_channels::{Controls, NAMES};
use glam::{Quat, Vec3};

#[derive(Debug, Clone)]
pub struct Bvh { pub names: Vec<String>, pub parent: Vec<Option<usize>>, pub offset: Vec<Vec3>, pub fps: f32, pub root: Vec<Vec3>, pub rots: Vec<Vec<Quat>> }

#[derive(Clone, Copy, PartialEq, Debug)] enum Ch { Px, Py, Pz, Rx, Ry, Rz }

pub fn parse_bvh(text: &str) -> Result<Bvh, String> {
    let tok: Vec<&str> = text.split_whitespace().collect(); let mut i = 0;
    let (mut names, mut parent, mut offset, mut chans): (Vec<String>, Vec<Option<usize>>, Vec<Vec3>, Vec<Vec<Ch>>) = (vec![], vec![], vec![], vec![]);
    let mut stack: Vec<usize> = vec![]; let mut pending_end = false;
    if tok.get(i) != Some(&"HIERARCHY") { return Err("missing HIERARCHY".into()); } i += 1;
    let num = |t: Option<&&str>| -> Result<f32, String> { t.ok_or("unexpected end")?.parse::<f32>().map_err(|e| e.to_string()) };
    while i < tok.len() && tok[i] != "MOTION" {
        match tok[i] {
            "ROOT" | "JOINT" => { names.push(tok.get(i + 1).ok_or("name")?.to_string()); parent.push(stack.last().copied()); offset.push(Vec3::ZERO); chans.push(vec![]); i += 2; }
            "End" => { pending_end = true; i += 2; }
            "{" => { if pending_end { stack.push(usize::MAX); } else { stack.push(names.len() - 1); } pending_end = false; i += 1; }
            "}" => { stack.pop(); i += 1; }
            "OFFSET" => { let v = Vec3::new(num(tok.get(i + 1))?, num(tok.get(i + 2))?, num(tok.get(i + 3))?); if let Some(&j) = stack.last() { if j != usize::MAX { offset[j] = v; } } i += 4; }
            "CHANNELS" => {
                let n: usize = tok.get(i + 1).ok_or("channels")?.parse().map_err(|_| "bad channel count")?; let j = names.len() - 1;
                for k in 0..n { chans[j].push(match *tok.get(i + 2 + k).ok_or("channel name")? { "Xposition" => Ch::Px, "Yposition" => Ch::Py, "Zposition" => Ch::Pz, "Xrotation" => Ch::Rx, "Yrotation" => Ch::Ry, "Zrotation" => Ch::Rz, o => return Err(format!("unknown channel {o}")) }); }
                i += 2 + n;
            }
            _ => i += 1,
        }
    }
    if names.is_empty() { return Err("no joints".into()); }
    i += 1; // MOTION
    if tok.get(i) != Some(&"Frames:") { return Err("missing Frames".into()); }
    let frames: usize = tok.get(i + 1).ok_or("frames")?.parse().map_err(|_| "bad frame count")?;
    if tok.get(i + 2) != Some(&"Frame") || tok.get(i + 3) != Some(&"Time:") { return Err("missing Frame Time".into()); }
    let dt = num(tok.get(i + 4))?; if dt <= 0.0 { return Err("frame time must be > 0".into()); } i += 5;
    let per: usize = chans.iter().map(|c| c.len()).sum();
    if tok.len() - i < frames * per { return Err(format!("expected {} values, found {}", frames * per, tok.len() - i)); }
    let (mut root, mut rots) = (Vec::new(), Vec::new());
    for f in 0..frames {
        let mut k = i + f * per; let mut rp = Vec3::ZERO; let mut fr = Vec::new();
        for (j, cs) in chans.iter().enumerate() {
            let mut q = Quat::IDENTITY;
            for c in cs {
                let v = num(tok.get(k))?; k += 1;
                match c { Ch::Px => if j == 0 { rp.x = v }, Ch::Py => if j == 0 { rp.y = v }, Ch::Pz => if j == 0 { rp.z = v },
                    Ch::Rx => q *= Quat::from_rotation_x(v.to_radians()), Ch::Ry => q *= Quat::from_rotation_y(v.to_radians()), Ch::Rz => q *= Quat::from_rotation_z(v.to_radians()) }
            }
            fr.push(q);
        }
        root.push(rp); rots.push(fr);
    }
    Ok(Bvh { names, parent, offset, fps: 1.0 / dt, root, rots })
}

/// Lower-case, strip mixamo/namespace prefixes and separators, then map common aliases to one canonical name.
pub fn canon(name: &str) -> String {
    let n: String = name.rsplit(':').next().unwrap_or(name).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let n = n.trim_start_matches("mixamorig").to_string();
    let n = n.replace("leftupleg", "lthigh").replace("rightupleg", "rthigh").replace("leftleg", "lshin").replace("rightleg", "rshin")
        .replace("leftarm", "lupperarm").replace("rightarm", "rupperarm").replace("leftforearm", "lforearm").replace("rightforearm", "rforearm")
        .replace("leftfoot", "lfoot").replace("rightfoot", "rfoot").replace("lefthand", "lhand").replace("righthand", "rhand")
        .replace("leftshoulder", "lclavicle").replace("rightshoulder", "rclavicle");
    match n.as_str() { "pelvis" | "hip" | "hips" | "root" => "hips".into(), "spine1" | "chest" => "spine1".into(), "spine2" | "upperchest" => "spine2".into(), o => o.into() }
}

#[derive(Debug, Clone)]
pub struct Clip { pub fps: f32, pub names: Vec<String>, pub root: Vec<Vec3>, pub rots: Vec<Vec<Quat>>, pub unmapped: Vec<String>, pub missing: Vec<String> }

/// Retarget by joint name. `root_scale` = target hip height / source hip height. Joints the source lacks stay at identity (listed in `missing`).
pub fn retarget(src: &Bvh, target_names: &[&str], root_scale: f32) -> Clip {
    let sc: Vec<String> = src.names.iter().map(|n| canon(n)).collect();
    let map: Vec<Option<usize>> = target_names.iter().map(|t| { let c = canon(t); sc.iter().position(|s| *s == c) }).collect();
    let missing = target_names.iter().zip(&map).filter(|(_, m)| m.is_none()).map(|(t, _)| t.to_string()).collect();
    let used: std::collections::HashSet<usize> = map.iter().flatten().copied().collect();
    let unmapped = src.names.iter().enumerate().filter(|(i, _)| !used.contains(i)).map(|(_, n)| n.clone()).collect();
    let rots = src.rots.iter().map(|f| map.iter().map(|m| m.map_or(Quat::IDENTITY, |j| f[j])).collect()).collect();
    Clip { fps: src.fps, names: target_names.iter().map(|s| s.to_string()).collect(), root: src.root.iter().map(|p| *p * root_scale).collect(), rots, unmapped, missing }
}

/// Loads `{fps, channels:[52 names], frames:[[52 floats]...]}`. Channels may be in any order and may omit some; unknown names are an error.
pub fn parse_arkit_curves(json: &str) -> Result<(f32, Vec<Controls>), String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let fps = v["fps"].as_f64().ok_or("missing fps")? as f32; if !(fps > 0.0) { return Err("fps must be > 0".into()); }
    let ch: Vec<usize> = v["channels"].as_array().ok_or("missing channels")?.iter().map(|c| { let n = c.as_str().unwrap_or(""); NAMES.iter().position(|x| *x == n).ok_or(format!("unknown channel {n}")) }).collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for f in v["frames"].as_array().ok_or("missing frames")? {
        let row = f.as_array().ok_or("frame not an array")?; if row.len() != ch.len() { return Err("frame width != channel count".into()); }
        let mut c = Controls::default();
        for (k, &i) in ch.iter().enumerate() { let w = row[k].as_f64().ok_or("non-number")? as f32; if !w.is_finite() { return Err("non-finite weight".into()); } c.0[i] = w.clamp(0.0, 1.0); }
        out.push(c);
    }
    Ok((fps, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    const BVH: &str = "HIERARCHY\nROOT Hips\n{\n OFFSET 0 100 0\n CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation\n JOINT LeftUpLeg\n {\n  OFFSET 10 0 0\n  CHANNELS 3 Zrotation Xrotation Yrotation\n  End Site\n  {\n   OFFSET 0 -40 0\n  }\n }\n}\nMOTION\nFrames: 2\nFrame Time: 0.0333333\n0 100 0 0 0 0 0 0 0\n10 100 5 90 0 0 0 45 0\n";
    #[test] fn parses_hierarchy_and_motion() {
        let b = parse_bvh(BVH).unwrap();
        assert_eq!(b.names, vec!["Hips", "LeftUpLeg"]); assert_eq!(b.parent, vec![None, Some(0)]); assert_eq!(b.offset[1], Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(b.rots.len(), 2); assert!((b.fps - 30.0).abs() < 0.01); assert_eq!(b.root[1], Vec3::new(10.0, 100.0, 5.0));
        let q = b.rots[1][0]; assert!((q.to_scaled_axis().z - 90f32.to_radians()).abs() < 1e-4, "hips z-rot");
        let l = b.rots[1][1]; assert!((l.to_scaled_axis().x - 45f32.to_radians()).abs() < 1e-4, "leg x-rot");
    }
    #[test] fn rejects_truncated_and_bad_input() {
        assert!(parse_bvh("nope").is_err()); assert!(parse_bvh(&BVH.replace("0 100 0 0 0 0 0 0 0\n10 100 5 90 0 0 0 45 0\n", "0 100 0")).is_err());
        assert!(parse_bvh(&BVH.replace("Frame Time: 0.0333333", "Frame Time: 0")).is_err()); assert!(parse_bvh(&BVH.replace("Xposition", "Wposition")).is_err());
    }
    #[test] fn retarget_maps_aliases_scales_root_and_reports_gaps() {
        let b = parse_bvh(BVH).unwrap();
        let c = retarget(&b, &["pelvis", "mixamorig:LeftUpLeg", "spine1"], 0.5);
        assert_eq!(c.missing, vec!["spine1"]); assert!(c.unmapped.is_empty());
        assert_eq!(c.root[1], Vec3::new(5.0, 50.0, 2.5)); assert!((c.rots[1][1].to_scaled_axis().x - 45f32.to_radians()).abs() < 1e-4);
        assert_eq!(c.rots[1][2], Quat::IDENTITY);
    }
    #[test] fn arkit_curves_roundtrip_and_validate() {
        let p = crate::face_perf::Performance::speak("hello", crate::face_perf::Emotion::Neutral, 0.0, 1);
        let (fps, f) = parse_arkit_curves(&crate::face_perf::bake_json(&p, 30.0)).unwrap();
        assert_eq!(fps, 30.0); assert_eq!(f, p.bake(30.0, crate::face_perf::total_time(&p.keys) + 0.3));
        assert!(parse_arkit_curves(r#"{"fps":30,"channels":["bogus"],"frames":[[0.5]]}"#).is_err());
        assert!(parse_arkit_curves(r#"{"fps":30,"channels":["jawOpen"],"frames":[[0.5,0.1]]}"#).is_err());
        let (_, g) = parse_arkit_curves(r#"{"fps":24,"channels":["jawOpen"],"frames":[[3.0]]}"#).unwrap(); assert_eq!(g[0].get("jawOpen"), 1.0);
    }
}
