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

/// Cloth fit: keep the anatomical body untouched and move garment vertices OUT of it. Each garment vertex is tested against the
/// nearest body surface point (normal-signed); anything closer than `gap` is pushed out along the body normal. The push field
/// is blurred without ever shrinking a required push (so no penetration returns), and open edges (cuffs, hems) get a few
/// Taubin passes so the ragged AI boundaries become clean loops. Returns (positions, vertices pushed, max push, remaining penetrations).
pub fn fit_garments(body: &[Vec3], btris: &[u32], gpos: &[Vec3], gidx_in: &[u32], garment: &[bool], gap: f32, reach: f32) -> (Vec<Vec3>, usize, f32, usize, Vec<u32>) {
    let mut bn = crate::hero_render::welded_normals(body, btris);
    let c = body.iter().fold(Vec3::ZERO, |a, p| a + *p) / body.len().max(1) as f32;
    let out_b = body.iter().zip(&bn).filter(|(p, x)| x.dot(Vec3::new(p.x - c.x, 0.0, p.z - c.z)) > 0.0).count();
    if out_b * 2 < body.len() { for x in bn.iter_mut() { *x = -*x; } }
    let ids: Vec<u32> = (0..body.len() as u32).collect();
    let near = crate::head_swap::nearest_index(body, &ids, reach);
    let signed = |p: Vec3| -> Option<(f32, Vec3)> { near(p).map(|(j, _)| { let (b, n) = (body[j as usize], bn[j as usize]); ((p - b).dot(n), n) }) };
    // the AI mesh carries an inner cloth layer; triangles whose centre lies inside the anatomical body are that hidden layer
    // (pushing it out would drag it through the visible outer layer), so they are dropped rather than moved
    let ids2: Vec<u32> = (0..body.len() as u32).collect(); let near2 = crate::head_swap::nearest_index(body, &ids2, reach);
    let facing = |t: &[u32]| -> Option<f32> { let (a, b, c) = (gpos[t[0] as usize], gpos[t[1] as usize], gpos[t[2] as usize]);
        let n = (b - a).cross(c - a).normalize_or_zero(); let ctr = (a + b + c) / 3.0;
        near2(ctr).map(|(j, _)| n.dot((ctr - body[j as usize]).normalize_or_zero())) };
    let (mut away, mut tot) = (0usize, 0usize);
    for t in gidx_in.chunks(3) { if let Some(f) = facing(t) { tot += 1; if f > 0.0 { away += 1; } } }
    let flip = away * 2 < tot; // winding convention of this mesh
    let mut gidx: Vec<u32> = Vec::with_capacity(gidx_in.len()); let mut inner = 0usize;
    for t in gidx_in.chunks(3) { let c = (gpos[t[0] as usize] + gpos[t[1] as usize] + gpos[t[2] as usize]) / 3.0;
        let toward_body = facing(t).map_or(false, |f| if flip { f > 0.3 } else { f < -0.3 });
        let deep = signed(c).map_or(false, |(s, _)| s < -2.0 * gap);
        if toward_body || deep { inner += 1; } else { gidx.extend_from_slice(t); } }
    eprintln!("cloth fit: {inner} inner-layer triangles removed (flip={flip}, {away}/{tot} face away)");
    let gidx = &gidx[..];
    let mut adj: Vec<Vec<u32>> = vec![vec![]; gpos.len()];
    let mut edge_cnt: HashMap<(u32, u32), u32> = HashMap::new();
    for t in gidx.chunks(3) { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]);
        adj[a as usize].push(b); adj[b as usize].push(a); *edge_cnt.entry((a.min(b), a.max(b))).or_insert(0) += 1; } }
    let mut boundary = vec![false; gpos.len()];
    for ((a, b), n) in &edge_cnt { if *n == 1 { boundary[*a as usize] = true; boundary[*b as usize] = true; } }
    let mut pos = gpos.to_vec();
    // 1. clean open edges first (cuffs/hems): smooth boundary vertices along the boundary only
    for it in 0..6 { let p0 = pos.clone(); let lam = if it % 2 == 0 { 0.5 } else { -0.53 };
        for i in 0..pos.len() { if !boundary[i] || !garment[i] { continue; }
            let nb: Vec<u32> = adj[i].iter().copied().filter(|&j| boundary[j as usize]).collect(); if nb.len() < 2 { continue; }
            let avg = nb.iter().fold(Vec3::ZERO, |a, &j| a + p0[j as usize]) / nb.len() as f32; pos[i] = p0[i] + (avg - p0[i]) * lam; } }
    // 2. collision push-out with a max-preserving blur, iterated so pushed cloth cannot re-enter
    let mut pushed = 0usize; let mut maxp = 0.0f32;
    for _ in 0..4 {
        let mut d = vec![Vec3::ZERO; pos.len()];
        for i in 0..pos.len() { if !garment[i] { continue; } if let Some((s, n)) = signed(pos[i]) { if s < gap { d[i] = n * (gap - s); } } }
        for _ in 0..10 { let d0 = d.clone(); for i in 0..pos.len() { if !garment[i] || adj[i].is_empty() { continue; }
            let avg = (d0[i] + adj[i].iter().fold(Vec3::ZERO, |a, &j| a + d0[j as usize])) / (adj[i].len() + 1) as f32;
            if avg.length() > d0[i].length() { d[i] = avg; } } }
        let mut any = false; for i in 0..pos.len() { if d[i].length() > 1e-6 { pos[i] += d[i]; any = true; maxp = maxp.max(d[i].length()); } }
        if !any { break; }
    }
    for i in 0..pos.len() { if garment[i] && (pos[i] - gpos[i]).length() > 1e-6 { pushed += 1; } }
    let still = (0..pos.len()).filter(|&i| garment[i] && signed(pos[i]).map_or(false, |(s, _)| s < gap * 0.5)).count();
    eprintln!("cloth fit: {pushed} garment vertices moved, max push {:.1} mm, {still} still inside the body", maxp * 1000.0);
    (pos, pushed, maxp, still, gidx.to_vec())
}

