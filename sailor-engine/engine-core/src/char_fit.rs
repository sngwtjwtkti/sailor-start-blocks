//! Fits the licence-clean rigged base body to an AI-generated character mesh (TRELLIS.2 GLB) and transfers skin weights,
//! so the generated geometry and texture become a skinned, animatable character. The AI mesh supplies likeness (shape, clothing,
//! texture); the skeleton and weights come from the base body. Steps: similarity alignment -> normal-aware non-rigid fit with
//! smoothed displacement field -> skeleton follows its vertices -> weight transfer by nearest fitted-body vertices.
use crate::anny_import::{Bone, BodyData};
use glam::Vec3;
use std::collections::HashMap;

pub struct Target { pub pos: Vec<Vec3>, pub uv: Vec<[f32; 2]>, pub idx: Vec<u32>, pub texture: Option<image::RgbaImage> }

pub fn load_glb(path: &str) -> Result<Target, String> {
    let (doc, bufs, imgs) = gltf::import(path).map_err(|e| e.to_string())?;
    let (mut pos, mut uv, mut idx) = (vec![], vec![], vec![]);
    for m in doc.meshes() { for p in m.primitives() {
        let r = p.reader(|b| Some(&bufs[b.index()]));
        let base = pos.len() as u32;
        let ps: Vec<[f32; 3]> = r.read_positions().ok_or("no positions")?.collect();
        let n = ps.len();
        pos.extend(ps.into_iter().map(Vec3::from));
        match r.read_tex_coords(0) { Some(t) => uv.extend(t.into_f32()), None => uv.extend(std::iter::repeat([0.0, 0.0]).take(n)) }
        match r.read_indices() { Some(i) => idx.extend(i.into_u32().map(|x| x + base)), None => idx.extend((0..n as u32).map(|x| x + base)) }
    } }
    let texture = doc.materials().next().and_then(|m| m.pbr_metallic_roughness().base_color_texture()).and_then(|t| imgs.get(t.texture().source().index())).and_then(|im| {
        let rgba: Vec<u8> = match im.format {
            gltf::image::Format::R8G8B8A8 => im.pixels.clone(),
            gltf::image::Format::R8G8B8 => im.pixels.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
            _ => return None };
        image::RgbaImage::from_raw(im.width, im.height, rgba) });
    if pos.is_empty() { return Err("empty mesh".into()); }
    Ok(Target { pos, uv, idx, texture })
}

struct Grid { cell: f32, o: Vec3, map: HashMap<(i32, i32, i32), Vec<u32>> }
impl Grid {
    fn new(pts: &[Vec3], cell: f32) -> Self {
        let o = pts.iter().fold(Vec3::splat(f32::MAX), |a, p| a.min(*p));
        let mut map: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for (i, p) in pts.iter().enumerate() { map.entry(Self::key(o, cell, *p)).or_default().push(i as u32); }
        Grid { cell, o, map }
    }
    fn key(o: Vec3, c: f32, p: Vec3) -> (i32, i32, i32) { let q = (p - o) / c; (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32) }
    /// k nearest (index, dist) among points passing `ok`, searching rings up to `max_ring`.
    fn knn(&self, pts: &[Vec3], p: Vec3, k: usize, max_ring: i32, ok: &dyn Fn(u32) -> bool) -> Vec<(u32, f32)> {
        let c = Self::key(self.o, self.cell, p); let mut found: Vec<(u32, f32)> = vec![];
        for ring in 0..=max_ring {
            for dx in -ring..=ring { for dy in -ring..=ring { for dz in -ring..=ring {
                if dx.abs().max(dy.abs()).max(dz.abs()) != ring { continue; }
                if let Some(v) = self.map.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) { for &i in v { if ok(i) { found.push((i, pts[i as usize].distance(p))); } } }
            } } }
            if found.len() >= k && ring >= 1 { break; }
        }
        found.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap()); found.truncate(k); found
    }
}

pub fn normals(pos: &[Vec3], idx: &[u32]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; pos.len()];
    for t in idx.chunks(3) { let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]); let f = (b - a).cross(c - a); for &i in t { n[i as usize] += f; } }
    n.into_iter().map(|v| v.normalize_or_zero()).collect()
}

