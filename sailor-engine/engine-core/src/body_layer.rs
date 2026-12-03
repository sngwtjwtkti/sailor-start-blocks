//! Real body layer under the clothes: the fitted MPFB2 body (CC0) with its own rig weights and UVs, conformed to sit inside
//! the generated garments, textured with the same skin model as the face. The generated mesh keeps only garments.
use glam::Vec3;
use std::collections::HashMap;

/// UV corners per body triangle, in the same vertex order and triangle order as `anny_import::build`.
pub fn uv_tris(dir: &str) -> Result<Vec<[(u32, [f32; 2]); 3]>, String> {
    let obj = std::fs::read_to_string(format!("{dir}/3dobjs/base.obj")).map_err(|e| e.to_string())?;
    let mut vts: Vec<[f32; 2]> = vec![]; let mut faces: Vec<Vec<(usize, usize)>> = vec![]; let mut in_body = false;
    for l in obj.lines() { let mut t = l.split_whitespace(); match t.next() {
        Some("vt") => { let p: Vec<f32> = t.take(2).filter_map(|x| x.parse().ok()).collect(); vts.push([p[0], p[1]]); }
        Some("g") => in_body = t.next() == Some("body"),
        Some("f") if in_body => faces.push(t.filter_map(|x| { let mut it = x.split('/'); Some((it.next()?.parse::<usize>().ok()? - 1, it.next()?.parse::<usize>().ok()? - 1)) }).collect()),
        _ => {} } }
    let mut remap: HashMap<usize, u32> = HashMap::new(); let mut out = vec![];
    for f in &faces { for k in 1..f.len() - 1 { let c = [f[0], f[k], f[k + 1]];
        let mut tri = [(0u32, [0.0f32; 2]); 3];
        for (j, (v, t)) in c.iter().enumerate() { let n = remap.len() as u32; let id = *remap.entry(*v).or_insert(n); tri[j] = (id, vts[*t]); }
        out.push(tri); } }
    Ok(out)
}

/// Push body vertices that are not at least `gap` inside the garment surface back inside it (smoothed displacement).
pub fn conform(body: &[Vec3], tris: &[u32], garment_pos: &[Vec3], garment_n: &[Vec3], gids: &[u32], gap: f32, reach: f32) -> Vec<Vec3> {
    let near = crate::head_swap::nearest_index(garment_pos, gids, reach * 0.5);
    let mut d = vec![Vec3::ZERO; body.len()];
    for (i, p) in body.iter().enumerate() {
        if let Some((j, dist)) = near(*p) { if dist < reach { let (g, n) = (garment_pos[j as usize], garment_n[j as usize]);
            let s = (*p - g).dot(n); if s > -gap { d[i] = -n * (s + gap); } } }
    }
    let mut adj: Vec<Vec<u32>> = vec![vec![]; body.len()];
    for t in tris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); adj[a].push(b as u32); adj[b].push(a as u32); } }
    // smooth while never shrinking any required push (max-preserving blur)
    for _ in 0..12 { let d0 = d.clone(); for i in 0..body.len() { if adj[i].is_empty() { continue; }
        let avg = (d0[i] + adj[i].iter().fold(Vec3::ZERO, |a, &j| a + d0[j as usize])) / (adj[i].len() + 1) as f32;
        d[i] = if avg.length() > d0[i].length() { avg } else { d0[i] }; } }
    let out: Vec<Vec3> = body.iter().zip(&d).map(|(p, x)| *p + *x).collect();
    let pushed = d.iter().filter(|x| x.length() > 0.0).count();
    let still = out.iter().filter(|p| near(**p).map_or(false, |(j, dist)| dist < reach && (**p - garment_pos[j as usize]).dot(garment_n[j as usize]) > 0.0)).count();
    let none = body.iter().filter(|p| near(**p).map_or(true, |(_, dist)| dist >= reach)).count();
    eprintln!("conform: {pushed} of {} body vertices pushed, {still} still outside, {none} with no garment within reach", body.len());
    out
}

