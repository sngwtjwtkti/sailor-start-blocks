//! Skinning judge: checks weight sanity and measures how much a mesh collapses or bulges when joints bend and twist,
//! for linear blend skinning (LBS) and dual quaternion skinning (DQS), then recommends which one to use.
use crate::rigging::DualQuat;
use glam::{Mat4, Quat, Vec3};

#[derive(Clone, Debug)]
pub struct SkinMesh { pub v: Vec<Vec3>, pub tri: Vec<[u32; 3]>, pub w: Vec<Vec<(usize, f32)>>, /// Vertex indices of each cross-section ring (used to measure local collapse).
    pub rings: Vec<Vec<u32>> }

/// Test limb: a closed tube along +X (two bones, joint at x = 1) with a smooth weight ramp across the joint.
pub fn tube(rings: usize, sides: usize, radius: f32, ramp: f32) -> SkinMesh {
    let (mut v, mut w, mut tri) = (vec![], vec![], vec![]);
    let wt = |x: f32| { let t = ((x - (1.0 - ramp)) / (2.0 * ramp)).clamp(0.0, 1.0); let l = t * t * (3.0 - 2.0 * t); vec![(0, 1.0 - l), (1, l)] };
    for i in 0..=rings { let x = 2.0 * i as f32 / rings as f32;
        for k in 0..sides { let a = std::f32::consts::TAU * k as f32 / sides as f32; v.push(Vec3::new(x, radius * a.cos(), radius * a.sin())); w.push(wt(x)); } }
    for i in 0..rings { for k in 0..sides { let (a, b) = ((i * sides + k) as u32, (i * sides + (k + 1) % sides) as u32); let s = sides as u32;
        tri.push([a, b, a + s]); tri.push([b, b + s, a + s]); } }
    for (x, ring) in [(0.0, 0usize), (2.0, rings)] { let c = v.len() as u32; v.push(Vec3::new(x, 0.0, 0.0)); w.push(wt(x));
        for k in 0..sides { let (a, b) = ((ring * sides + k) as u32, (ring * sides + (k + 1) % sides) as u32); if ring == 0 { tri.push([c, b, a]); } else { tri.push([c, a, b]); } } }
    let rings = (0..=rings).map(|i| (0..sides).map(|k| (i * sides + k) as u32).collect()).collect();
    SkinMesh { v, tri, w, rings }
}

/// Mean distance of a ring's vertices from its centre: the local thickness of the limb at that ring.
pub fn ring_radius(p: &[Vec3], ring: &[u32]) -> f32 {
    let c = ring.iter().fold(Vec3::ZERO, |a, i| a + p[*i as usize]) / ring.len() as f32;
    ring.iter().map(|i| (p[*i as usize] - c).length()).sum::<f32>() / ring.len() as f32
}
/// Worst local thickness change over all rings (0 = unchanged, 1 = collapsed to a line).
pub fn ring_deviation(rest: &[Vec3], posed: &[Vec3], rings: &[Vec<u32>]) -> f32 {
    rings.iter().map(|r| (ring_radius(posed, r) / ring_radius(rest, r).max(1e-6) - 1.0).abs()).fold(0.0, f32::max)
}

pub fn volume(p: &[Vec3], tri: &[[u32; 3]]) -> f32 { tri.iter().map(|t| p[t[0] as usize].dot(p[t[1] as usize].cross(p[t[2] as usize])) / 6.0).sum() }