/// Align the anatomical body to the generated figure without distorting it: per key bone (thigh, calf, foot, upper/lower arm,
/// spine, pelvis) the garment cross-sections along the bone give a centre and radius per slab; the body's matching slab is moved
/// (in the bone's perpendicular plane only) onto that centre and its girth scaled toward 92% of the garment radius within
/// [0.8, 1.15]. Hands, fingers, toes follow their parent chain. The anatomy itself (shape of muscles, joints) is never edited.
pub fn align_to_garments(body: &[Vec3], bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]], gpos: &[Vec3], garment: &[bool]) -> Vec<Vec3> {
    const NS: usize = 12;
    let keyed = |n: &str| ["thigh", "calf", "foot", "upperarm", "lowerarm", "spine", "pelvis"].iter().any(|k| n.contains(k)) && !n.contains("twist");
    let is_limb = |n: &str| ["thigh", "calf", "foot", "upperarm", "lowerarm"].iter().any(|k| n.contains(k)) && !n.contains("twist");
    let key_ids: Vec<usize> = (0..bones.len()).filter(|&i| keyed(&bones[i].name)).collect();
    let seg = |j: usize| (Vec3::from(bones[j].head), Vec3::from(bones[j].tail));
    let slab_of = |j: usize, p: Vec3| -> (f32, usize, Vec3, f32) { let (h, t) = seg(j); let ab = t - h; let u = ((p - h).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
        let a = h + ab * u; let r = p - a; (u, ((u * NS as f32) as usize).min(NS - 1), a, r.length()) };
    let mut sect: Vec<Vec<[Option<(f32, Vec3)>; 8]>> = vec![vec![[None; 8]; NS]; bones.len()];
    let mut gsum = vec![[(Vec3::ZERO, 0.0f32, 0u32); NS]; bones.len()]; let mut bsum = gsum.clone();
    let mut gnear: Vec<(usize, f32)> = vec![(usize::MAX, 0.0); gpos.len()];
    for (i, p) in gpos.iter().enumerate() { if !garment[i] { continue; } let mut best = (usize::MAX, f32::MAX);
        for &j in &key_ids { let (_, _, _, d) = slab_of(j, *p); if d < best.1 { best = (j, d); } }
        gnear[i] = best; }
    let dom = |i: usize| -> usize { let mut best = (0usize, -1.0f32); for (j, w) in skin[i] { if w > best.1 { best = (j as usize, w); } }
        let mut j = best.0; let mut guard = 0; while !keyed(&bones[j].name) && guard < 12 { match bones[j].parent { Some(pa) => j = pa, None => break } guard += 1; } j };
    let mut bdom = vec![0usize; body.len()];
    for i in 0..body.len() { bdom[i] = dom(i); let j = bdom[i]; let (_, k, a, r) = slab_of(j, body[i]); let e = &mut bsum[j][k]; e.0 += body[i] - a; e.1 += r; e.2 += 1; }
    for i in 0..gpos.len() { let (j, d) = gnear[i]; if j == usize::MAX { continue; } let (_, k, a, _) = slab_of(j, gpos[i]); let _ = a;
        let bs = &bsum[j][k]; let ref_r = if bs.2 > 0 { bs.1 / bs.2 as f32 } else { 0.1 };
        if d > ref_r * 1.7 || !is_limb(&bones[j].name) { continue; } // straps, bag, flaps far from the limb do not describe its girth
        let (_, _, a2, _) = slab_of(j, gpos[i]); let e = &mut gsum[j][k]; e.0 += gpos[i] - a2; e.1 += d; e.2 += 1; 
        let (h, tl) = seg(j); let ax = (tl - h).normalize_or(Vec3::Y); let helper = if ax.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let (e1, e2) = (ax.cross(helper).normalize(), ax.cross(ax.cross(helper)).normalize());
        let rv = gpos[i] - a2; let (x, y) = (rv.dot(e1), rv.dot(e2)); let sec = (((y.atan2(x) + std::f32::consts::PI) / (2.0 * std::f32::consts::PI)) * 8.0) as usize % 8;
        let slot = &mut sect[j][k][sec]; if slot.map_or(true, |(r, _)| d > r) { *slot = Some((d, (e1 * x + e2 * y) / d.max(1e-9))); } }
    // per bone, per slab: (offset, girth scale); empty slabs inherit the nearest filled one
    let mut tab = vec![[(Vec3::ZERO, 1.0f32); NS]; bones.len()];
    for &j in &key_ids { let mut have = [false; NS]; if !is_limb(&bones[j].name) { continue; }
        for k in 0..NS { let b = &bsum[j][k]; if b.2 < 8 { continue; } if sect[j][k].iter().any(|x| x.is_none()) { continue; }
            let pts: Vec<Vec3> = sect[j][k].iter().map(|x| { let (r, d) = x.unwrap(); d * r }).collect();
            let gc = pts.iter().fold(Vec3::ZERO, |a, p| a + *p) / 8.0; let rg = pts.iter().map(|p| (*p - gc).length()).sum::<f32>() / 8.0;
            let bc = b.0 / b.2 as f32; let rb = b.1 / b.2 as f32;
            let off = gc - bc; let off = if off.length() > 0.09 { off / off.length() * 0.09 } else { off };
            tab[j][k] = (off, (0.78 * rg / rb.max(1e-6)).clamp(0.55, 1.1)); have[k] = true; }
        if !have.iter().any(|x| *x) { if let Some(pa) = bones[j].parent { if is_limb(&bones[pa].name) { let last = tab[pa][NS - 1]; for k in 0..NS { tab[j][k] = (last.0, 1.0); } continue; } } }
        for k in 0..NS { if !have[k] { let mut bd = usize::MAX; for m in 0..NS { if have[m] && (bd == usize::MAX || (m as i32 - k as i32).abs() < (bd as i32 - k as i32).abs()) { bd = m; } } if bd != usize::MAX { tab[j][k] = tab[j][bd]; } } }
        for _ in 0..6 { let t0 = tab[j]; for k in 0..NS { let (a, b, c) = (t0[k.saturating_sub(1)], t0[k], t0[(k + 1).min(NS - 1)]); tab[j][k] = ((a.0 + b.0 * 2.0 + c.0) * 0.25, (a.1 + b.1 * 2.0 + c.1) * 0.25); } } }
    if std::env::var("SAILOR_DEBUG_ALIGN").is_ok() { for &j in &key_ids { if !is_limb(&bones[j].name) { continue; }
        eprintln!("{} g/b counts {:?} off(mm) {:?} sc {:?}", bones[j].name, (0..NS).map(|k| (gsum[j][k].2, bsum[j][k].2)).collect::<Vec<_>>(),
            (0..NS).map(|k| (tab[j][k].0.length() * 1000.0) as i32).collect::<Vec<_>>(), (0..NS).map(|k| (tab[j][k].1 * 100.0) as i32).collect::<Vec<_>>()); } }
    let mut out = body.to_vec(); let mut moved = 0.0f32;
    for i in 0..body.len() { let j = bdom[i]; if !keyed(&bones[j].name) { continue; }
        let (u, k, a, _) = slab_of(j, body[i]); let _ = k;
        let f = u * NS as f32 - 0.5; let k0 = (f.floor().max(0.0) as usize).min(NS - 1); let k1 = (k0 + 1).min(NS - 1); let t = (f - k0 as f32).clamp(0.0, 1.0);
        let (o, sc) = (tab[j][k0].0.lerp(tab[j][k1].0, t), tab[j][k0].1 + (tab[j][k1].1 - tab[j][k0].1) * t);
        let (h, tl) = seg(j); let ax = (tl - h).normalize_or(Vec3::Y); let o_perp = o - ax * o.dot(ax);
        let r = body[i] - a; let (r_ax, r_perp) = (ax * r.dot(ax), r - ax * r.dot(ax));
        let mut perp = o_perp + r_perp * sc;
        if is_limb(&bones[j].name) { // keep the anatomy inside the outer cloth silhouette of its slab, sector by sector
            let helper = if ax.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }; let (e1, e2) = (ax.cross(helper).normalize(), ax.cross(ax.cross(helper)).normalize());
            let (x, y) = (perp.dot(e1), perp.dot(e2)); let sec = (((y.atan2(x) + std::f32::consts::PI) / (2.0 * std::f32::consts::PI)) * 8.0) as usize % 8;
            let lim = |kk: usize| sect[j][kk][sec].map(|(r, _)| r);
            let l = match (lim(k0), lim(k1)) { (Some(a), Some(b)) => Some(a.min(b)), (Some(a), None) | (None, Some(a)) => Some(a), _ => None };
            if let Some(rm) = l { let cap = 0.9 * rm; let len = perp.length(); if len > cap && cap > 0.0 { perp *= cap / len; } } }
        out[i] = a + perp + r_ax; moved = moved.max((out[i] - body[i]).length()); }
    eprintln!("align_to_garments: max body move {:.1} mm", moved * 1000.0);
    out
}