pub fn marks(bones: &[crate::anny_import::Bone], pos: &[Vec3], upm: f32) -> crate::skin_maps::BodyMarks {
    let b = |n: &str| bones.iter().find(|x| x.name == n).map(|x| Vec3::from(x.head) / upm).unwrap_or(Vec3::ZERO);
    let t = |n: &str| bones.iter().find(|x| x.name == n).map(|x| Vec3::from(x.tail) / upm).unwrap_or(Vec3::ZERO);
    let front = |c: Vec3| { pos.iter().map(|p| *p / upm).filter(|p| (p.y - c.y).abs() < 0.01 && (p.x - c.x).abs() < 0.01).fold(c, |a, p| if p.z > a.z { p } else { a }) };
    let sp = b("spine_01"); let ch = b("spine_03");
    let mut knuckles = vec![]; let mut tips = vec![];
    for s in ["l", "r"] { for f in ["index", "middle", "ring", "pinky", "thumb"] { knuckles.push(b(&format!("{f}_01_{s}"))); knuckles.push(b(&format!("{f}_02_{s}"))); tips.push(t(&format!("{f}_03_{s}"))); } }
    crate::skin_maps::BodyMarks { elbows: [b("lowerarm_l"), b("lowerarm_r")], knees: [b("calf_l"), b("calf_r")], knuckles, tips,
        navel: front(sp + Vec3::new(0.0, 0.03, 0.0)), chest: [front(ch + Vec3::new(0.095, -0.05, 0.0)), front(ch + Vec3::new(-0.095, -0.05, 0.0))],
        shoulders: [b("upperarm_l"), b("upperarm_r")] }
}

/// Sink clothed regions of the fitted body (which was fitted to the garments' outer surface) inward by `depth` along its own
/// normals, with smooth falloff into bare skin (`bare` per vertex 0..1), then conform the rest iteratively.
pub fn sink_under_garments(body: &[Vec3], tris: &[u32], clothed: &[f32], depth: &[f32], garment_pos: &[Vec3], garment_n: &[Vec3], gids: &[u32], gap: f32, reach: f32) -> Vec<Vec3> {
    let mut n = crate::hero_render::welded_normals(body, tris);
    let c = body.iter().fold(Vec3::ZERO, |a, p| a + *p) / body.len() as f32;
    let out_b = body.iter().zip(&n).filter(|(p, x)| x.dot(Vec3::new(p.x - c.x, 0.0, p.z - c.z)) > 0.0).count() as f32 / body.len() as f32;
    let cg = garment_pos.iter().fold(Vec3::ZERO, |a, p| a + *p) / garment_pos.len() as f32;
    let out_g = garment_pos.iter().zip(garment_n).filter(|(p, x)| x.dot(Vec3::new(p.x - cg.x, 0.0, p.z - cg.z)) > 0.0).count() as f32 / garment_pos.len() as f32;
    eprintln!("orientation: body normals outward {:.0}%, garment normals outward {:.0}%", out_b * 100.0, out_g * 100.0);
    if out_b < 0.5 { for x in n.iter_mut() { *x = -*x; } }
    let mut adj: Vec<Vec<u32>> = vec![vec![]; body.len()];
    for t in tris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); adj[a].push(b as u32); adj[b].push(a as u32); } }
    let mut w = clothed.to_vec();
    for _ in 0..8 { let w0 = w.clone(); for i in 0..body.len() { if adj[i].is_empty() { continue; } w[i] = (w0[i] + adj[i].iter().map(|&j| w0[j as usize]).sum::<f32>()) / (adj[i].len() + 1) as f32; } }
    let mut p: Vec<Vec3> = body.iter().enumerate().map(|(i, x)| *x - n[i] * depth[i] * w[i]).collect();
    let _ = (gids, gap, reach); p
}

