//! Coupled skinning: weights start from bone-radius-normalized distance falloff restricted to each
//! vertex's own segment and its kinematic neighbours (a cheap visibility test that stops one leg
//! bleeding into the other), then diffuse over the mesh graph like a heat solve, split onto twist
//! helpers along the bone, hand the lower face to the jaw, and are pruned to four sorted
//! influences that sum to one. Hard-surface characters bind rigidly, one plate to one joint.
use super::face::FaceParts;
use super::skeleton::{Role, Skeleton};
use crate::canon::geometry_bundle::Articulation;
use crate::forge::assemble::Forged;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeightReport {
    pub vertices: usize, pub max_sum_error: f32, pub max_influences: usize, pub negative: usize, pub unbound: usize,
    /// Mean half-L1 weight difference across mesh edges (0 = identical neighbours).
    pub roughness: f32, pub single_influence_ratio: f32, pub rigid: bool,
    /// Worst min/max ratio of area-weighted total weight between mirrored joints.
    pub symmetry: f32, pub twist_vertices: usize, pub jaw_vertices: usize,
}

fn seg_dist(p: Vec3, a: Vec3, b: Vec3) -> (f32, f32) { let ab = b - a; let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0); ((p - (a + ab * t)).length(), t) }
fn smooth(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

pub fn adjacency(n: usize, idx: &[u32]) -> Vec<Vec<u32>> {
    let mut a = vec![vec![]; n];
    for t in idx.chunks(3) { for k in 0..3 { let (u, v) = (t[k], t[(k + 1) % 3]); a[u as usize].push(v); a[v as usize].push(u); } }
    for l in &mut a { l.sort_unstable(); l.dedup(); } a
}

/// Positive cotangent edge weights for a geometry-aware heat diffusion step.
/// Negative cotangents from obtuse triangles are clamped to a small positive
/// floor; degenerate or malformed geometry falls back to uniform graph weights.
pub(super) fn cotangent_adjacency(positions: &[[f32; 3]], indices: &[u32]) -> Vec<Vec<(u32, f32)>> {
    let mut weighted = vec![BTreeMap::<u32, f32>::new(); positions.len()];
    for tri in indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= positions.len() || ib >= positions.len() || ic >= positions.len() { continue; }
        let (a, b, c) = (Vec3::from(positions[ia]), Vec3::from(positions[ib]), Vec3::from(positions[ic]));
        if !a.is_finite() || !b.is_finite() || !c.is_finite() { continue; }
        let cot_a = { let u = b - a; let v = c - a; u.dot(v) / u.cross(v).length().max(1e-8) };
        let cot_b = { let u = a - b; let v = c - b; u.dot(v) / u.cross(v).length().max(1e-8) };
        let cot_c = { let u = a - c; let v = b - c; u.dot(v) / u.cross(v).length().max(1e-8) };
        for (u, v, cot) in [(ia, ib, cot_c), (ib, ic, cot_a), (ic, ia, cot_b)] {
            let weight = if cot.is_finite() { cot.max(0.0) * 0.5 } else { 0.0 };
            *weighted[u].entry(v as u32).or_default() += weight;
            *weighted[v].entry(u as u32).or_default() += weight;
        }
    }
    weighted.into_iter().map(|neighbours| {
        neighbours.into_iter().map(|(index, weight)| {
            (index, if weight.is_finite() && weight > 1e-6 { weight } else { 1e-3 })
        }).collect()
    }).collect()
}

fn top(mut m: Vec<(u16, f32)>, k: usize) -> Vec<(u16, f32)> {
    m.retain(|x| x.1 > 1e-6); m.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0))); m.truncate(k);
    let s: f32 = m.iter().map(|x| x.1).sum(); if s > 0.0 { for x in &mut m { x.1 /= s; } } m
}