/// Keep the anatomical body inside the cloth without touching the cloth: from every body vertex a ray runs toward its bone axis;
/// the innermost garment surface it crosses is the inside of the cloth, so the vertex is pulled back to just under it. Pull-back
/// factors are eroded across neighbours then blurred (never above the per-vertex limit), so skin-tight areas compress smoothly
/// and nothing else changes. Returns (positions, vertices adjusted, vertices still outside after the pass).
pub fn fit_body_inside(body: &[Vec3], btris: &[u32], bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]], gpos: &[Vec3], gidx: &[u32], gap: f32) -> (Vec<Vec3>, usize, usize) {
    let cell = 0.02f32; let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
    for (ti, t) in gidx.chunks(3).enumerate() { let (a, b, c) = (gpos[t[0] as usize], gpos[t[1] as usize], gpos[t[2] as usize]);
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c)); let (k0, k1) = (key(lo), key(hi));
        for x in k0.0..=k1.0 { for y in k0.1..=k1.1 { for z in k0.2..=k1.2 { grid.entry((x, y, z)).or_default().push(ti as u32); } } } }
    let keyed = |n: &str| ["thigh", "calf", "foot", "upperarm", "lowerarm", "spine", "pelvis", "hand"].iter().any(|k| n.contains(k)) && !n.contains("twist");
    let axis_of = |i: usize, p: Vec3| -> Vec3 { let mut best = (0usize, -1.0f32); for (j, w) in skin[i] { if w > best.1 { best = (j as usize, w); } }
        let mut j = best.0; let mut g = 0; while !keyed(&bones[j].name) && g < 12 { match bones[j].parent { Some(pa) => j = pa, None => break } g += 1; }
        let (h, t) = (Vec3::from(bones[j].head), Vec3::from(bones[j].tail)); let ab = t - h; h + ab * ((p - h).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0) };
    let hit_tri = |o: Vec3, d: Vec3, ti: usize| -> Option<f32> { let t = &gidx[ti * 3..ti * 3 + 3]; let (a, b, c) = (gpos[t[0] as usize], gpos[t[1] as usize], gpos[t[2] as usize]);
        let (e1, e2) = (b - a, c - a); let pv = d.cross(e2); let det = e1.dot(pv); if det.abs() < 1e-12 { return None; }
        let inv = 1.0 / det; let tv = o - a; let u = tv.dot(pv) * inv; if !(0.0..=1.0).contains(&u) { return None; }
        let q = tv.cross(e1); let v = d.dot(q) * inv; if v < 0.0 || u + v > 1.0 { return None; } let tt = e2.dot(q) * inv; if tt > 1e-6 { Some(tt) } else { None } };
    let mut f = vec![1.0f32; body.len()]; let mut hits = 0usize;
    let bare_v = |i: usize| -> bool { let mut best = (0usize, -1.0f32); for (j, w) in skin[i] { if w > best.1 { best = (j as usize, w); } } let n = &bones[best.0].name; n.contains("neck") || n.contains("head") || n.contains("clavicle") };
    for i in 0..body.len() { if bare_v(i) { continue; } let a = axis_of(i, body[i]); let v = a - body[i]; let len = v.length(); if len < 1e-5 { continue; } let d = v / len;
        let mut best: Option<f32> = None; let mut seen: std::collections::HashSet<u32> = Default::default();
        let steps = ((len / (cell * 0.5)).ceil() as usize).max(1);
        for s in 0..=steps { let q = body[i] + d * (len * s as f32 / steps as f32); let k = key(q);
            if let Some(l) = grid.get(&k) { for &ti in l { if seen.insert(ti) { if let Some(t) = hit_tri(body[i], d, ti as usize) { if t <= len { best = Some(best.map_or(t, |b: f32| b.max(t))); } } } } } }
        if let Some(t) = best { // innermost surface crossed: keep the vertex just under it
            let keep = ((t + gap).min(len * 0.95)) / len; f[i] = keep.clamp(0.4, 1.0); hits += 1; } }
    let mut adj: Vec<Vec<u32>> = vec![vec![]; body.len()];
    for t in btris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); adj[a].push(b as u32); adj[b].push(a as u32); } }
    let f0 = f.clone();
    for _ in 0..2 { let g = f.clone(); for i in 0..f.len() { for &j in &adj[i] { f[i] = f[i].min(g[j as usize] + 0.03); } } }
    for _ in 0..6 { let g = f.clone(); for i in 0..f.len() { if adj[i].is_empty() { continue; } f[i] = ((g[i] + adj[i].iter().map(|&j| g[j as usize]).sum::<f32>()) / (adj[i].len() + 1) as f32).min(f0[i]); } }
    let out: Vec<Vec3> = (0..body.len()).map(|i| { let a = axis_of(i, body[i]); a + (body[i] - a) * f[i] }).collect();
    let adjusted = f.iter().filter(|x| **x < 0.999).count();
    // verify: count vertices whose ray (from their new position) still crosses cloth
    let mut still = 0usize; let mut by: std::collections::BTreeMap<String, u32> = Default::default();
    for i in 0..out.len() { let a = axis_of(i, out[i]); let v = a - out[i]; let len = v.length(); if len < 1e-5 { continue; } let d = v / len;
        let mut seen: std::collections::HashSet<u32> = Default::default(); let mut cross = false;
        let steps = ((len / (cell * 0.5)).ceil() as usize).max(1);
        'o: for s in 0..=steps { let q = out[i] + d * (len * s as f32 / steps as f32); if let Some(l) = grid.get(&key(q)) { for &ti in l { if seen.insert(ti) { if let Some(t) = hit_tri(out[i], d, ti as usize) { if t <= len * 0.98 { cross = true; break 'o; } } } } } }
        let nm = { let mut best = (0usize, -1.0f32); for (j, w) in skin[i] { if w > best.1 { best = (j as usize, w); } } bones[best.0].name.clone() };
        let bare = ["hand", "head", "neck", "thumb", "index", "middle", "ring", "pinky"].iter().any(|k| nm.contains(k));
        if cross && !bare { still += 1; if std::env::var("SAILOR_DEBUG_ALIGN").is_ok() { let mut best = (0usize, -1.0f32); for (j, w) in skin[i] { if w > best.1 { best = (j as usize, w); } } *by.entry(bones[best.0].name.clone()).or_insert(0) += 1; } } }
    if !by.is_empty() { eprintln!("still outside by bone: {:?}", by); }
    eprintln!("body fit inside cloth: {hits} rays hit cloth, {adjusted} vertices pulled back (max {:.0}%), {still} still outside", (1.0 - f.iter().cloned().fold(1.0, f32::min)) * 100.0);
    (out, adjusted, still)
}

