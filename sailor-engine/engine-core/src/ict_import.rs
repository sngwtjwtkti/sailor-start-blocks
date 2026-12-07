//! Importer for the ICT Face Model "Light" (USC ICT, repo licence MIT: github.com/ICT-VGL/ICT-FaceKit), the licence-safe photoreal-topology head base:
//! 26,719 vertices with teeth, gums, eyeballs, eyelashes and 53 ARKit-named expression OBJs. The 387 MB data is NOT vendored in this repo:
//! point `--import-ict <FaceXModel dir>` at a clone. Units cm -> metres. The Light model ships no albedo/normal textures and no tongueOut shape.
//! Part index ranges below were measured on generic_neutral_mesh.obj (connected components of its faces); they are specific to this model.
//! `tongueOut` is a HEURISTIC region push (the tongue is merged into the mouth-socket component): check it visually before trusting it.
use crate::char_accept::CharacterData;
use crate::facial_channels::NAMES;

pub const VERTS: usize = 26_719;
const HEAD: std::ops::Range<usize> = 0..14_062;
const MOUTH: std::ops::Range<usize> = 14_062..17_039;
const LOWER_TEETH: std::ops::Range<usize> = 19_247..21_451;
const EYEBALLS: std::ops::Range<usize> = 21_451..24_591;

pub fn parse_obj_vertices(text: &str) -> Vec<[f32; 3]> {
    text.lines().filter(|l| l.starts_with("v ")).filter_map(|l| { let mut it = l.split_whitespace().skip(1).map(|x| x.parse::<f32>());
        Some([it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?]) }).collect()
}

/// ARKit channel -> ICT file stems whose deltas are summed. `None` = not in ICT (synthesised).
pub fn ict_sources(arkit: &str) -> Option<Vec<String>> {
    if arkit == "tongueOut" { return None; }
    if matches!(arkit, "jawLeft" | "jawRight" | "mouthLeft" | "mouthRight") { return Some(vec![arkit.to_string()]); } // single shapes in ICT
    if matches!(arkit, "cheekPuff" | "browInnerUp") { return Some(vec![format!("{arkit}_L"), format!("{arkit}_R")]); } // sided in ICT, single in ARKit
    if let Some(b) = arkit.strip_suffix("Left") { return Some(vec![format!("{b}_L")]); }
    if let Some(b) = arkit.strip_suffix("Right") { return Some(vec![format!("{b}_R")]); }
    Some(vec![arkit.to_string()])
}

/// Heuristic tongue-out delta (metres): central lower mouth-socket vertices push forward (+Z) and curl up slightly.
pub fn synth_tongue_out(neutral_cm: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut d = vec![[0.0f32; 3]; neutral_cm.len()];
    for i in MOUTH {
        if let Some(p) = neutral_cm.get(i) {
            if p[0].abs() < 1.8 && p[1] > -4.6 && p[1] < -1.4 && p[2] > 5.5 {
                let w = (1.0 - (p[0].abs() / 1.8)).powi(2) * ((p[2] - 5.5) / 5.0).clamp(0.0, 1.0);
                d[i] = [0.0, 0.003 * w, 0.025 * w];
            }
        }
    }
    d
}