pub struct Fit { pub body: BodyData, pub err_before: (f32, f32), pub err_after: (f32, f32) }

/// (mean, 95th percentile) distance from body vertices to the nearest target vertex.
fn error(grid: &Grid, tpos: &[Vec3], pts: &[Vec3]) -> (f32, f32) {
    let mut d: Vec<f32> = pts.iter().map(|p| grid.knn(tpos, *p, 1, 12, &|_| true).first().map_or(1.0, |x| x.1)).collect();
    d.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (d.iter().sum::<f32>() / d.len() as f32, d[(d.len() as f32 * 0.95) as usize])
}

pub fn fit_body(body: &BodyData, t: &Target, iters: usize) -> Fit {
    let mut pts: Vec<Vec3> = body.positions.iter().map(|p| Vec3::from(*p)).collect();
    let (blo, bhi) = pts.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |a, p| (a.0.min(*p), a.1.max(*p)));
    let (tlo, thi) = t.pos.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |a, p| (a.0.min(*p), a.1.max(*p)));
    let s = (thi.y - tlo.y) / (bhi.y - blo.y);
    let (bc, tc) = ((blo + bhi) * 0.5, (tlo + thi) * 0.5);
    let tr = |p: Vec3| Vec3::new((p.x - bc.x) * s + tc.x, (p.y - blo.y) * s + tlo.y, (p.z - bc.z) * s + tc.z);
    for p in pts.iter_mut() { *p = tr(*p); }
    let scaled = pts.clone();
    let tgrid = Grid::new(&t.pos, ((thi - tlo).max_element() / 90.0).max(1e-4));
    let tn = normals(&t.pos, &t.idx);
    let err_before = error(&tgrid, &t.pos, &pts);
    // adjacency for displacement smoothing
    let mut adj: Vec<Vec<u32>> = vec![vec![]; pts.len()];
    for tri in body.indices.chunks(3) { for k in 0..3 { let (a, b) = (tri[k], tri[(k + 1) % 3]); adj[a as usize].push(b); adj[b as usize].push(a); } }
    for a in adj.iter_mut() { a.sort_unstable(); a.dedup(); }
    for it in 0..iters {
        let bn = normals(&pts, &body.indices);
        let mut d = vec![Vec3::ZERO; pts.len()];
        for i in 0..pts.len() {
            let ok = |j: u32| bn[i].dot(tn[j as usize]) > 0.3;
            if let Some((j, _)) = tgrid.knn(&t.pos, pts[i], 1, 6, &ok).first() { d[i] = t.pos[*j as usize] - pts[i]; }
        }
        for _ in 0..(3 + (iters - it) / 2) { // smooth the displacement field (more at the start)
            let prev = d.clone();
            for i in 0..d.len() { if adj[i].is_empty() { continue; } let avg = adj[i].iter().map(|&j| prev[j as usize]).sum::<Vec3>() / adj[i].len() as f32; d[i] = prev[i] * 0.4 + avg * 0.6; }
        }
        for i in 0..pts.len() { pts[i] += d[i] * 0.6; }
    }
    let err_after = error(&tgrid, &t.pos, &pts);
    // skeleton follows: head/tail move by the weighted mean displacement of the vertices a bone dominates
    let nb = body.bones.len();
    let (mut acc, mut wsum) = (vec![Vec3::ZERO; nb], vec![0.0f32; nb]);
    for (v, infl) in body.skin.iter().enumerate() { for (j, w) in infl { if *w > 0.0 { acc[*j as usize] += (pts[v] - scaled[v]) * *w; wsum[*j as usize] += *w; } } }
    let mut out = body.clone();
    out.positions = pts.iter().map(|p| p.to_array()).collect();
    // Joints are rebuilt from the fitted surface: a joint keeps its offset from the ring of skin shared by the bone and its
    // parent, so bones rotate with the limbs (arms that hang lower in the target get lower arm bones), not just translate.
    let mut ring_acc = vec![(Vec3::ZERO, Vec3::ZERO, 0.0f32); nb];
    for (v, infl) in body.skin.iter().enumerate() {
        for (j, w) in infl { let j = *j as usize; if *w < 0.15 { continue; }
            if let Some(pa) = body.bones[j].parent { if infl.iter().any(|(k, x)| *k as usize == pa && *x > 0.15) {
                let m = w.min(infl.iter().find(|(k, _)| *k as usize == pa).map_or(0.0, |x| x.1));
                ring_acc[j].0 += pts[v] * m; ring_acc[j].1 += scaled[v] * m; ring_acc[j].2 += m; } } }
    }
    let heads: Vec<Vec3> = (0..nb).map(|i| { let h = tr(Vec3::from(body.bones[i].head));
        let (a, b, w) = ring_acc[i]; if w > 1.0 { h + (a / w - b / w) } else if wsum[i] > 0.0 { h + acc[i] / wsum[i] } else { h } }).collect();
    for (i, b) in out.bones.iter_mut().enumerate() {
        let child = body.bones.iter().position(|c| c.parent == Some(i) && (Vec3::from(c.head) - Vec3::from(body.bones[i].tail)).length() < 1e-3);
        let tail = match child { Some(c) => heads[c], None => { let off = if wsum[i] > 0.0 { acc[i] / wsum[i] } else { Vec3::ZERO }; tr(Vec3::from(body.bones[i].tail)) + off } };
        *b = Bone { name: b.name.clone(), parent: b.parent, head: heads[i].to_array(), tail: tail.to_array() };
    }
    // Fingers cannot be measured on a generated mitten: carry the anatomical finger skeleton rigidly with each hand.
    let finger = |n: &str| ["index", "middle", "ring", "pinky", "thumb"].iter().any(|k| n.contains(k));
    for side in ["_l", "_r"] {
        let Some(h) = body.bones.iter().position(|b| b.name == format!("hand{side}")) else { continue };
        let (bh, bt) = (tr(Vec3::from(body.bones[h].head)), tr(Vec3::from(body.bones[h].tail)));
        let (fh, ft) = (Vec3::from(out.bones[h].head), Vec3::from(out.bones[h].tail));
        let rot = glam::Quat::from_rotation_arc((bt - bh).normalize_or(Vec3::Y), (ft - fh).normalize_or(Vec3::Y));
        let map = |p: Vec3| fh + rot * (tr(p) - bh);
        for i in 0..nb { if finger(&body.bones[i].name) && body.bones[i].name.ends_with(side) {
            out.bones[i].head = map(Vec3::from(body.bones[i].head)).to_array(); out.bones[i].tail = map(Vec3::from(body.bones[i].tail)).to_array(); } }
    }
    Fit { body: out, err_before, err_after }
}