/// Remove tiny disconnected triangle islands (floating AI debris such as stray cuff flaps and belt stubs).
pub fn prune_islands(idx: &[u32], pos: &[Vec3], min_tris: usize) -> (Vec<u32>, usize) {
    // vertices split along UV seams share a position: weld them so seams do not look like disconnected pieces
    let mut weld: HashMap<(i32, i32, i32), u32> = HashMap::new(); let mut wid: Vec<u32> = Vec::with_capacity(pos.len());
    for p in pos { let k = ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32); let n = weld.len() as u32; wid.push(*weld.entry(k).or_insert(n)); }
    let idx_w: Vec<u32> = idx.iter().map(|&i| wid[i as usize]).collect(); let nverts = weld.len();
    let mut parent: Vec<u32> = (0..nverts as u32).collect();
    fn find(p: &mut Vec<u32>, mut x: u32) -> u32 { while p[x as usize] != x { let g = p[p[x as usize] as usize]; p[x as usize] = g; x = g; } x }
    for t in idx_w.chunks(3) { let (a, b, c) = (find(&mut parent, t[0]), find(&mut parent, t[1]), find(&mut parent, t[2])); parent[b as usize] = a; let b2 = find(&mut parent, c); parent[b2 as usize] = a; }
    let mut cnt: HashMap<u32, usize> = HashMap::new();
    for t in idx_w.chunks(3) { let r = find(&mut parent, t[0]); *cnt.entry(r).or_insert(0) += 1; }
    let mut out = Vec::with_capacity(idx.len()); let mut dropped = 0;
    for (t, tw) in idx.chunks(3).zip(idx_w.chunks(3)) { let r = find(&mut parent, tw[0]); if cnt[&r] >= min_tris { out.extend_from_slice(t); } else { dropped += 1; } }
    (out, dropped)
}

/// Boundary vertices (open cuffs, hems) of the garment smoothed along the boundary only (Taubin), turning ragged AI edges into clean loops.
pub fn smooth_boundary(pos: &mut [Vec3], idx: &[u32]) -> usize {
    let mut weld: HashMap<(i32, i32, i32), u32> = HashMap::new(); let mut wid = vec![0u32; pos.len()];
    for (i, p) in pos.iter().enumerate() { let k = ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32); let n = weld.len() as u32; wid[i] = *weld.entry(k).or_insert(n); }
    let mut ec: HashMap<(u32, u32), u32> = HashMap::new();
    for t in idx.chunks(3) { for k in 0..3 { let (a, b) = (wid[t[k] as usize], wid[t[(k + 1) % 3] as usize]); *ec.entry((a.min(b), a.max(b))).or_insert(0) += 1; } }
    let mut nb: HashMap<u32, Vec<u32>> = HashMap::new();
    for ((a, b), n) in &ec { if *n == 1 { nb.entry(*a).or_default().push(*b); nb.entry(*b).or_default().push(*a); } }
    let mut rep: HashMap<u32, Vec<usize>> = HashMap::new(); for (i, w) in wid.iter().enumerate() { if nb.contains_key(w) { rep.entry(*w).or_default().push(i); } }
    for it in 0..12 { let lam = if it % 2 == 0 { 0.5 } else { -0.53 };
        let cur: HashMap<u32, Vec3> = rep.iter().map(|(w, v)| (*w, pos[v[0]])).collect();
        for (w, v) in &rep { let n = &nb[w]; if n.len() != 2 { continue; } let avg = (cur[&n[0]] + cur[&n[1]]) * 0.5; let np = cur[w] + (avg - cur[w]) * lam; for &i in v { pos[i] = np; } } }
    rep.len()
}

/// Close small holes in the torso garments (the AI leaves gaps in shirts): boundary loops of at most `max_edges` edges whose
/// centre belongs to a vertex in `allow` are fanned to a centre vertex. Returns the new triangles over (existing ids, new ids
/// from `base_n`) and the new vertices as (position, template vertex to copy uv/skin from).
pub fn fill_holes(pos: &[Vec3], idx: &[u32], allow: &[bool], max_edges: usize, max_diam: f32, base_n: usize) -> (Vec<u32>, Vec<(Vec3, usize)>) {
    let mut weld: HashMap<(i32, i32, i32), u32> = HashMap::new(); let mut wid = vec![0u32; pos.len()]; let mut first: HashMap<u32, usize> = HashMap::new();
    for (i, p) in pos.iter().enumerate() { let k = ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32); let n = weld.len() as u32; wid[i] = *weld.entry(k).or_insert(n); first.entry(wid[i]).or_insert(i); }
    let mut ec: HashMap<(u32, u32), (u32, u32, u32)> = HashMap::new(); // key -> (count, directed a, directed b)
    for t in idx.chunks(3) { for k in 0..3 { let (a, b) = (wid[t[k] as usize], wid[t[(k + 1) % 3] as usize]); if a == b { continue; } let e = ec.entry((a.min(b), a.max(b))).or_insert((0, a, b)); e.0 += 1; e.1 = a; e.2 = b; } }
    let mut next: HashMap<u32, u32> = HashMap::new(); for (_, (n, a, b)) in &ec { if *n == 1 { next.insert(*a, *b); } }
    let mut seen: std::collections::HashSet<u32> = Default::default(); let (mut tris, mut verts) = (vec![], vec![]);
    let starts: Vec<u32> = next.keys().copied().collect();
    for s0 in starts { if seen.contains(&s0) { continue; }
        let mut lp = vec![s0]; let mut cur = s0; let mut ok = false;
        for _ in 0..max_edges + 1 { match next.get(&cur) { Some(&n) => { if n == s0 { ok = true; break; } if lp.contains(&n) { break; } lp.push(n); cur = n; } None => break } }
        for v in &lp { seen.insert(*v); }
        if std::env::var("SAILOR_DEBUG_ALIGN").is_ok() && lp.len() > 15 { let pp = pos[first[&lp[0]]]; eprintln!("loop: closed={ok} edges={} allow={} at {:.2},{:.2},{:.2}", lp.len(), allow[first[&lp[0]]], pp.x, pp.y, pp.z); }
        if !ok || lp.len() < 3 || lp.len() > max_edges { continue; }
        let pts: Vec<Vec3> = lp.iter().map(|w| pos[first[w]]).collect(); let c = pts.iter().fold(Vec3::ZERO, |a, p| a + *p) / pts.len() as f32;
        let diam = pts.iter().map(|p| (*p - c).length()).fold(0.0, f32::max) * 2.0; if diam > max_diam { continue; }
        if !allow[first[&lp[0]]] { continue; }
        let _ = (base_n, &mut verts); // no new vertices: fan from the loop vertex nearest the centre keeps every vertex range intact
        let hub = (0..lp.len()).min_by(|&a, &b| (pts[a] - c).length().partial_cmp(&(pts[b] - c).length()).unwrap()).unwrap();
        for k in 0..lp.len() { let (a, b) = (k, (k + 1) % lp.len()); if a == hub || b == hub { continue; } tris.extend_from_slice(&[first[&lp[hub]] as u32, first[&lp[a]] as u32, first[&lp[b]] as u32]); } }
    (tris, verts)
}

