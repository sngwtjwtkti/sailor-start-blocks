//! Extreme range-of-motion sweeps: every articulated joint is driven to both limits of every DOF.
//! In the joint's blend band we measure how far skin stays from the pivot (bend) or bone axis
//! (twist) — collapse and candy-wrapping shrink it — plus triangle inversions, for both LBS and
//! DQS. Poses that still lose volume under DQS get a smoothed pose-space corrective that restores
//! the rest distance, and are measured again.
use super::deform::{dqs, lbs, pose_with_coordinates, rest_coordinates};
use super::skeleton::{Role, Skeleton};
use super::weights::adjacency;
use crate::canon::geometry_bundle::{Articulation, PoseCorrective};
use crate::canon::graph::JointKind;
use crate::forge::assemble::Forged;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoseResult { pub joint: String, pub dof: u8, pub angle: f32, pub lbs_retention: f32, pub dqs_retention: f32, /// 5th-percentile edge length ratio (pinch) before / after correctives.
    pub dqs_p5: f32, pub after_p5: f32, pub band_triangles: usize, pub inversions: usize, pub inversions_after: usize, pub corrected: bool }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweepReport {
    pub joints_swept: usize, pub poses: usize, pub lbs_retention: f32, pub dqs_retention: f32,
    pub worst_p5_before: f32, pub worst_p5_after: f32, pub correctives: usize, pub inversions_before: usize, pub inversions_after: usize, pub band_triangle_poses: usize,
    pub twist_lbs: f32, pub twist_dqs: f32, pub finite: bool,
    /// Body volume after a combined action pose (every joint at 60% of its max) over rest volume.
    pub action_volume_ratio: f32, pub results: Vec<PoseResult>,
}

fn axis_dist(p: Vec3, a: Vec3, d: Vec3) -> f32 { let v = p - a; (v - d * v.dot(d)).length() }
fn wof(a: &Articulation, v: usize, j: usize) -> f32 { (0..4).filter(|&k| a.influences[v][k] as usize == j).map(|k| a.weights[v][k]).sum() }