/// Sink clothed regions toward each vertex's dominant bone axis (always inward), never more than 55% of the local radius.
pub fn sink_to_bones(body: &[Vec3], tris: &[u32], bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]], clothed: &[f32], depth: &[f32]) -> Vec<Vec3> {
    let mut adj: Vec<Vec<u32>> = vec![vec![]; body.len()];
    for t in tris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); adj[a].push(b as u32); adj[b].push(a as u32); } }
    let mut w = clothed.to_vec();
    for _ in 0..8 { let w0 = w.clone(); for i in 0..body.len() { if adj[i].is_empty() { continue; } w[i] = (w0[i] + adj[i].iter().map(|&j| w0[j as usize]).sum::<f32>()) / (adj[i].len() + 1) as f32; } }
    let mut d: Vec<Vec3> = body.iter().enumerate().map(|(i, p)| {
        // weighted closest points on the influencing bone segments
        let mut axis = Vec3::ZERO; let mut tw = 0.0;
        for (j, wt) in skin[i] { if wt <= 0.0 { continue; } let b = &bones[j as usize]; let (h, t) = (Vec3::from(b.head), Vec3::from(b.tail));
            let ab = t - h; let u = ((*p - h).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0); axis += (h + ab * u) * wt; tw += wt; }
        if tw <= 0.0 { return Vec3::ZERO; }
        let to = axis / tw - *p; let r = to.length(); if r < 1e-6 { return Vec3::ZERO; }
        to / r * (depth[i] * w[i]).min(r * 0.55)
    }).collect();
    for _ in 0..3 { let d0 = d.clone(); for i in 0..body.len() { if adj[i].is_empty() { continue; } d[i] = (d0[i] * 2.0 + adj[i].iter().fold(Vec3::ZERO, |a, &j| a + d0[j as usize])) / (adj[i].len() + 2) as f32; } }
    body.iter().zip(&d).map(|(p, x)| *p + *x).collect()
}

/// Natural body with the character's proportions: each base-body vertex follows its bones from the base skeleton to the
/// fitted skeleton (head-to-head translation, bone-direction rotation, length scale), so the anatomy stays human while limb
/// lengths, posture and size match the generated character.
pub fn retarget_body(base: &crate::anny_import::BodyData, fitted_bones: &[crate::anny_import::Bone]) -> Vec<Vec3> {
    let mut mats: Vec<glam::Mat4> = Vec::with_capacity(base.bones.len());
    for (i, (b, f)) in base.bones.iter().zip(fitted_bones).enumerate() {
        let (bh, bt, ft0, fh0) = (Vec3::from(b.head), Vec3::from(b.tail), Vec3::from(f.tail), Vec3::from(f.head));
        // a child starts exactly where its parent's mapping puts the joint, so joints never separate
        let is_finger = ["index", "middle", "ring", "pinky", "thumb"].iter().any(|k| b.name.contains(k));
        if is_finger { if let Some(pa) = b.parent { if pa < i { mats.push(mats[pa]); continue; } } }
        let fh = match b.parent { Some(pa) if pa < i => mats[pa].transform_point3(bh), _ => fh0 };
        let (db, df) = (bt - bh, ft0 - fh0);
        let rot = glam::Quat::from_rotation_arc(db.normalize_or(Vec3::Y), df.normalize_or(Vec3::Y));
        let s = (df.length() / db.length().max(1e-6)).clamp(0.6, 1.6);
        mats.push(glam::Mat4::from_translation(fh) * glam::Mat4::from_quat(rot) * glam::Mat4::from_scale(Vec3::splat(s)) * glam::Mat4::from_translation(-bh));
    }
    base.positions.iter().zip(&base.skin).map(|(p, w)| { let p = Vec3::from(*p);
        let mut o = Vec3::ZERO; let mut t = 0.0; for (j, x) in w { if *x > 0.0 { o += mats[*j as usize].transform_point3(p) * *x; t += x; } }
        if t > 0.0 { o / t } else { p } }).collect()
}