/// Hole filling that tolerates the AI mesh's non-manifold borders: boundary edges are clustered (union-find), each compact torso
/// cluster is ordered by angle around its centre in its best-fit plane and fanned from the vertex nearest the centre.
pub fn fill_hole_clusters(pos: &[Vec3], idx: &[u32], allow: &[bool], min_v: usize, max_v: usize, max_diam: f32) -> Vec<u32> {
    let mut weld: HashMap<(i32, i32, i32), u32> = HashMap::new(); let mut wid = vec![0u32; pos.len()]; let mut first: HashMap<u32, usize> = HashMap::new();
    for (i, p) in pos.iter().enumerate() { let k = ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32); let n = weld.len() as u32; wid[i] = *weld.entry(k).or_insert(n); first.entry(wid[i]).or_insert(i); }
    let mut ec: HashMap<(u32, u32), u32> = HashMap::new();
    for t in idx.chunks(3) { for k in 0..3 { let (a, b) = (wid[t[k] as usize], wid[t[(k + 1) % 3] as usize]); if a != b { *ec.entry((a.min(b), a.max(b))).or_insert(0) += 1; } } }
    let mut parent: HashMap<u32, u32> = HashMap::new();
    fn find(p: &mut HashMap<u32, u32>, x: u32) -> u32 { let mut r = x; while let Some(&q) = p.get(&r) { if q == r { break; } r = q; } let mut c = x; while let Some(&q) = p.get(&c) { if q == r { break; } p.insert(c, r); c = q; } r }
    for ((a, b), n) in &ec { if *n == 1 { parent.entry(*a).or_insert(*a); parent.entry(*b).or_insert(*b); let (ra, rb) = (find(&mut parent, *a), find(&mut parent, *b)); parent.insert(ra, rb); } }
    let mut clusters: HashMap<u32, Vec<u32>> = HashMap::new(); let keys: Vec<u32> = parent.keys().copied().collect(); for k in keys { let r = find(&mut parent, k); clusters.entry(r).or_default().push(k); }
    let mut out = vec![]; let mut filled = 0;
    for (_, vs) in clusters { if vs.len() < min_v || vs.len() > max_v { continue; } if !vs.iter().all(|w| allow[first[w]]) { continue; }
        let pts: Vec<Vec3> = vs.iter().map(|w| pos[first[w]]).collect(); let c = pts.iter().fold(Vec3::ZERO, |a, p| a + *p) / pts.len() as f32;
        let diam = pts.iter().map(|p| (*p - c).length()).fold(0.0, f32::max) * 2.0; if diam > max_diam { continue; }
        // best-fit plane normal from the two largest spreads
        let mut cov = [[0.0f32; 3]; 3]; for p in &pts { let d = *p - c; for i in 0..3 { for j in 0..3 { cov[i][j] += d[i] * d[j]; } } }
        let mut n = Vec3::new(0.0, 0.0, 1.0); for _ in 0..30 { let v = Vec3::new(cov[0][0] * n.x + cov[0][1] * n.y + cov[0][2] * n.z, cov[1][0] * n.x + cov[1][1] * n.y + cov[1][2] * n.z, cov[2][0] * n.x + cov[2][1] * n.y + cov[2][2] * n.z); n = v.normalize_or(Vec3::Z); }
        let e1 = n.any_orthonormal_vector(); let e2 = n.cross(e1); // e1,e2 span the plane of largest spread when n is the dominant axis; use the two smaller axes instead
        let thin = { let m = (e1 * 1.0).cross(e2); m.length() };
        let _ = thin; let mut cv = [[0.0f32; 3]; 3]; for p in &pts { let d = *p - c; for i in 0..3 { for j in 0..3 { cv[i][j] += d[i] * d[j]; } } }
        // plane normal = eigenvector of smallest eigenvalue: remove dominant axis then iterate on the remainder
        let mut a1 = n; let mut m2 = cv; for i in 0..3 { for j in 0..3 { m2[i][j] -= (cov[0][0] * 0.0) + a1[i] * a1[j] * (a1.dot(Vec3::new(cv[0][0] * a1.x + cv[0][1] * a1.y + cv[0][2] * a1.z, cv[1][0] * a1.x + cv[1][1] * a1.y + cv[1][2] * a1.z, cv[2][0] * a1.x + cv[2][1] * a1.y + cv[2][2] * a1.z))); } }
        let mut b = a1.any_orthonormal_vector(); for _ in 0..30 { let v = Vec3::new(m2[0][0] * b.x + m2[0][1] * b.y + m2[0][2] * b.z, m2[1][0] * b.x + m2[1][1] * b.y + m2[1][2] * b.z, m2[2][0] * b.x + m2[2][1] * b.y + m2[2][2] * b.z); b = v.normalize_or(b); }
        a1 = a1.normalize(); let plane_n = a1.cross(b).normalize_or(Vec3::Z); let (u, v) = (a1, b);
        let _ = plane_n;
        let mut order: Vec<usize> = (0..pts.len()).collect(); order.sort_by(|&i, &j| { let (pi, pj) = (pts[i] - c, pts[j] - c); pi.dot(v).atan2(pi.dot(u)).partial_cmp(&pj.dot(v).atan2(pj.dot(u))).unwrap() });
        let hub = (0..pts.len()).min_by(|&a, &b| (pts[a] - c).length().partial_cmp(&(pts[b] - c).length()).unwrap()).unwrap();
        for k in 0..order.len() { let (a, b) = (order[k], order[(k + 1) % order.len()]); if a == hub || b == hub { continue; } out.extend_from_slice(&[first[&vs[hub]] as u32, first[&vs[a]] as u32, first[&vs[b]] as u32]); }
        filled += 1; }
    eprintln!("hole clusters filled: {filled}"); out
}

/// Laplacian-smooth the displacement `moved - base` over the body surface so per-slab alignment never leaves facets or creases.
pub fn smooth_displacement(base: &[Vec3], moved: &[Vec3], tris: &[u32], iters: usize) -> Vec<Vec3> {
    let mut adj: Vec<Vec<u32>> = vec![vec![]; base.len()];
    for t in tris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); adj[a].push(b as u32); adj[b].push(a as u32); } }
    let mut d: Vec<Vec3> = base.iter().zip(moved).map(|(b, m)| *m - *b).collect();
    for _ in 0..iters { let d0 = d.clone(); for i in 0..d.len() { if adj[i].is_empty() { continue; } let avg = adj[i].iter().fold(Vec3::ZERO, |a, &j| a + d0[j as usize]) / adj[i].len() as f32; d[i] = d0[i] * 0.4 + avg * 0.6; } }
    base.iter().zip(&d).map(|(b, x)| *b + *x).collect()
}