pub struct Rigged { pub pos: Vec<Vec3>, pub uv: Vec<[f32; 2]>, pub idx: Vec<u32>, pub bones: Vec<Bone>, pub skin: Vec<[(u16, f32); 4]> }

/// Skin weights for every target vertex from the 3 nearest fitted-body vertices (inverse-distance blend, top 4 kept).
pub fn transfer_weights(fitted: &BodyData, t: &Target) -> Rigged {
    let bp: Vec<Vec3> = fitted.positions.iter().map(|p| Vec3::from(*p)).collect();
    let (lo, hi) = t.pos.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |a, p| (a.0.min(*p), a.1.max(*p)));
    let grid = Grid::new(&bp, ((hi - lo).max_element() / 60.0).max(1e-4));
    let dists = std::cell::RefCell::new(Vec::<f32>::with_capacity(t.pos.len()));
    let skin = t.pos.iter().map(|p| {
        let nn = grid.knn(&bp, *p, 6, 20, &|_| true);
        dists.borrow_mut().push(nn.first().map_or(9.0, |x| x.1));
        let mut m: HashMap<u16, f32> = HashMap::new();
        for (i, d) in &nn { let w = 1.0 / (d * d + 1e-6); for (j, x) in fitted.skin[*i as usize] { if x > 0.0 { *m.entry(j).or_insert(0.0) += x * w; } } }
        let mut l: Vec<(u16, f32)> = m.into_iter().collect(); l.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0))); l.truncate(4);
        let tot: f32 = l.iter().map(|x| x.1).sum(); let mut o = [(0u16, 0.0f32); 4];
        for (k, x) in l.iter().enumerate() { o[k] = (x.0, x.1 / tot); } o
    }).collect();
    let dists = dists.into_inner();
    let skin = harmonic_weights(&t.pos, &t.idx, skin, &dists, fitted.bones.len(), std::env::var("HS").ok().and_then(|v| v.parse().ok()).unwrap_or(0.003), std::env::var("HI").ok().and_then(|v| v.parse().ok()).unwrap_or(300));
    let skin = smooth_weights(&t.pos, &t.idx, skin, 4);
    Rigged { pos: t.pos.clone(), uv: t.uv.clone(), idx: t.idx.clone(), bones: fitted.bones.clone(), skin }
}