pub fn build(neutral_obj: &str, load_expr: &dyn Fn(&str) -> Result<String, String>, identity: &str) -> Result<CharacterData, String> {
    let n = parse_obj_vertices(neutral_obj);
    if n.len() != VERTS { return Err(format!("expected {VERTS} vertices in the neutral mesh, found {}", n.len())); }
    let mut morph_deltas = Vec::new();
    for name in NAMES.iter() {
        let delta: Vec<[f32; 3]> = match ict_sources(name) {
            None => synth_tongue_out(&n).iter().map(|v| *v).collect(),
            Some(srcs) => {
                let mut acc = vec![[0.0f32; 3]; VERTS];
                for s in srcs {
                    let v = parse_obj_vertices(&load_expr(&s).map_err(|e| format!("{s}: {e}"))?);
                    if v.len() != VERTS { return Err(format!("{s}: {} vertices, expected {VERTS}", v.len())); }
                    for i in 0..VERTS { for k in 0..3 { acc[i][k] += (v[i][k] - n[i][k]) * 0.01; } }
                }
                acc
            }
        };
        morph_deltas.push(delta);
    }
    // synthetic tongue is already metres; real ones converted above
    let positions: Vec<[f32; 3]> = n.iter().map(|p| [p[0] * 0.01, p[1] * 0.01, p[2] * 0.01]).collect();
    // joints: 0 head, 1 jaw, 2 eye-right(+x), 3 eye-left(-x)
    let (mut joints, mut weights) = (vec![[0u16; 4]; VERTS], vec![[1.0f32, 0.0, 0.0, 0.0]; VERTS]);
    for i in 0..VERTS {
        if LOWER_TEETH.contains(&i) { joints[i] = [1, 0, 0, 0]; }
        else if MOUTH.contains(&i) { joints[i] = [0, 1, 0, 0]; weights[i] = [0.5, 0.5, 0.0, 0.0]; }
        else if EYEBALLS.contains(&i) { joints[i] = [if n[i][0] > 0.0 { 2 } else { 3 }, 0, 0, 0]; }
        let _ = HEAD;
    }
    // faces
    let mut indices = Vec::new();
    for l in neutral_obj.lines().filter(|l| l.starts_with("f ")) {
        let f: Vec<u32> = l.split_whitespace().skip(1).filter_map(|t| t.split('/').next()?.parse::<u32>().ok().map(|x| x - 1)).collect();
        for k in 1..f.len().saturating_sub(1) { indices.extend([f[0], f[k], f[k + 1]]); }
    }
    let _ = identity;
    Ok(CharacterData { name: "ict-face-light".into(), positions, indices, joint_count: 4, joints, weights,
        morph_names: NAMES.iter().map(|s| s.to_string()).collect(), morph_deltas, texture_px: vec![] })
}

pub fn load_dir(dir: &str) -> Result<CharacterData, String> {
    let rd = |stem: &str| std::fs::read_to_string(format!("{dir}/{stem}.obj")).map_err(|e| e.to_string());
    build(&rd("generic_neutral_mesh")?, &|s| rd(s), dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn names_map_to_ict_files() {
        assert_eq!(ict_sources("mouthSmileLeft").unwrap(), vec!["mouthSmile_L"]); assert_eq!(ict_sources("browInnerUp").unwrap(), vec!["browInnerUp_L", "browInnerUp_R"]);
        assert_eq!(ict_sources("cheekPuff").unwrap().len(), 2); assert_eq!(ict_sources("jawLeft").unwrap(), vec!["jawLeft"]); assert!(ict_sources("tongueOut").is_none());
        // every ARKit channel except tongueOut resolves to something
        assert!(NAMES.iter().filter(|n| **n != "tongueOut").all(|n| ict_sources(n).is_some()));
    }
    #[test] fn tongue_moves_only_mouth_socket_center_forward() {
        let mut n = vec![[0.0f32, 0.0, 0.0]; VERTS]; n[14_100] = [0.0, -3.0, 9.0]; n[14_101] = [3.0, -3.0, 9.0]; n[100] = [0.0, -3.0, 9.0];
        let d = synth_tongue_out(&n); assert!(d[14_100][2] > 0.01); assert_eq!(d[14_101], [0.0; 3]); assert_eq!(d[100], [0.0; 3]);
    }
    #[test] fn rejects_wrong_model() { assert!(build("v 0 0 0\n", &|_| Ok(String::new()), "").is_err()); }
    /// Runs only when SAILOR_ICT_DIR points at a FaceXModel clone: the real data must pass the acceptance suite.
    #[test] fn real_ict_passes_acceptance_when_present() {
        let Ok(dir) = std::env::var("SAILOR_ICT_DIR") else { return };
        let c = load_dir(&dir).unwrap(); let r = crate::char_accept::accept(&c, crate::char_accept::Tier::Hero);
        let bad: Vec<_> = r.iter().filter(|x| !x.pass).map(|x| format!("{}: {}", x.name, x.detail)).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