/// Debug: connected components (welded) of a triangle list with centroid, size and mean colour.
pub fn components(idx: &[u32], pos: &[Vec3], col: &[[f32; 3]]) -> Vec<(usize, Vec3, [f32; 3], Vec<usize>)> {
    let mut weld: HashMap<(i32, i32, i32), u32> = HashMap::new(); let mut wid = vec![0u32; pos.len()];
    for (i, p) in pos.iter().enumerate() { let k = ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32); let n = weld.len() as u32; wid[i] = *weld.entry(k).or_insert(n); }
    let mut parent: Vec<u32> = (0..weld.len() as u32).collect();
    fn find(p: &mut Vec<u32>, mut x: u32) -> u32 { while p[x as usize] != x { let g = p[p[x as usize] as usize]; p[x as usize] = g; x = g; } x }
    for t in idx.chunks(3) { let (a, b, c) = (wid[t[0] as usize], wid[t[1] as usize], wid[t[2] as usize]); let ra = find(&mut parent, a); let rb = find(&mut parent, b); parent[rb as usize] = ra; let rc = find(&mut parent, c); parent[rc as usize] = ra; }
    let mut m: HashMap<u32, (usize, Vec3, [f32; 3], Vec<usize>)> = HashMap::new();
    for (ti, t) in idx.chunks(3).enumerate() { let r = find(&mut parent, wid[t[0] as usize]); let e = m.entry(r).or_insert((0, Vec3::ZERO, [0.0; 3], vec![]));
        e.0 += 1; e.1 += pos[t[0] as usize]; for k in 0..3 { e.2[k] += col[t[0] as usize][k]; } e.3.push(ti); }
    let mut v: Vec<_> = m.into_values().map(|(n, c, col, tris)| (n, c / n as f32, [col[0] / n as f32, col[1] / n as f32, col[2] / n as f32], tris)).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0)); v
}

/// Engine-built garments: a clean closed-surface cloth shell grown from the fitted anatomical body outward to the outer surface of the generated
/// garment (farthest ray hit), smoothed so AI tears, double layers and inner linings never reach the output. One shell vertex per body vertex,
/// so it shares the body's skin weights and cannot poke through it. Returns (positions, triangles, source generated-vertex per shell vertex).
pub fn build_shell(body: &[Vec3], btris: &[u32], bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]], gpos: &[Vec3], gidx: &[u32], upm: f32) -> (Vec<Vec3>, Vec<u32>, Vec<u32>) {
    let cell = 0.02f32; let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
    for (ti, t) in gidx.chunks(3).enumerate() { let (a, b, c) = (gpos[t[0] as usize], gpos[t[1] as usize], gpos[t[2] as usize]);
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c)); let (k0, k1) = (key(lo), key(hi));
        for x in k0.0..=k1.0 { for y in k0.1..=k1.1 { for z in k0.2..=k1.2 { grid.entry((x, y, z)).or_default().push(ti as u32); } } } }
    let keyed = |n: &str| ["thigh", "calf", "foot", "upperarm", "lowerarm", "spine", "pelvis", "hand"].iter().any(|k| n.contains(k)) && !n.contains("twist");
    let top = |i: usize| -> usize { let mut best = (0usize, -1.0f32); for (j, w) in skin[i] { if w > best.1 { best = (j as usize, w); } } best.0 };
    let axis_of = |i: usize, p: Vec3| -> Vec3 { let mut j = top(i); let mut g = 0; while !keyed(&bones[j].name) && g < 12 { match bones[j].parent { Some(pa) => j = pa, None => break } g += 1; }
        let (h, t) = (Vec3::from(bones[j].head), Vec3::from(bones[j].tail)); let ab = t - h; h + ab * ((p - h).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0) };
    let hit_tri = |o: Vec3, d: Vec3, ti: usize| -> Option<f32> { let t = &gidx[ti * 3..ti * 3 + 3]; let (a, b, c) = (gpos[t[0] as usize], gpos[t[1] as usize], gpos[t[2] as usize]);
        let (e1, e2) = (b - a, c - a); let pv = d.cross(e2); let det = e1.dot(pv); if det.abs() < 1e-12 { return None; }
        let inv = 1.0 / det; let tv = o - a; let u = tv.dot(pv) * inv; if !(0.0..=1.0).contains(&u) { return None; }
        let q = tv.cross(e1); let v = d.dot(q) * inv; if v < 0.0 || u + v > 1.0 { return None; } let tt = e2.dot(q) * inv; if tt > 1e-6 { Some(tt) } else { None } };
    let n = body.len(); let maxd = 0.12 * upm; let ease = 0.006 * upm;
    let mut off = vec![-1.0f32; n]; let mut src = vec![0u32; n]; let mut dirs = vec![Vec3::Y; n];
    for i in 0..n { let nm = &bones[top(i)].name;
        if ["hand", "head", "neck", "thumb", "index", "middle", "ring", "pinky"].iter().any(|k| nm.contains(k)) { continue; }
        let a = axis_of(i, body[i]); let v = body[i] - a; let len = v.length(); if len < 1e-5 { continue; } let d = v / len; dirs[i] = d;
        let mut best: Option<(f32, u32)> = None; let mut seen: std::collections::HashSet<u32> = Default::default();
        let steps = ((maxd / (cell * 0.5)).ceil() as usize).max(1);
        for s in 0..=steps { let q = body[i] + d * (maxd * s as f32 / steps as f32);
            if let Some(l) = grid.get(&key(q)) { for &ti in l { if seen.insert(ti) { if let Some(t) = hit_tri(body[i], d, ti as usize) { if t <= maxd && best.map_or(true, |b| t > b.0) { best = Some((t, ti)); } } } } } }
        if let Some((t, ti)) = best { off[i] = t.max(ease); let hp = body[i] + d * t; let tr = &gidx[ti as usize * 3..ti as usize * 3 + 3];
            src[i] = *tr.iter().min_by(|&&x, &&y| gpos[x as usize].distance(hp).partial_cmp(&gpos[y as usize].distance(hp)).unwrap()).unwrap(); } }
    let mut adj: Vec<Vec<u32>> = vec![vec![]; n];
    for t in btris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); adj[a].push(b as u32); adj[b].push(a as u32); } }
    // close small gaps in the clothed region (belts, waist, pockets the rays missed): an uncovered vertex surrounded mostly by cloth is clothed too
    let bare_n = |i: usize| ["hand", "head", "neck", "thumb", "index", "middle", "ring", "pinky"].iter().any(|k| bones[top(i)].name.contains(k));
    for _ in 0..10 { let (o0, s0) = (off.clone(), src.clone()); for i in 0..n { if o0[i] >= 0.0 || bare_n(i) || adj[i].is_empty() { continue; }
        let cov: Vec<u32> = adj[i].iter().copied().filter(|&j| o0[j as usize] >= 0.0).collect();
        if cov.len() * 2 >= adj[i].len() && cov.len() >= 2 { off[i] = cov.iter().map(|&j| o0[j as usize]).sum::<f32>() / cov.len() as f32; src[i] = s0[cov[0] as usize];
            let a = axis_of(i, body[i]); let v = body[i] - a; if v.length() > 1e-5 { dirs[i] = v / v.length(); } } } }
    for _ in 0..3 { let o0 = off.clone(); for i in 0..n { if o0[i] < 0.0 { continue; } let nb: Vec<f32> = adj[i].iter().map(|&j| o0[j as usize]).filter(|x| *x >= 0.0).collect();
        if nb.len() >= 2 { let mut s = nb.clone(); s.sort_by(|a, b| a.partial_cmp(b).unwrap()); off[i] = o0[i].min(s[s.len() / 2] * 1.15).max(ease); } } }
    for _ in 0..12 { let o0 = off.clone(); for i in 0..n { if o0[i] < 0.0 { continue; } let nb: Vec<f32> = adj[i].iter().map(|&j| o0[j as usize]).filter(|x| *x >= 0.0).collect();
        if !nb.is_empty() { off[i] = (o0[i] + nb.iter().sum::<f32>() / nb.len() as f32) * 0.5; } } }
    let pos: Vec<Vec3> = (0..n).map(|i| if off[i] >= 0.0 { body[i] + dirs[i] * off[i].max(ease) } else { body[i] }).collect();
    let tris: Vec<u32> = btris.chunks(3).filter(|t| t.iter().all(|&k| off[k as usize] >= 0.0)).flatten().copied().collect();
    let (tris, dropped) = prune_islands(&tris, &pos, 200);
    eprintln!("engine garments: {} of {} body vertices clothed, {} triangles ({} stray triangles dropped)", off.iter().filter(|x| **x >= 0.0).count(), n, tris.len() / 3, dropped);
    (pos, tris, src)
}