/// Keeps transferred weights only where the generated surface lies within `seed_dist` of the fitted body (confident), and solves
/// every other vertex as the harmonic (graph-Laplacian) interpolation of its neighbours. Clothing, straps and bags that float
/// off the body therefore get smooth weights from the mesh connectivity instead of a noisy nearest-vertex guess.
pub fn harmonic_weights(pos: &[Vec3], idx: &[u32], skin: Vec<[(u16, f32); 4]>, dist: &[f32], nb: usize, seed_dist: f32, iters: usize) -> Vec<[(u16, f32); 4]> {
    let q = |p: Vec3| ((p.x * 20000.0).round() as i64, (p.y * 20000.0).round() as i64, (p.z * 20000.0).round() as i64);
    let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let rep: Vec<u32> = pos.iter().enumerate().map(|(i, p)| *weld.entry(q(*p)).or_insert(i as u32)).collect();
    let mut adj: Vec<Vec<u32>> = vec![vec![]; pos.len()];
    for t in idx.chunks(3) { for k in 0..3 { let (a, b) = (rep[t[k] as usize], rep[t[(k + 1) % 3] as usize]); if a != b { adj[a as usize].push(b); adj[b as usize].push(a); } } }
    for a in adj.iter_mut() { a.sort_unstable(); a.dedup(); }
    // a welded vertex is a seed if any of its coincident copies is close to the body
    let mut near = vec![f32::MAX; pos.len()]; for i in 0..pos.len() { let r = rep[i] as usize; near[r] = near[r].min(dist[i]); }
    let seed: Vec<bool> = (0..pos.len()).map(|i| rep[i] as usize == i && near[i] < seed_dist).collect();
    let mut w = vec![0.0f32; pos.len() * nb];
    for i in 0..pos.len() { if rep[i] as usize == i && seed[i] { for (j, x) in skin[i] { w[i * nb + j as usize] += x; } } }
    // initialise free vertices from their own transfer so isolated components keep something sensible
    for i in 0..pos.len() { if rep[i] as usize == i && !seed[i] { for (j, x) in skin[i] { w[i * nb + j as usize] += x; } } }
    for _ in 0..iters {
        for i in 0..pos.len() {
            if rep[i] as usize != i || seed[i] || adj[i].is_empty() { continue; }
            let k = 1.0 / adj[i].len() as f32;
            for b in 0..nb { let mut a = 0.0; for &n in &adj[i] { a += w[n as usize * nb + b]; } w[i * nb + b] = a * k; }
        }
    }
    (0..pos.len()).map(|i| {
        let r = rep[i] as usize; let row = &w[r * nb..(r + 1) * nb];
        let mut l: Vec<(u16, f32)> = row.iter().enumerate().filter(|(_, x)| **x > 1e-4).map(|(j, x)| (j as u16, *x)).collect();
        l.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0))); l.truncate(4);
        let tot: f32 = l.iter().map(|x| x.1).sum(); let mut o = [(0u16, 0.0f32); 4];
        if tot > 0.0 { for (k, x) in l.iter().enumerate() { o[k] = (x.0, x.1 / tot); } } else { o = skin[i]; } o
    }).collect()
}

