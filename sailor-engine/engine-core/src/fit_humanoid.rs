//! Fit the standard humanoid skeleton to any imported humanoid mesh (point cloud is enough).
//! Assumes Y up, facing +Z, standing in a T-pose or A-pose with arms out to the sides. Classical geometry, no model needed:
//! the crotch is where the leg silhouettes merge, the shoulders are where the silhouette is widest, the rest follows by proportion.
use crate::mocap::{Proportions, Skel};
use glam::Vec3;

#[derive(Clone, Debug)]
pub struct Fit { pub props: Proportions, pub skel: Skel, pub height: f32, pub crotch_y: f32, pub shoulder_y: f32, pub arm_span: f32,
    pub legs_split_found: bool, pub symmetric: bool, pub notes: Vec<String> }

fn clusters(xs: &mut Vec<f32>, gap: f32) -> usize { if xs.is_empty() { return 0; } xs.sort_by(|a, b| a.total_cmp(b)); 1 + xs.windows(2).filter(|w| w[1] - w[0] > gap).count() }

pub fn fit(points: &[Vec3]) -> Result<Fit, String> {
    if points.len() < 100 { return Err("too few points".into()); }
    let (min_y, max_y) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let h = max_y - min_y; if !(h > 0.1) { return Err("degenerate height".into()); }
    let mut notes = vec![];
    // Legs: scan up from the feet for the first slice where two leg silhouettes become one.
    let bins = 200; let bh = h / bins as f32; let gap = 0.03 * h;
    let slice = |y: f32| -> Vec<f32> { points.iter().filter(|p| (p.y - min_y - y).abs() < bh * 0.75).map(|p| p.x).collect() };
    let (mut crotch, mut seen_two, mut split) = (0.47 * h, false, false);
    for i in (0.08 * bins as f32) as usize..(0.6 * bins as f32) as usize {
        let y = (i as f32 + 0.5) * bh; let mut xs = slice(y); if xs.is_empty() { continue; }
        let c = clusters(&mut xs, gap);
        if c >= 2 { seen_two = true; } else if seen_two { crotch = y; split = true; break; }
    }
    if !split { notes.push("legs never separated; using 47% of height for the crotch".into()); }
    // Shoulders: the widest slice in the upper body is the arm span (arms out to the sides).
    let (mut shoulder, mut span, mut best) = (0.8 * h, 0.0f32, 0.0f32);
    for i in (0.6 * bins as f32) as usize..bins { let y = (i as f32 + 0.5) * bh; let xs = slice(y); if xs.len() < 3 { continue; }
        let (lo, hi) = xs.iter().fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x))); if hi - lo > best { best = hi - lo; shoulder = y; span = hi - lo; } }
    // Torso width just below the arms gives the shoulder joint position.
    let torso: Vec<f32> = points.iter().filter(|p| p.y - min_y > shoulder - 0.14 * h && p.y - min_y < shoulder - 0.07 * h).map(|p| p.x).collect();
    let torso_w = if torso.is_empty() { 0.22 * h } else { torso.iter().fold(0.0f32, |a, x| a.max(x.abs())) * 2.0 };
    let (shoulder_x, hand_x) = (torso_w / 2.0, span / 2.0);
    // Hip joint offset: mean lateral position of each thigh.
    let thigh: Vec<&Vec3> = points.iter().filter(|p| { let y = p.y - min_y; y > crotch - 0.2 * h && y < crotch - 0.04 * h }).collect();
    let (l, r): (Vec<f32>, Vec<f32>) = (thigh.iter().filter(|p| p.x > 0.0).map(|p| p.x).collect(), thigh.iter().filter(|p| p.x < 0.0).map(|p| -p.x).collect());
    let mean = |v: &Vec<f32>| if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 };
    let (ml, mr) = (mean(&l), mean(&r)); let symmetric = (ml - mr).abs() < 0.15 * ml.max(mr).max(1e-6);
    if !symmetric { notes.push("left and right legs are lopsided; check the pose".into()); }
    let hip_w = ((ml + mr) / 2.0).max(0.02 * h);
    let foot_h = 0.035 * h; let hips_y = crotch + 0.04 * h; let spine_y = shoulder - 0.03 * h;
    let leg = (hips_y - foot_h).max(0.1 * h);
    let props = Proportions { thigh: leg * 0.5, shin: leg * 0.5, foot_h, torso: (spine_y - hips_y).max(0.05 * h), head: (h - spine_y).max(0.05 * h), hip_w,
        shoulder_w: shoulder_x, upper_arm: ((hand_x - shoulder_x) / 2.0).max(0.02 * h), fore_arm: ((hand_x - shoulder_x) / 2.0).max(0.02 * h) };
    Ok(Fit { skel: Skel::humanoid(&props), props, height: h, crotch_y: crotch, shoulder_y: shoulder, arm_span: span, legs_split_found: split, symmetric, notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn boxp(out: &mut Vec<Vec3>, lo: Vec3, hi: Vec3) { let st = 0.02; let mut x = lo.x; while x <= hi.x { let mut y = lo.y; while y <= hi.y { let mut z = lo.z; while z <= hi.z { out.push(Vec3::new(x, y, z)); z += st; } y += st; } x += st; } }
    /// A simple T-pose person, 1.75 m tall, built from boxes (offset so feet are not at y = 0, to prove nothing assumes it).
    fn person(scale: f32, dy: f32) -> Vec<Vec3> {
        let mut v = vec![]; let s = |a: f32| a * scale;
        for sx in [1.0f32, -1.0] { let (a, b) = (s(sx * 0.04), s(sx * 0.16)); boxp(&mut v, Vec3::new(a.min(b), dy + s(0.05), s(-0.08)), Vec3::new(a.max(b), dy + s(0.90), s(0.08))); }
        boxp(&mut v, Vec3::new(s(-0.17), dy + s(0.90), s(-0.1)), Vec3::new(s(0.17), dy + s(1.50), s(0.1)));
        boxp(&mut v, Vec3::new(s(-0.1), dy + s(1.50), s(-0.1)), Vec3::new(s(0.1), dy + s(1.75), s(0.1)));
        for sx in [1.0f32, -1.0] { let (a, b) = (s(sx * 0.17), s(sx * 0.77)); boxp(&mut v, Vec3::new(a.min(b), dy + s(1.38), s(-0.04)), Vec3::new(a.max(b), dy + s(1.46), s(0.04))); }
        boxp(&mut v, Vec3::new(s(-0.18), dy + s(0.0), s(-0.1)), Vec3::new(s(-0.14), dy + s(0.05), s(0.2))); v
    }
    #[test]
    fn landmarks_land_where_the_body_is() {
        let f = fit(&person(1.0, 0.3)).unwrap();
        assert!((f.height - 1.75).abs() < 0.03, "{}", f.height);
        assert!(f.legs_split_found && (f.crotch_y - 0.90).abs() < 0.06, "crotch {}", f.crotch_y);
        assert!((f.arm_span - 1.54).abs() < 0.06, "span {}", f.arm_span); assert!(f.symmetric, "{:?}", f.notes);
        assert!((f.props.hip_w - 0.10).abs() < 0.03 && (f.props.shoulder_w - 0.17).abs() < 0.05, "{:?}", f.props);
    }
    #[test]
    fn fitting_scales_with_the_character() {
        let (a, b) = (fit(&person(1.0, 0.0)).unwrap(), fit(&person(0.5, 2.0)).unwrap());
        assert!((b.props.leg() / a.props.leg() - 0.5).abs() < 0.05 && (b.arm_span / a.arm_span - 0.5).abs() < 0.05, "{:?} {:?}", a.props, b.props);
    }
    #[test]
    fn a_fitted_skeleton_walks_cleanly_through_the_judge() {
        let f = fit(&person(1.0, 0.0)).unwrap(); let m = crate::mocap::gen_walk(&f.skel, &f.props, 2.0, 30.0, 0.9 * f.props.leg() / 0.9, 1.0);
        let r = crate::motion_qa::analyze(&f.skel, &f.props, &m, true); assert!(r.pass(), "{:?}", r.checks.iter().filter(|c| !c.1).collect::<Vec<_>>());
    }
    #[test]
    fn junk_input_is_rejected() { assert!(fit(&[Vec3::ZERO; 10]).is_err()); assert!(fit(&vec![Vec3::new(1.0, 1.0, 1.0); 500]).is_err()); }
}