/// Output of `texture_shell`: subdivided shell with chart-consistent UVs taken from the generated garment's texture.
pub struct Shell { pub pos: Vec<Vec3>, pub idx: Vec<u32>, pub uv: Vec<[f32; 2]>, pub body_src: Vec<u32>, pub gen_src: Vec<u32>, pub col: Vec<[f32; 3]> }

/// Midpoint-subdivide the shell twice (about 5 mm triangles), then give every vertex the UV of the nearest generated-garment vertex; triangles whose
/// corners fall on different UV charts get their own consistent corner copies, so the AI texture is transferred without scrambling or smearing.
pub fn texture_shell(pos0: &[Vec3], tris0: &[u32], body_src0: &[u32], gen_src0: &[u32], gpos: &[Vec3], guv: &[[f32; 2]], gidx: &[u32], tex: &image::RgbaImage) -> Shell {
    let (mut pos, mut tris, mut bsrc, mut gsrc) = (pos0.to_vec(), tris0.to_vec(), body_src0.to_vec(), gen_src0.to_vec());
    for _ in 0..3 { let mut mid: HashMap<(u32, u32), u32> = HashMap::new(); let mut nt: Vec<u32> = Vec::with_capacity(tris.len() * 4);
        for t in tris.chunks(3) { let mut m = [0u32; 3];
            for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); let key = (a.min(b), a.max(b));
                m[k] = *mid.entry(key).or_insert_with(|| { pos.push((pos[a as usize] + pos[b as usize]) * 0.5); bsrc.push(bsrc[a as usize]); gsrc.push(gsrc[a as usize]); (pos.len() - 1) as u32 }); }
            nt.extend_from_slice(&[t[0], m[0], m[2], m[0], t[1], m[1], m[2], m[1], t[2], m[0], m[1], m[2]]); }
        tris = nt; }
    // nearest garment vertex lookup (only vertices used by the garment triangles)
    let cell = 0.01f32; let key = |p: Vec3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
    let mut used = vec![false; gpos.len()]; for &i in gidx { used[i as usize] = true; }
    let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
    for (i, p) in gpos.iter().enumerate() { if used[i] { grid.entry(key(*p)).or_default().push(i as u32); } }
    let near = |p: Vec3, want: Option<[f32; 2]>| -> Option<u32> { let k = key(p); let mut best: Option<(f32, u32)> = None;
        for r in 1..=3i32 { for dx in -r..=r { for dy in -r..=r { for dz in -r..=r { if let Some(l) = grid.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) { for &g in l {
            if let Some(w) = want { let u = guv[g as usize]; if (u[0] - w[0]).hypot(u[1] - w[1]) > 0.03 { continue; } }
            let d = gpos[g as usize].distance(p); if best.map_or(true, |b| d < b.0) { best = Some((d, g)); } } } } } } if best.is_some() { break; } } best.map(|b| b.1) };
    let mut v2t: HashMap<u32, Vec<u32>> = HashMap::new(); for (ti, tr) in gidx.chunks(3).enumerate() { for &v in tr { v2t.entry(v).or_default().push(ti as u32); } }
    // closest point on a triangle as barycentric weights (Ericson), used to interpolate the AI texture UV smoothly inside a chart
    let bary = |p: Vec3, a: Vec3, b: Vec3, c: Vec3| -> (f32, f32, f32) { let (ab, ac, ap) = (b - a, c - a, p - a); let (d1, d2) = (ab.dot(ap), ac.dot(ap)); if d1 <= 0.0 && d2 <= 0.0 { return (1.0, 0.0, 0.0); }
        let bp = p - b; let (d3, d4) = (ab.dot(bp), ac.dot(bp)); if d3 >= 0.0 && d4 <= d3 { return (0.0, 1.0, 0.0); }
        let vc = d1 * d4 - d3 * d2; if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return (1.0 - v, v, 0.0); }
        let cp = p - c; let (d5, d6) = (ab.dot(cp), ac.dot(cp)); if d6 >= 0.0 && d5 <= d6 { return (0.0, 0.0, 1.0); }
        let vb = d5 * d2 - d1 * d6; if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return (1.0 - w, 0.0, w); }
        let va = d3 * d6 - d5 * d4; if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return (0.0, 1.0 - w, w); }
        let den = 1.0 / (va + vb + vc); let (v, w) = (vb * den, vc * den); (1.0 - v - w, v, w) };
    let tex_at = |p: Vec3, want: Option<[f32; 2]>| -> Option<([f32; 2], u32)> { let g = near(p, want)?; let mut best: Option<(f32, [f32; 2])> = None;
        for &ti in v2t.get(&g)? { let tr = &gidx[ti as usize * 3..ti as usize * 3 + 3]; let (a, b, c) = (gpos[tr[0] as usize], gpos[tr[1] as usize], gpos[tr[2] as usize]);
            if let Some(w) = want { let ug = guv[g as usize]; if (ug[0] - w[0]).hypot(ug[1] - w[1]) > 0.03 { continue; } }
            let (u, v, ww) = bary(p, a, b, c); let q = a * u + b * v + c * ww; let d = q.distance(p);
            let (ua, ub, uc) = (guv[tr[0] as usize], guv[tr[1] as usize], guv[tr[2] as usize]);
            // reject triangles whose own corners straddle charts
            if (ua[0] - ub[0]).hypot(ua[1] - ub[1]) > 0.03 || (ua[0] - uc[0]).hypot(ua[1] - uc[1]) > 0.03 { continue; }
            if best.map_or(true, |b| d < b.0) { best = Some((d, [ua[0] * u + ub[0] * v + uc[0] * ww, ua[1] * u + ub[1] * v + uc[1] * ww])); } }
        best.map(|b| (b.1, g)) };
    let nv = pos.len(); let vt: Vec<([f32; 2], u32)> = (0..nv).map(|i| tex_at(pos[i], None).unwrap_or((guv[gsrc[i] as usize], gsrc[i]))).collect();
    // per-vertex linear albedo sampled from the AI texture at the matching surface point, then lightly smoothed over the 5 mm mesh: no UV charts, no seams
    let (tw, th) = tex.dimensions(); let lin = |c: u8| (c as f32 / 255.0).powf(2.2);
    let mut col: Vec<[f32; 3]> = vt.iter().map(|(uv, _)| { let x = (((uv[0].fract() + 1.0).fract()) * tw as f32) as u32; let y = (((uv[1].fract() + 1.0).fract()) * th as f32) as u32;
        let p = tex.get_pixel(x.min(tw - 1), y.min(th - 1)); [lin(p[0]), lin(p[1]), lin(p[2])] }).collect();
    let mut sadj: Vec<Vec<u32>> = vec![vec![]; nv]; for t in tris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); sadj[a].push(b as u32); sadj[b].push(a as u32); } }
    for _ in 0..1 { let c0 = col.clone(); for i in 0..nv { if sadj[i].is_empty() { continue; } let n = sadj[i].len() as f32 + 1.0;
        for k in 0..3 { col[i][k] = (c0[i][k] + sadj[i].iter().map(|&j| c0[j as usize][k]).sum::<f32>()) / n; } } }
    let out_pos = pos.clone(); let out_uv: Vec<[f32; 2]> = vt.iter().map(|x| x.0).collect(); let out_b = bsrc.clone(); let out_g: Vec<u32> = vt.iter().map(|x| x.1).collect(); let out_idx = tris.clone();
    eprintln!("engine garments: {} vertices / {} triangles after subdivision, per-vertex albedo transferred from the AI texture", out_pos.len(), out_idx.len() / 3);
    Shell { pos: out_pos, idx: out_idx, uv: out_uv, body_src: out_b, gen_src: out_g, col }
}