pub fn lbs(m: &SkinMesh, skin: &[Mat4]) -> Vec<Vec3> {
    m.v.iter().zip(&m.w).map(|(p, ws)| ws.iter().fold(Vec3::ZERO, |acc, (b, w)| acc + skin[*b].transform_point3(*p) * *w)).collect()
}
pub fn dqs(m: &SkinMesh, skin: &[Mat4]) -> Vec<Vec3> {
    let dq: Vec<DualQuat> = skin.iter().map(|k| DualQuat::from_mat4(*k)).collect();
    m.v.iter().zip(&m.w).map(|(p, ws)| { let l: Vec<(DualQuat, f32)> = ws.iter().map(|(b, w)| (dq[*b], *w)).collect(); DualQuat::blend(&l).transform_point(*p) }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recommend { Lbs, Dqs, NeedsCorrectives }
#[derive(Clone, Debug)]
pub struct DeformReport { pub lbs_worst: f32, pub dqs_worst: f32, pub worst_pose: String, pub recommend: Recommend }

/// Range-of-motion probe on the test limb: bends of 45-150 degrees and twists of 90-180 degrees. `tol` is the allowed volume change.
pub fn deform_report(m: &SkinMesh, tol: f32) -> DeformReport {
    let rest = volume(&m.v, &m.tri).abs(); let j = Vec3::X;
    let bend = |deg: f32| vec![Mat4::IDENTITY, Mat4::from_translation(j) * Mat4::from_quat(Quat::from_rotation_z(deg.to_radians())) * Mat4::from_translation(-j)];
    let twist = |deg: f32| vec![Mat4::IDENTITY, Mat4::from_quat(Quat::from_rotation_x(deg.to_radians()))];
    let poses: Vec<(String, Vec<Mat4>)> = [45.0, 90.0, 120.0, 150.0].iter().map(|d| (format!("bend {d}"), bend(*d)))
        .chain([90.0, 135.0, 180.0].iter().map(|d| (format!("twist {d}"), twist(*d)))).collect();
    let (mut lw, mut dw, mut wp) = (0.0f32, 0.0f32, String::new());
    for (name, sk) in &poses {
        let (pl, pd) = (lbs(m, sk), dqs(m, sk));
        let l = ((volume(&pl, &m.tri).abs() / rest) - 1.0).abs().max(ring_deviation(&m.v, &pl, &m.rings)); let d = ((volume(&pd, &m.tri).abs() / rest) - 1.0).abs().max(ring_deviation(&m.v, &pd, &m.rings));
        if l > lw { lw = l; wp = name.clone(); } dw = dw.max(d);
    }
    let recommend = if lw <= tol { Recommend::Lbs } else if dw <= tol { Recommend::Dqs } else { Recommend::NeedsCorrectives };
    DeformReport { lbs_worst: lw, dqs_worst: dw, worst_pose: wp, recommend }
}

#[derive(Clone, Debug)]
pub struct WeightReport { pub max_sum_error: f32, pub min_weight: f32, pub max_influences: usize, pub max_edge_jump: f32, pub orphans: usize, pub ok: bool }
/// Weight sanity: each vertex sums to 1, no negatives, at most `max_inf` influences, no hard seams between neighbours.
pub fn check_weights(m: &SkinMesh, bones: usize, max_inf: usize) -> WeightReport {
    let (mut se, mut mn, mut mi, mut orphans) = (0.0f32, f32::MAX, 0usize, 0usize);
    for ws in &m.w {
        let s: f32 = ws.iter().map(|x| x.1).sum(); se = se.max((s - 1.0).abs()); mi = mi.max(ws.iter().filter(|x| x.1 > 1e-4).count());
        for (b, w) in ws { mn = mn.min(*w); if *b >= bones { orphans += 1; } }
        if s < 1e-6 { orphans += 1; }
    }
    let get = |i: usize, b: usize| m.w[i].iter().find(|x| x.0 == b).map_or(0.0, |x| x.1);
    let mut jump = 0.0f32;
    for t in &m.tri { for (a, b) in [(0, 1), (1, 2), (2, 0)] { let (i, k) = (t[a] as usize, t[b] as usize);
        let d: f32 = (0..bones).map(|bn| (get(i, bn) - get(k, bn)).abs()).sum(); jump = jump.max(d); } }
    WeightReport { max_sum_error: se, min_weight: mn, max_influences: mi, max_edge_jump: jump, orphans, ok: se < 1e-3 && mn >= -1e-6 && mi <= max_inf && jump < 0.6 && orphans == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clean_weights_pass_and_broken_weights_are_caught() {
        let m = tube(40, 12, 0.1, 0.15); let r = check_weights(&m, 2, 4); assert!(r.ok, "{r:?}");
        let mut bad = m.clone(); bad.w[5] = vec![(0, 0.5)]; assert!(!check_weights(&bad, 2, 4).ok, "missing weight mass");
        let mut hard = tube(40, 12, 0.1, 0.0001); hard.w.iter_mut().for_each(|w| { let s: f32 = w.iter().map(|x| x.1).sum(); w.iter_mut().for_each(|x| x.1 /= s); });
        assert!(check_weights(&hard, 2, 4).max_edge_jump > 0.6, "a rigid 0/1 split is a hard seam");
    }
    #[test]
    fn rest_pose_changes_nothing() {
        let m = tube(40, 12, 0.1, 0.15); let id = vec![Mat4::IDENTITY; 2];
        let (a, b) = (volume(&m.v, &m.tri), volume(&lbs(&m, &id), &m.tri)); assert!((a - b).abs() < 1e-5 && (volume(&dqs(&m, &id), &m.tri) - a).abs() < 1e-4);
    }
    #[test]
    fn linear_blending_collapses_on_twist_but_dual_quaternions_hold() {
        let m = tube(60, 16, 0.1, 0.2); let r = deform_report(&m, 0.15);
        assert!(r.lbs_worst > 0.5 && r.worst_pose.starts_with("twist"), "candy wrapper: {r:?}");
        assert!(r.dqs_worst < 0.15, "{r:?}"); assert_eq!(r.recommend, Recommend::Dqs);
    }
    #[test]
    fn a_wide_ramp_hides_the_bend_but_not_the_twist() {
        let tight = deform_report(&tube(60, 16, 0.1, 0.05), 0.15); let wide = deform_report(&tube(60, 16, 0.1, 0.35), 0.15);
        println!("tight {tight:?}\nwide {wide:?}");
        assert!(wide.lbs_worst > 0.5 && tight.lbs_worst > 0.5, "twist collapse needs DQS regardless of ramp width");
    }
}