/// Weld-average weights over coincident vertices (UV seams) and diffuse them over mesh edges, so neighbouring vertices
/// never pick different bones (the tearing you get from raw nearest-vertex transfer).
pub fn smooth_weights(pos: &[Vec3], idx: &[u32], skin: Vec<[(u16, f32); 4]>, passes: usize) -> Vec<[(u16, f32); 4]> {
    let q = |p: Vec3| ((p.x * 20000.0).round() as i64, (p.y * 20000.0).round() as i64, (p.z * 20000.0).round() as i64);
    let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let rep: Vec<u32> = pos.iter().enumerate().map(|(i, p)| *weld.entry(q(*p)).or_insert(i as u32)).collect();
    let mut adj: Vec<Vec<u32>> = vec![vec![]; pos.len()];
    for t in idx.chunks(3) { for k in 0..3 { let (a, b) = (rep[t[k] as usize], rep[t[(k + 1) % 3] as usize]); if a != b { adj[a as usize].push(b); adj[b as usize].push(a); } } }
    for a in adj.iter_mut() { a.sort_unstable(); a.dedup(); }
    let mut cur = skin;
    for _ in 0..passes {
        let prev = cur.clone();
        for i in 0..pos.len() {
            if rep[i] as usize != i { continue; }
            let mut m: HashMap<u16, f32> = HashMap::new();
            for (j, w) in prev[i] { if w > 0.0 { *m.entry(j).or_insert(0.0) += w * 0.5; } }
            if !adj[i].is_empty() { let k = 0.5 / adj[i].len() as f32; for &n in &adj[i] { for (j, w) in prev[n as usize] { if w > 0.0 { *m.entry(j).or_insert(0.0) += w * k; } } } }
            let mut l: Vec<(u16, f32)> = m.into_iter().collect(); l.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0))); l.truncate(4);
            let tot: f32 = l.iter().map(|x| x.1).sum(); let mut o = [(0u16, 0.0f32); 4]; for (k, x) in l.iter().enumerate() { o[k] = (x.0, x.1 / tot); } cur[i] = o;
        }
        for i in 0..pos.len() { cur[i] = cur[rep[i] as usize]; }
    }
    cur
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body() -> Option<BodyData> { Some(crate::anny_import::load_dir(&std::env::var("SAILOR_ANNY_DIR").ok()?).unwrap()) }
    /// Target = the same body, larger and non-uniformly bulked: the fit must recover it and keep every weight valid.
    #[test] fn fit_recovers_scaled_and_bulked_body_and_weights_are_valid() {
        let Some(b) = body() else { return };
        let pos: Vec<Vec3> = b.positions.iter().map(|p| { let v = Vec3::from(*p); Vec3::new(v.x * 1.15, v.y * 1.1 + 0.2, v.z * 1.25) }).collect();
        let t = Target { pos, uv: vec![[0.0; 2]; b.positions.len()], idx: b.indices.clone(), texture: None };
        let f = fit_body(&b, &t, 10);
        eprintln!("fit error mean/p95: before {:?} after {:?}", f.err_before, f.err_after);
        assert!(f.err_after.0 < f.err_before.0 * 0.5 + 1e-4 && f.err_after.0 < 0.006, "{:?} -> {:?}", f.err_before, f.err_after);
        let r = transfer_weights(&f.body, &t);
        for s in &r.skin { assert!((s.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-3); }
        assert!(f.body.bones.iter().all(|x| x.head.iter().all(|v| v.is_finite())));
    }
    /// Real generated character: set SAILOR_GLB to a TRELLIS GLB.
    #[test] fn real_generated_character_fits_and_rigs() {
        let (Some(b), Ok(g)) = (body(), std::env::var("SAILOR_GLB")) else { return };
        let t = load_glb(&g).unwrap(); eprintln!("target {} verts {} tris tex {:?}", t.pos.len(), t.idx.len() / 3, t.texture.as_ref().map(|x| x.dimensions()));
        let f = fit_body(&b, &t, 12);
        eprintln!("fit error mean/p95: before {:?} after {:?}", f.err_before, f.err_after);
        assert!(f.err_after.0 < f.err_before.0);
        let r = transfer_weights(&f.body, &t);
        assert_eq!(r.skin.len(), t.pos.len());
    }
}

