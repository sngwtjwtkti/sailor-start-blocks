//! Auto face rigger: bakes the 52 ARKit morph targets onto ANY head mesh from five landmarks.
//! Targets come from the engine's anatomical displacement fields (`facial_channels::target`), so no ML and no licensed data.
//! Landmarks: pass your own (best) or use `estimate_landmarks`, a bounding-box PROPORTION heuristic that assumes the head is
//! upright, faces +Z, includes the full face and is roughly human. It is approximate; a wrong estimate gives a wrong rig,
//! so run `char_accept` and look at the result. Inner mouth (teeth/tongue meshes) is not built here.
use crate::facial_channels::{target, NAMES};
use crate::facs::Landmarks;
use glam::Vec3;

pub fn estimate_landmarks(v: &[Vec3]) -> Result<Landmarks, String> {
    if v.len() < 8 { return Err("too few vertices".into()); }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in v { if !p.is_finite() { return Err("non-finite vertex".into()); } lo = lo.min(*p); hi = hi.max(*p); }
    let s = hi - lo; if s.min_element() <= 1e-6 { return Err("degenerate head".into()); }
    let cx = (lo.x + hi.x) * 0.5;
    let y = |f: f32| lo.y + s.y * f;
    // front surface depth at a height/side: the max z among vertices near that column
    let front = |fy: f32, fx: f32| -> f32 {
        let (py, px) = (y(fy), cx + s.x * fx);
        v.iter().filter(|p| (p.y - py).abs() < s.y * 0.04 && (p.x - px).abs() < s.x * 0.06).map(|p| p.z).fold(lo.z, f32::max)
    };
    let eye = |sx: f32| Vec3::new(cx + s.x * sx, y(0.58), front(0.58, sx) - s.z * 0.03);
    Ok(Landmarks {
        eyes: [eye(-0.17), eye(0.17)], eye_radius: s.x * 0.065,
        nose_tip: Vec3::new(cx, y(0.43), front(0.43, 0.0)),
        mouth: Vec3::new(cx, y(0.27), front(0.27, 0.0)), mouth_half_width: s.x * 0.17,
        chin: Vec3::new(cx, y(0.03), front(0.05, 0.0)),
    })
}

/// Channels that cannot move a surface-only head: they need tongue/teeth geometry (not generated here).
pub const NEEDS_INNER_MOUTH: [&str; 1] = ["tongueOut"];

/// Returns (names, per-vertex deltas) for all 52 channels, in `NAMES` order.
pub fn bake_morphs(verts: &[Vec3], l: &Landmarks) -> (Vec<String>, Vec<Vec<[f32; 3]>>) {
    let names = NAMES.iter().map(|s| s.to_string()).collect();
    let deltas = (0..52).map(|i| verts.iter().map(|q| { let d = target(l, i, *q); [d.x, d.y, d.z] }).collect()).collect();
    (names, deltas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::char_accept::{accept, CharacterData, Tier};
    /// A head-ish ellipsoid facing +Z, ~0.22 wide, 0.26 tall, 0.24 deep, with a nose bump.
    fn head() -> (Vec<Vec3>, Vec<u32>) {
        let (nu, nv) = (48usize, 64usize); let mut v = Vec::new();
        for a in 0..=nu { let th = std::f32::consts::PI * a as f32 / nu as f32; for b in 0..nv {
            let ph = 2.0 * std::f32::consts::PI * b as f32 / nv as f32;
            let mut p = Vec3::new(0.11 * th.sin() * ph.cos(), 0.13 * th.cos(), 0.12 * th.sin() * ph.sin());
            if p.z > 0.0 && p.x.abs() < 0.02 && p.y.abs() < 0.03 { p.z += 0.015; }
            v.push(p);
        } }
        let mut idx = Vec::new();
        for a in 0..nu { for b in 0..nv { let (i, j) = (a * nv + b, a * nv + (b + 1) % nv); let (k, l) = (i + nv, j + nv);
            idx.extend([i as u32, k as u32, j as u32, j as u32, k as u32, l as u32]); } }
        (v, idx)
    }
    #[test] fn estimated_landmarks_are_sane_on_a_head() {
        let (v, _) = head(); let l = estimate_landmarks(&v).unwrap();
        assert!(l.eyes[0].x < 0.0 && l.eyes[1].x > 0.0 && l.eyes[0].y > l.nose_tip.y && l.nose_tip.y > l.mouth.y && l.mouth.y > l.chin.y);
        assert!(l.eyes[0].z > 0.0 && l.mouth_half_width > 0.0 && l.eye_radius > 0.0);
        assert!(estimate_landmarks(&[Vec3::ZERO; 3]).is_err()); assert!(estimate_landmarks(&vec![Vec3::new(f32::NAN, 0.0, 0.0); 9]).is_err());
    }
    #[test] fn baked_rig_passes_the_morph_acceptance_checks() {
        let (v, idx) = head(); let l = estimate_landmarks(&v).unwrap(); let (names, deltas) = bake_morphs(&v, &l);
        let n = v.len();
        let c = CharacterData { name: "auto".into(), positions: v.iter().map(|p| [p.x, p.y, p.z]).collect(), indices: idx, joint_count: 1,
            joints: vec![[0; 4]; n], weights: vec![[1.0, 0.0, 0.0, 0.0]; n], morph_names: names, morph_deltas: deltas, texture_px: vec![2048; 2] };
        let r = accept(&c, Tier::Hero);
        let bad: Vec<_> = r.iter().filter(|x| !x.pass).map(|x| format!("{}: {}", x.name, x.detail)).collect();
        // The ONLY expected failure on a surface-only head is the tongue, which needs inner-mouth geometry.
        assert_eq!(bad, vec!["morphs_nontrivial: flat: tongueOut".to_string()], "{bad:#?}");
        assert_eq!(NEEDS_INNER_MOUTH, ["tongueOut"]);
    }
    #[test] fn jaw_open_moves_the_lower_face_down_and_leaves_the_forehead() {
        let (v, _) = head(); let l = estimate_landmarks(&v).unwrap(); let (names, d) = bake_morphs(&v, &l);
        let j = names.iter().position(|n| n == "jawOpen").unwrap();
        let (mut low, mut high) = (0.0f32, 0.0f32);
        for (p, dv) in v.iter().zip(&d[j]) { if p.y < l.mouth.y - 0.02 && p.z > 0.0 { low = low.min(dv[1]); } if p.y > l.eyes[0].y + 0.03 { high = high.max(dv[1].abs()); } }
        assert!(low < -0.005, "lower face should drop, got {low}"); assert!(high < 1e-3, "forehead should stay, got {high}");
    }
}