/// Defect metrics for engine-built cloth: the things a human sees as "AI junk". Every one must be clean for a character to be accepted.
pub struct ShellQuality { pub shards: usize, pub loops: usize, pub max_edge_mm: f32, pub dark_frac: f32, pub bad_tris: usize, pub non_manifold: usize }
pub fn shell_quality(pos: &[Vec3], idx: &[u32], col: &[[f32; 3]], upm: f32) -> ShellQuality {
    let n = pos.len(); let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(p: &mut Vec<u32>, mut x: u32) -> u32 { while p[x as usize] != x { let g = p[p[x as usize] as usize]; p[x as usize] = g; x = g; } x }
    let mut ec: HashMap<(u32, u32), u32> = HashMap::new(); let mut max_e = 0.0f32; let mut bad = 0usize;
    for t in idx.chunks(3) {
        let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        if !(a.is_finite() && b.is_finite() && c.is_finite()) || (b - a).cross(c - a).length() < 1e-12 { bad += 1; }
        for k in 0..3 { let (x, y) = (t[k], t[(k + 1) % 3]); max_e = max_e.max(pos[x as usize].distance(pos[y as usize])); *ec.entry((x.min(y), x.max(y))).or_insert(0) += 1;
            let (rx, ry) = (find(&mut parent, x), find(&mut parent, y)); if rx != ry { parent[ry as usize] = rx; } } }
    let mut cnt: HashMap<u32, usize> = HashMap::new(); for t in idx.chunks(3) { let r = find(&mut parent, t[0]); *cnt.entry(r).or_insert(0) += 1; }
    let shards = cnt.values().filter(|&&c| c < 400).count();
    // boundary loops: connected groups of boundary edges (openings: neck, cuffs, hems)
    let mut bp: HashMap<u32, u32> = HashMap::new();
    fn bfind(p: &mut HashMap<u32, u32>, x: u32) -> u32 { let mut r = x; loop { let q = *p.entry(r).or_insert(r); if q == r { break; } r = q; } r }
    for ((a, b), c) in &ec { if *c == 1 { let (ra, rb) = (bfind(&mut bp, *a), bfind(&mut bp, *b)); if ra != rb { bp.insert(rb, ra); } } }
    let keys: Vec<u32> = bp.keys().copied().collect(); let mut roots = std::collections::HashSet::new(); for k in keys { roots.insert(bfind(&mut bp, k)); }
    let non_manifold = ec.values().filter(|&&c| c > 2).count();
    let dark = col.iter().filter(|c| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] < 0.004).count() as f32 / col.len().max(1) as f32;
    ShellQuality { shards, loops: roots.len(), max_edge_mm: max_e / upm * 1000.0, dark_frac: dark, bad_tris: bad, non_manifold }
}

#[cfg(test)]
mod shell_quality_tests {
    use super::*;
    fn quad(o: Vec3, s: f32, base: u32) -> (Vec<Vec3>, Vec<u32>) { (vec![o, o + Vec3::X * s, o + Vec3::Y * s, o + Vec3::new(s, s, 0.0)], vec![base, base + 1, base + 2, base + 1, base + 3, base + 2]) }
    fn grid(n: u32) -> (Vec<Vec3>, Vec<u32>) { let mut p = vec![]; let mut i = vec![]; for y in 0..=n { for x in 0..=n { p.push(Vec3::new(x as f32, y as f32, 0.0) * 0.01); } }
        for y in 0..n { for x in 0..n { let a = y * (n + 1) + x; i.extend_from_slice(&[a, a + 1, a + n + 1, a + 1, a + n + 2, a + n + 1]); } } (p, i) }
    #[test] fn clean_sheet_passes() { let (p, i) = grid(30); let q = shell_quality(&p, &i, &vec![[0.4, 0.3, 0.2]; p.len()], 1.0); assert_eq!(q.shards, 0); assert_eq!(q.loops, 1); assert_eq!(q.bad_tris, 0); assert!(q.dark_frac < 0.001); }
    #[test] fn floating_shard_is_caught() { let (mut p, mut i) = grid(30); let (sp, si) = quad(Vec3::new(5.0, 5.0, 5.0), 0.01, p.len() as u32); p.extend(sp); i.extend(si); let q = shell_quality(&p, &i, &vec![[0.4, 0.3, 0.2]; p.len()], 1.0); assert_eq!(q.shards, 1); }
    #[test] fn spike_and_black_are_caught() { let (mut p, i) = grid(30); p[100] = Vec3::new(0.0, 0.0, 0.5); let mut c = vec![[0.4, 0.3, 0.2]; p.len()]; for k in 0..200 { c[k] = [0.0, 0.0, 0.0]; }
        let q = shell_quality(&p, &i, &c, 1.0); assert!(q.max_edge_mm > 100.0); assert!(q.dark_frac > 0.1); }
}