pub fn run(f: &Forged, sk: &mut Skeleton, a: &mut Articulation, threshold: f32) -> SweepReport {
    let m = f.bundle.mesh.as_ref().unwrap(); let n = m.positions.len();
    let adj = adjacency(n, &m.indices);
    let rest: Vec<Vec3> = m.positions.iter().map(|p| Vec3::from(*p)).collect();
    let mut res = vec![]; let mut swept = 0; let mut running_min_p5 = 1.0f32; let (mut tl, mut td, mut tc) = (0.0f32, 0.0f32, 0usize);
    let tris: Vec<[u32; 3]> = m.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect();
    for j in 0..sk.joints.len() {
        let jt = sk.joints[j].clone();
        if !matches!(jt.role, Role::Body | Role::Twist) || jt.parent.is_none() || jt.dofs.is_empty() || matches!(jt.kind, JointKind::Free | JointKind::Fixed) { continue; }
        let twist = jt.role == Role::Twist;
        let band: Vec<u32> = (0..n as u32).filter(|&v| { let w = wof(a, v as usize, j); if !a.dual_quaternion { w > 0.5 } else if twist { w > 0.05 } else { w > 0.05 && w < 0.95 } }).collect();
        if band.len() < 8 { continue; }
        swept += 1;
        let inband: HashMap<u32, usize> = band.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let btris: Vec<[u32; 3]> = tris.iter().filter(|t| t.iter().all(|v| inband.contains_key(v))).cloned().collect();
        let axis = (jt.tail - jt.head).normalize_or_zero();
        for (di, d) in jt.dofs.iter().enumerate() {
            for ang in [d.min, d.max] {
                if ang.abs() < 0.05 { continue; }
                let mut coordinates = rest_coordinates(sk);
                coordinates[j][di] = ang;
                let x = pose_with_coordinates(sk, &coordinates)
                    .expect("validated skeleton DOFs must produce finite pose transforms");
                let piv = x[j].apply(jt.head); let paxis = x[j].r * axis;
                let dist = |p: Vec3| if twist { axis_dist(p, piv, paxis) } else { (p - piv).length() };
                let d0: Vec<f32> = band.iter().map(|&v| if twist { axis_dist(rest[v as usize], jt.head, axis) } else { (rest[v as usize] - jt.head).length() }).collect();
                let pl: Vec<Vec3> = band.iter().map(|&v| lbs(rest[v as usize], &a.influences[v as usize], &a.weights[v as usize], &x)).collect();
                let pd: Vec<Vec3> = band.iter().map(|&v| dqs(rest[v as usize], &a.influences[v as usize], &a.weights[v as usize], &x)).collect();
                let ratios = |ps: &[Vec3]| -> Vec<f32> { ps.iter().zip(&d0).filter(|(_, &r0)| r0 > 1e-4).map(|(p, &r0)| dist(*p) / r0).collect() };
                let stats = |r: &mut Vec<f32>| -> (f32, f32) { if r.is_empty() { return (1.0, 1.0); } let mean = r.iter().sum::<f32>() / r.len() as f32; r.sort_by(|a, b| a.partial_cmp(b).unwrap()); (mean, r[r.len() / 20]) };
                // Reference orientation per triangle: the mean of its three vertices' DQS-blended rotations
                // (vertex-order independent, so it is a smooth field across the skinning transition band).
                let brot = |v: usize| { let (ix, w) = (&a.influences[v], &a.weights[v]); let q0 = x[ix[0] as usize].r; let mut q = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
                    for k in 0..4 { if w[k] > 0.0 { let r = x[ix[k] as usize].r; q = q + r * if r.dot(q0) < 0.0 { -w[k] } else { w[k] }; } } q.normalize() };
                let trot = |t: &[u32; 3]| -> Quat { let q0 = brot(t[0] as usize); let mut q = q0; for k in 1..3 { let r = brot(t[k] as usize); q = q + if r.dot(q0) < 0.0 { -r } else { r }; } q.normalize() };
                let inv = |ps: &[Vec3]| btris.iter().filter(|t| { let (a0, b0, c0) = (rest[t[0] as usize], rest[t[1] as usize], rest[t[2] as usize]); let n0 = trot(t) * (b0 - a0).cross(c0 - a0);
                    let (a1, b1, c1) = (ps[inband[&t[0]]], ps[inband[&t[1]]], ps[inband[&t[2]]]); (b1 - a1).cross(c1 - a1).dot(n0) < 0.0 }).count();
                // Pinch: 5th percentile of posed/rest edge length inside the band.
                let ib = &inband; let pinch = |ps: &[Vec3]| { let mut r: Vec<f32> = band.iter().enumerate().flat_map(|(i, &v)| adj[v as usize].iter().filter_map(move |u| ib.get(u).filter(|&&k| k > i).map(|&k| (i, k))))
                    .map(|(i, k)| { let l0 = (rest[band[i] as usize] - rest[band[k] as usize]).length(); if l0 > 1e-7 { (ps[i] - ps[k]).length() / l0 } else { 1.0 } }).collect();
                    if r.is_empty() { return 1.0; } r.sort_by(|a, b| a.partial_cmp(b).unwrap()); r[r.len() / 20] };
                let (ml, _) = stats(&mut ratios(&pl)); let (md, _) = stats(&mut ratios(&pd)); let inv0 = inv(&pd); let p5 = pinch(&pd);
                if twist { tl += ml; td += md; tc += 1; }
                running_min_p5 = running_min_p5.min(p5);
                let (mut after_p5, mut inv1, mut corrected) = (p5, inv0, false);
                if p5 < threshold || inv0 > 0 {
                    // Relax compressed skin toward its neighbourhood average (pose-space smoothing corrective).
                    let comp: Vec<f32> = band.iter().enumerate().map(|(i, &v)| { let mut c = 0.0f32; let mut k = 0;
                        for u in &adj[v as usize] { if let Some(&j2) = inband.get(u) { let l0 = (rest[v as usize] - rest[*u as usize]).length(); if l0 > 1e-7 { c += ((pd[i] - pd[j2]).length() / l0).min(1.0); k += 1; } } }
                        if k == 0 { 0.0 } else { (1.0 - c / k as f32).clamp(0.0, 1.0) * 4.0 } }).map(|c: f32| c.min(1.0)).collect();
                    let mut cur = pd.clone();
                    for _ in 0..6 { cur = band.iter().enumerate().map(|(i, &v)| { let nb: Vec<Vec3> = adj[v as usize].iter().filter_map(|u| inband.get(u).map(|&k| cur[k])).collect();
                        if nb.is_empty() { cur[i] } else { cur[i].lerp(nb.iter().sum::<Vec3>() / nb.len() as f32, 0.6 * comp[i]) } }).collect(); }
                    // Then restore rest edge lengths (Jacobi position-based constraints); uncompressed skin stays pinned.
                    let edges: Vec<(usize, usize, f32)> = band.iter().enumerate().flat_map(|(i, &v)| adj[v as usize].iter().filter_map(move |u| ib.get(u).filter(|&&k| k > i).map(|&k| (i, k))))
                        .map(|(i, k)| (i, k, (rest[band[i] as usize] - rest[band[k] as usize]).length())).collect();
                    for _ in 0..3 { let mut acc = vec![Vec3::ZERO; cur.len()]; let mut cnt = vec![0u32; cur.len()];
                        for &(i, k, l0) in &edges { let d = cur[k] - cur[i]; let l = d.length(); if l < 1e-9 { continue; } let c = d * ((l - l0) / l * 0.5);
                            if comp[i] > 0.0 { acc[i] += c; cnt[i] += 1; } if comp[k] > 0.0 { acc[k] -= c; cnt[k] += 1; } }
                        for i in 0..cur.len() { if cnt[i] > 0 { cur[i] += acc[i] / cnt[i] as f32 * 0.5; } } }
                    // Fold-targeted local/global (as-rigid-as-possible) pass: every band triangle is pulled
                    // toward its rest shape rotated by the same reference rotation the fold test uses,
                    // and each vertex takes the mean of its incident triangle targets. Band-boundary
                    // vertices stay on the skinned surface so the repair blends into untouched skin.
                    let mut on_boundary = vec![false; band.len()];
                    for (i, &v) in band.iter().enumerate() { on_boundary[i] = adj[v as usize].iter().any(|u| !inband.contains_key(u)); }
                    let tri_rot: Vec<Quat> = btris.iter().map(|t| trot(t)).collect();
                    let tri_n0: Vec<Vec3> = btris.iter().enumerate().map(|(ti, t)| tri_rot[ti] * (rest[t[1] as usize] - rest[t[0] as usize]).cross(rest[t[2] as usize] - rest[t[0] as usize])).collect();
                    let mut arap = cur.clone();
                    let mut tri_weight = vec![1.0f32; btris.len()];
                    for round in 0..8 {
                        // Re-weight: triangles still folded under the current iterate pull harder (IRLS),
                        // so the repair concentrates on the defect instead of averaging it away.
                        if round > 0 {
                            for (ti, t) in btris.iter().enumerate() {
                                let (a1, b1, c1) = (arap[inband[&t[0]]], arap[inband[&t[1]]], arap[inband[&t[2]]]);
                                if (b1 - a1).cross(c1 - a1).dot(tri_n0[ti]) < 0.0 { tri_weight[ti] *= 2.5; }
                            }
                        }
                        for _ in 0..40 {
                            let mut acc = vec![Vec3::ZERO; arap.len()]; let mut wsum = vec![0.0f32; arap.len()];
                            for (ti, t) in btris.iter().enumerate() {
                                let ids = [inband[&t[0]], inband[&t[1]], inband[&t[2]]];
                                let rs = [rest[t[0] as usize], rest[t[1] as usize], rest[t[2] as usize]];
                                let rc = (rs[0] + rs[1] + rs[2]) / 3.0;
                                let pc = (arap[ids[0]] + arap[ids[1]] + arap[ids[2]]) / 3.0;
                                for k in 0..3 { acc[ids[k]] += (pc + tri_rot[ti] * (rs[k] - rc)) * tri_weight[ti]; wsum[ids[k]] += tri_weight[ti]; }
                            }
                            for i in 0..arap.len() { if wsum[i] > 0.0 { let target = acc[i] / wsum[i]; arap[i] = if on_boundary[i] { arap[i].lerp(target, 0.5) } else { target }; } }
                        }
                    }
                    // Pick the strongest blend of the corrective that removes folds without deepening the pinch.
                    let mut best: Option<(f32, usize, f32, Vec<Vec3>)> = None;
                    for (source, sc) in [(&arap, 1.0f32), (&arap, 0.7), (&arap, 0.5), (&cur, 1.0), (&cur, 0.7), (&cur, 0.5), (&cur, 0.35), (&cur, 0.2), (&cur, 0.1)] {
                        let t: Vec<Vec3> = pd.iter().zip(source.iter()).map(|(p, c)| p.lerp(*c, sc)).collect();
                        let (pb, ib2) = (pinch(&t), inv(&t));
                        // Folds are the defect being repaired, so a pose may trade a little pinch for fewer folds, but never
                        // below the worst pinch already present anywhere in the sweep (the global repair_not_worse floor).
                        let floor = running_min_p5 - 1e-4;
                        if pb >= floor && ib2 <= inv0 && (ib2 < inv0 || pb > p5 + 1e-3) && best.as_ref().map_or(true, |b| ib2 < b.1) { best = Some((sc, ib2, pb, t)); }
                    }
                    if let Some((_, inv_b, p5b, t)) = best {
                        let keep: Vec<(u32, Vec3)> = band.iter().zip(t.iter().zip(&pd)).map(|(&v, (c, p))| (v, *c - *p)).filter(|(_, d)| d.length() > 1e-6).collect();
                        if !keep.is_empty() {
                            a.correctives.push(PoseCorrective { joint: jt.name.clone(), dof: di as u8, angle: ang, indices: keep.iter().map(|k| k.0).collect(), deltas: keep.iter().map(|k| k.1.into()).collect() });
                            after_p5 = p5b; inv1 = inv_b; corrected = true;
                        }
                    }
                }
                let _ = &dist;
                res.push(PoseResult { joint: jt.name.clone(), dof: di as u8, angle: ang, band_triangles: btris.len(), lbs_retention: ml, dqs_retention: md, dqs_p5: p5, after_p5, inversions: inv0, inversions_after: inv1, corrected });
            }
        }
    }
    // Combined action pose over the closed body shell.
    let body_end = m.triangle_parts.iter().position(|&p| p as usize >= f.plan.segments.len()).unwrap_or(tris.len());
    let vol = |ps: &dyn Fn(usize) -> Vec3| tris[..body_end].iter().map(|t| ps(t[0] as usize).dot(ps(t[1] as usize).cross(ps(t[2] as usize))) / 6.0).sum::<f32>();
    let mut coordinates = rest_coordinates(sk);
    for (i, joint) in sk.joints.iter().enumerate() {
        for (axis, dof) in joint.dofs.iter().enumerate() {
            coordinates[i][axis] = dof.max * 0.6;
        }
    }
    let x = pose_with_coordinates(sk, &coordinates)
        .expect("validated skeleton DOFs must produce finite combined action pose");
    let posed: Vec<Vec3> = (0..n).map(|v| if a.dual_quaternion { dqs(rest[v], &a.influences[v], &a.weights[v], &x) } else { lbs(rest[v], &a.influences[v], &a.weights[v], &x) }).collect();
    let v0 = vol(&|v| rest[v]); let v1 = vol(&|v| posed[v]);
    let finite = posed.iter().all(|p| p.is_finite());
    let k = res.len().max(1) as f32;
    SweepReport { joints_swept: swept, poses: res.len(), lbs_retention: res.iter().map(|r| r.lbs_retention).sum::<f32>() / k, dqs_retention: res.iter().map(|r| r.dqs_retention).sum::<f32>() / k,
        worst_p5_before: res.iter().map(|r| r.dqs_p5).fold(1.0, f32::min), worst_p5_after: res.iter().map(|r| r.after_p5).fold(1.0, f32::min), correctives: a.correctives.len(),
        inversions_before: res.iter().map(|r| r.inversions).sum(), inversions_after: res.iter().map(|r| r.inversions_after).sum(), band_triangle_poses: res.iter().map(|r| r.band_triangles).sum(),
        twist_lbs: if tc > 0 { tl / tc as f32 } else { 1.0 }, twist_dqs: if tc > 0 { td / tc as f32 } else { 1.0 }, finite, action_volume_ratio: if v0.abs() > 1e-9 { v1 / v0 } else { 1.0 }, results: res }
}