pub fn bind(f: &Forged, sk: &Skeleton, rigid: bool, iters: usize, fp: Option<&FaceParts>) -> Result<(Articulation, WeightReport), String> {
    let m = f.bundle.mesh.as_ref().ok_or("bundle has no production mesh")?;
    let n = m.positions.len(); let nseg = f.plan.segments.len();
    let mut vpart = vec![u32::MAX; n];
    for (t, tri) in m.indices.chunks(3).enumerate() { for &v in tri { if vpart[v as usize] == u32::MAX { vpart[v as usize] = m.triangle_parts[t]; } } }
    let body: Vec<usize> = (0..sk.joints.len()).filter(|&j| sk.joints[j].role == Role::Body).collect();
    let cand = |p: u32| -> Vec<usize> {
        if (p as usize) >= nseg { return body.clone(); }
        let s = p as usize; if rigid { return vec![s]; }
        let mut c = vec![s]; if let Some(q) = sk.joints[s].parent { c.push(q); }
        c.extend(sk.children(s).filter(|&k| sk.joints[k].role == Role::Body)); c
    };
    let rigid_v: BTreeMap<u32, u16> = fp.map(|fp| fp.rigid.iter().flat_map(|(r, j)| r.clone().map(move |v| (v, *j as u16))).collect()).unwrap_or_default();
    let cands: Vec<Vec<usize>> = (0..n).map(|v| cand(vpart[v])).collect();
    let mut w: Vec<Vec<(u16, f32)>> = (0..n).map(|v| {
        if let Some(&j) = rigid_v.get(&(v as u32)) { return vec![(j, 1.0)]; }
        let p = Vec3::from(m.positions[v]);
        let raw: Vec<(u16, f32)> = cands[v].iter().map(|&j| { let b = &sk.joints[j]; let d = seg_dist(p, b.head, b.tail).0 / b.radius.max(1e-4); (j as u16, 1.0 / (d + 0.05).powi(4)) }).collect();
        if rigid { let best = raw.iter().cloned().fold((0u16, -1.0f32), |a, b| if b.1 > a.1 { b } else { a }); return vec![(best.0, 1.0)]; }
        top(raw, 6)
    }).collect();
    let adj = adjacency(n, &m.indices);
    let cotan_adj = cotangent_adjacency(&m.positions, &m.indices);
    if !rigid {
        for _ in 0..iters {
            let next: Vec<Vec<(u16, f32)>> = (0..n).map(|v| {
                if rigid_v.contains_key(&(v as u32)) || cotan_adj[v].is_empty() { return w[v].clone(); }
                let mut acc: BTreeMap<u16, f32> = BTreeMap::new();
                for &(j, x) in &w[v] { *acc.entry(j).or_default() += 0.5 * x; }
                let total: f32 = cotan_adj[v].iter().map(|(_, weight)| *weight).sum();
                if total <= 1e-8 { return w[v].clone(); }
                for &(u, edge_weight) in &cotan_adj[v] {
                    if rigid_v.contains_key(&u) { continue; }
                    let k = 0.5 * edge_weight / total;
                    for &(j, x) in &w[u as usize] {
                        if cands[v].contains(&(j as usize)) {
                            *acc.entry(j).or_default() += k * x;
                        }
                    }
                }
                top(acc.into_iter().collect(), 6)
            }).collect();
            w = next;
        }
    }
    // Twist helpers take the distal part of their bone's weight.
    let mut twist_v = 0;
    for v in 0..n { let p = Vec3::from(m.positions[v]); let mut add = vec![];
        for e in w[v].iter_mut() { let b = &sk.joints[e.0 as usize]; if let Some(t) = b.twist { let (_, s) = seg_dist(p, b.head, b.tail); let fr = smooth(0.15, 0.95, s) * 0.85; if fr > 0.01 { add.push((t as u16, e.1 * fr)); e.1 *= 1.0 - fr; } } }
        if !add.is_empty() { twist_v += 1; w[v].extend(add); } }
    // Jaw: lower front of the head, below the mouth line.
    let mut jaw_v = 0;
    if let (Some(jw), Some(h), Some(fp)) = (sk.jaw, f.plan.head, fp) {
        let jh = sk.joints[jw].head; let r = f.plan.segments[h].r0;
        for v in 0..n { if rigid_v.contains_key(&(v as u32)) { continue; } let p = Vec3::from(m.positions[v]);
            let mask = smooth(fp.mouth.y + 0.04 * r, fp.mouth.y - 0.12 * r, p.y) * smooth(jh.z + 0.25 * r, jh.z - 0.25 * r, p.z) * smooth(r * 1.4, r * 1.0, (p - jh).length());
            if mask <= 0.01 { continue; }
            let mut moved = 0.0; for e in w[v].iter_mut() { if e.0 as usize == h { moved = e.1 * mask; e.1 -= moved; } }
            if moved > 0.0 { w[v].push((jw as u16, moved)); jaw_v += 1; } }
    }
    let mut a = Articulation { joints: sk.joints.iter().map(|j| j.name.clone()).collect(), parents: sk.joints.iter().map(|j| j.parent.map_or(-1, |p| p as i32)).collect(),
        heads: sk.joints.iter().map(|j| j.head.into()).collect(), influences: vec![[0; 4]; n], weights: vec![[0.0; 4]; n], dual_quaternion: !rigid, shapes: vec![], correctives: vec![] };
    let (mut unbound, mut maxinf, mut serr, mut single) = (0, 0, 0.0f32, 0);
    for v in 0..n {
        let mut t = top(std::mem::take(&mut w[v]), 4);
        if t.is_empty() { unbound += 1; t = vec![(vpart[v].min(nseg as u32 - 1) as u16, 1.0)]; }
        maxinf = maxinf.max(t.len()); if t.len() == 1 { single += 1; }
        for (k, (j, x)) in t.iter().enumerate() { a.influences[v][k] = *j; a.weights[v][k] = *x; }
        for k in t.len()..4 { a.influences[v][k] = t[0].0; }
        serr = serr.max((a.weights[v].iter().sum::<f32>() - 1.0).abs());
    }
    let dense = |v: usize| { let mut d = vec![0.0f32; sk.joints.len()]; for k in 0..4 { d[a.influences[v][k] as usize] += a.weights[v][k]; } d };
    let (mut rough, mut edges) = (0.0f64, 0usize);
    for v in 0..n { for &u in &adj[v] { if (u as usize) > v && !rigid_v.contains_key(&u) && !rigid_v.contains_key(&(v as u32)) { let (x, y) = (dense(v), dense(u as usize)); rough += x.iter().zip(&y).map(|(p, q)| (p - q).abs()).sum::<f32>() as f64 * 0.5; edges += 1; } } }
    // Area-weighted totals, so uneven mesher sampling between sides does not read as asymmetry.
    let mut area = vec![0.0f32; n];
    for t in m.indices.chunks(3) { let (p0, p1, p2) = (Vec3::from(m.positions[t[0] as usize]), Vec3::from(m.positions[t[1] as usize]), Vec3::from(m.positions[t[2] as usize])); let ar = (p1 - p0).cross(p2 - p0).length() / 6.0; for &v in t { area[v as usize] += ar; } }
    let mut tot = vec![0.0f32; sk.joints.len()]; for v in 0..n { for k in 0..4 { tot[a.influences[v][k] as usize] += a.weights[v][k] * area[v]; } }
    let mut symmetry = 1.0f32;
    for (i, j) in sk.joints.iter().enumerate() { if j.name.contains(".l") { if let Some(o) = sk.index(&j.name.replace(".l", ".r")) { let (x, y) = (tot[i], tot[o]); if x.max(y) > 1e-6 { symmetry = symmetry.min(x.min(y) / x.max(y)); } } } }
    let negative = a.weights.iter().flatten().filter(|x| **x < 0.0).count();
    Ok((a, WeightReport { vertices: n, max_sum_error: serr, max_influences: maxinf, negative, unbound, roughness: (rough / edges.max(1) as f64) as f32, single_influence_ratio: single as f32 / n.max(1) as f32, rigid, symmetry, twist_vertices: twist_v, jaw_vertices: jaw_v }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cotangent_adjacency_is_symmetric_positive_and_finite() {
        let positions = [
            [0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [2.0, 1.0, 0.2]
        ];
        let indices = [0, 1, 2, 1, 3, 2];
        let adjacency = cotangent_adjacency(&positions, &indices);
        assert_eq!(adjacency.len(), positions.len());
        for (u, neighbours) in adjacency.iter().enumerate() {
            for &(v, weight) in neighbours {
                assert!(weight.is_finite() && weight > 0.0);
                assert!(adjacency[v as usize].iter().any(|(back, other)|
                    *back as usize == u && (*other - weight).abs() < 1e-5));
            }
        }
    }
}