#[cfg(test)]
mod pose_tests {
    use super::*;
    use crate::body_rig::*;
    use glam::Quat;
    /// Pose the rigged generated character hard (arm raise, knee bend, wrist twist) and require no stretched or exploded triangles.
    #[test] fn rigged_character_survives_hard_poses() {
        let (Ok(d), Ok(g)) = (std::env::var("SAILOR_ANNY_DIR"), std::env::var("SAILOR_GLB")) else { return };
        let body0 = crate::anny_import::load_dir(&d).unwrap(); let t = load_glb(&g).unwrap();
        let fit = fit_body(&body0, &t, 12); let (fb, sets) = add_twist_bones(&fit.body); let rig = transfer_weights(&fb, &t);
        let mesh = crate::anny_import::BodyData { orig_index: vec![], base_all: vec![], positions: rig.pos.iter().map(|p| p.to_array()).collect(), indices: rig.idx.clone(), bones: rig.bones.clone(), skin: rig.skin.clone() };
        let rest = rest_positions(&mesh);
        let mut p = Pose::rest(&mesh);
        let set = |p: &mut Pose, n: &str, q: Quat| { p.rots[bone_index(&mesh, n).unwrap()] = q; };
        set(&mut p, "upperarm_l", Quat::from_rotation_z(1.2)); set(&mut p, "lowerarm_l", Quat::from_rotation_x(1.6));
        set(&mut p, "thigh_r", Quat::from_rotation_x(-1.1)); set(&mut p, "calf_r", Quat::from_rotation_x(1.8));
        set(&mut p, "hand_r", Quat::from_axis_angle(bone_dir(&mesh, bone_index(&mesh, "lowerarm_r").unwrap()), 2.0));
        drive_twist(&mesh, &sets, &mut p);
        let posed = lbs(&mesh, &rest, &skin_mats(&mesh, &p));
        let stretch = |m: &crate::anny_import::BodyData, rest: &[Vec3], posed: &[Vec3]| -> (f32, f32, f32) {
            let mut r: Vec<f32> = vec![];
            for tri in m.indices.chunks(3) { for k in 0..3 { let (a, b) = (tri[k] as usize, tri[(k + 1) % 3] as usize); let e0 = rest[a].distance(rest[b]); if e0 > 1e-5 { r.push(posed[a].distance(posed[b]) / e0); } } }
            let f = |th: f32| r.iter().filter(|x| **x > th).count() as f32 / r.len() as f32; (f(2.0), f(4.0), r.iter().cloned().fold(0.0, f32::max))
        };
        let posed = lbs(&mesh, &rest, &skin_mats(&mesh, &p));
        // baseline: the base body's own skinning under the same pose (armpit/groin webbing is inherent to linear blending)
        let brest = rest_positions(&fb); let bposed = lbs(&fb, &brest, &skin_mats(&fb, &p));
        let (bf2, bf4, _) = stretch(&fb, &brest, &bposed); let (f2, f4, mx) = stretch(&mesh, &rest, &posed);
        eprintln!("stretched edges  character: >2x {:.2}% >4x {:.3}% (max {mx:.1}x)   base body: >2x {:.2}% >4x {:.3}%", f2 * 100.0, f4 * 100.0, bf2 * 100.0, bf4 * 100.0);
        let bin: Vec<u8> = posed.iter().flat_map(|v| v.to_array().into_iter().flat_map(|x| x.to_le_bytes())).collect(); std::fs::write("/tmp/posed.bin", bin).ok(); let dom: Vec<u8> = mesh.skin.iter().map(|s| s[0].0 as u8).collect(); std::fs::write("/tmp/dom.bin", dom).ok(); let rb: Vec<u8> = rest.iter().flat_map(|v| v.to_array().into_iter().flat_map(|x| x.to_le_bytes())).collect(); std::fs::write("/tmp/rest.bin", rb).ok();
        // Regression guard, not a quality claim: raw nearest-vertex weights + smoothing still leave ~0.6% of edges >4x under this extreme pose
        // (jacket/strap/satchel areas), about 7x the base body. Proper skin solving (bounded biharmonic weights) is the open fix.
        assert!(f2 < 0.01 && f4 < 0.0012, "stretch regressed: >2x {f2}, >4x {f4} (base {bf2}/{bf4})");
    }
}
