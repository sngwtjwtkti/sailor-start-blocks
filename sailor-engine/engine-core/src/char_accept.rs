//! Pass/fail acceptance suite for a rigged character (the gate before "AAA" is claimed).
//! Input is plain data (mesh + skin + 52 morph targets + texture sizes) so a GLB importer or the rig builder can feed it.
//! It checks measurable things only: budgets, finite numbers, skin-weight validity, the 52 ARKit targets
//! (present, non-trivial, bounded, left/right balanced) and that fixed lip-sync sentences deform the mesh sanely.
//! It cannot judge beauty: the art-director score and real-photo comparison stay separate human/AI gates.
use crate::face_perf::{Emotion, Performance};
use crate::facial_channels::NAMES;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Tier { Hero, Mobile }
impl Tier {
    fn tri_budget(self) -> usize { match self { Tier::Hero => 150_000, Tier::Mobile => 30_000 } }
    fn tex_mb(self) -> f64 { match self { Tier::Hero => 256.0, Tier::Mobile => 48.0 } }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CharacterData {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub joint_count: usize,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub morph_names: Vec<String>,
    pub morph_deltas: Vec<Vec<[f32; 3]>>,
    /// Square texture edge lengths in pixels (RGBA8 + mips assumed).
    pub texture_px: Vec<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Check { pub name: &'static str, pub pass: bool, pub detail: String }
fn chk(name: &'static str, pass: bool, detail: String) -> Check { Check { name, pass, detail } }

fn diag(p: &[[f32; 3]]) -> f32 {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in p { for i in 0..3 { lo[i] = lo[i].min(v[i]); hi[i] = hi[i].max(v[i]); } }
    ((0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f32>()).sqrt()
}
fn mag(d: &[[f32; 3]]) -> f32 { d.iter().map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()).sum() }

pub const SENTENCES: [&str; 5] = [
    "Maybe we should go back before the bridge breaks.",
    "She sells sea shells by the sea shore.",
    "Five quick wolves jumped over the very fat fox.",
    "Please bring me a big blue book.",
    "Look out! Run, now, run!",
];

pub fn accept(c: &CharacterData, tier: Tier) -> Vec<Check> {
    let mut out = Vec::new(); let n = c.positions.len();
    let tris = c.indices.len() / 3;
    out.push(chk("triangle_budget", c.indices.len() % 3 == 0 && tris <= tier.tri_budget() && tris > 0, format!("{tris} tris, budget {}", tier.tri_budget())));
    out.push(chk("indices_in_range", c.indices.iter().all(|&i| (i as usize) < n), format!("{n} vertices")));
    let finite = c.positions.iter().all(|v| v.iter().all(|x| x.is_finite())) && c.morph_deltas.iter().all(|m| m.iter().all(|v| v.iter().all(|x| x.is_finite())));
    out.push(chk("finite_numbers", finite, String::new()));
    let sized = c.joints.len() == n && c.weights.len() == n;
    let (mut bad_sum, mut bad_joint) = (0usize, 0usize);
    if sized { for (w, j) in c.weights.iter().zip(&c.joints) {
        let s: f32 = w.iter().sum();
        if w.iter().any(|x| *x < 0.0) || (s - 1.0).abs() > 1e-3 { bad_sum += 1; }
        if w.iter().zip(j).any(|(w, j)| *w > 0.0 && *j as usize >= c.joint_count) { bad_joint += 1; }
    } }
    out.push(chk("skin_weights_valid", sized && bad_sum == 0 && bad_joint == 0, format!("{bad_sum} vertices with bad sums, {bad_joint} with bad joints")));
    // morph targets
    let missing: Vec<&str> = NAMES.iter().copied().filter(|n| !c.morph_names.iter().any(|m| m == n)).collect();
    out.push(chk("morph_52_present", missing.is_empty(), if missing.is_empty() { "all 52".into() } else { format!("missing {}", missing.join(",")) }));
    let dg = diag(&c.positions).max(1e-6);
    let get = |name: &str| c.morph_names.iter().position(|m| m == name).map(|i| &c.morph_deltas[i]);
    let (mut flat, mut wild) = (Vec::new(), Vec::new());
    for name in NAMES.iter() { if let Some(d) = get(name) {
        if d.len() != n { wild.push(format!("{name}(len)")); continue; }
        let m = d.iter().map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()).fold(0.0f32, f32::max);
        if m < dg * 1e-4 { flat.push(*name); } if m > dg * 0.15 { wild.push(name.to_string()); }
    } }
    out.push(chk("morphs_nontrivial", flat.is_empty(), format!("flat: {}", flat.join(","))));
    out.push(chk("morphs_bounded", wild.is_empty(), format!("oversized/ill-sized: {}", wild.join(","))));
    let mut asym = Vec::new();
    for name in NAMES.iter().filter(|n| n.ends_with("Left")) {
        let r = name.replace("Left", "Right");
        if let (Some(a), Some(b)) = (get(name), get(&r)) { let (ma, mb) = (mag(a), mag(b)); if (ma - mb).abs() > 0.15 * ma.max(mb).max(1e-9) { asym.push(name.to_string()); } }
    }
    out.push(chk("morphs_left_right_balanced", asym.is_empty(), format!("unbalanced: {}", asym.join(","))));
    // lip-sync deformation
    let mut worst = 0.0f32; let mut closure_ok = true; let mut jaw_ok = true; let mut ranged = true;
    if missing.is_empty() && n > 0 && c.morph_deltas.iter().all(|m| m.len() == n) {
        for (k, s) in SENTENCES.iter().enumerate() {
            let p = Performance::speak(s, Emotion::Neutral, 0.0, 100 + k as u64);
            let frames = p.bake(30.0, crate::face_perf::total_time(&p.keys));
            let (mut jaw, mut close) = (0.0f32, 0.0f32);
            for f in &frames {
                if f.0.iter().any(|w| !(0.0..=1.0).contains(w)) { ranged = false; }
                jaw = jaw.max(f.get("jawOpen")); close = close.max(f.get("mouthClose"));
                let mut disp = 0.0f32;
                for (i, name) in NAMES.iter().enumerate() { let w = f.0[i]; if w == 0.0 { continue; } if let Some(d) = get(name) { for v in d { disp = disp.max(w * (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()); } } }
                worst = worst.max(disp);
            }
            if jaw < 0.3 { jaw_ok = false; }
            if s.to_lowercase().chars().any(|ch| matches!(ch, 'p' | 'b' | 'm')) && close < 0.8 { closure_ok = false; }
        }
    } else { ranged = false; }
    out.push(chk("lipsync_channels_in_range", ranged, String::new()));
    out.push(chk("lipsync_jaw_opens", jaw_ok && ranged, String::new()));
    out.push(chk("lipsync_lips_close_on_pbm", closure_ok && ranged, String::new()));
    out.push(chk("lipsync_deformation_bounded", ranged && worst < dg * 0.2, format!("worst single-vertex displacement {worst:.4} vs {:.4} limit", dg * 0.2)));
    let mb: f64 = c.texture_px.iter().map(|&p| (p as f64).powi(2) * 4.0 * 1.34 / 1_048_576.0).sum();
    out.push(chk("texture_memory", mb <= tier.tex_mb(), format!("{mb:.1} MB, budget {} MB", tier.tex_mb())));
    out
}
pub fn passed(r: &[Check]) -> bool { r.iter().all(|c| c.pass) }

#[cfg(test)]
mod tests {
    use super::*;
    pub fn fake(n_morph: usize) -> CharacterData {
        let n = 8usize; let positions: Vec<[f32; 3]> = (0..n).map(|i| [(i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32]).collect();
        let indices = vec![0, 1, 2, 1, 3, 2, 4, 5, 6];
        let morph_names: Vec<String> = NAMES.iter().take(n_morph).map(|s| s.to_string()).collect();
        let morph_deltas = morph_names.iter().map(|_| (0..n).map(|i| [0.0, 0.01 * (i as f32 + 1.0), 0.0]).collect()).collect();
        CharacterData { name: "t".into(), positions, indices, joint_count: 2, joints: vec![[0, 1, 0, 0]; n], weights: vec![[0.6, 0.4, 0.0, 0.0]; n], morph_names, morph_deltas, texture_px: vec![1024; 3] }
    }
    #[test] fn good_fake_passes() { let r = accept(&fake(52), Tier::Hero); assert!(passed(&r), "{:#?}", r.iter().filter(|c| !c.pass).collect::<Vec<_>>()); }
    #[test] fn missing_morphs_fail() { let r = accept(&fake(40), Tier::Hero); assert!(!passed(&r)); assert!(r.iter().any(|c| c.name == "morph_52_present" && !c.pass)); }
    #[test] fn bad_skin_budget_and_nan_are_caught() {
        let mut c = fake(52); c.weights[3] = [0.9, 0.4, 0.0, 0.0]; c.joints[2] = [5, 0, 0, 0]; c.weights[2] = [1.0, 0.0, 0.0, 0.0]; c.texture_px = vec![8192; 8];
        let r = accept(&c, Tier::Mobile); let failed: Vec<_> = r.iter().filter(|x| !x.pass).map(|x| x.name).collect();
        assert!(failed.contains(&"skin_weights_valid") && failed.contains(&"texture_memory"), "{failed:?}");
        let mut d = fake(52); d.positions[0][0] = f32::NAN; assert!(accept(&d, Tier::Hero).iter().any(|x| x.name == "finite_numbers" && !x.pass));
    }
    #[test] fn unbalanced_and_flat_morphs_are_caught() {
        let mut c = fake(52); let i = c.morph_names.iter().position(|m| m == "mouthSmileLeft").unwrap(); c.morph_deltas[i] = vec![[0.0; 3]; 8];
        let r = accept(&c, Tier::Hero); assert!(r.iter().any(|x| x.name == "morphs_nontrivial" && !x.pass)); assert!(r.iter().any(|x| x.name == "morphs_left_right_balanced" && !x.pass));
    }
}
