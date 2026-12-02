//! Dressing: turns a forged canonical body into a renderable character by adding the face layer (eyes with
//! lids and lashes, brows, nose, lips, ears), strand hair, clothing shells, and creature features (muzzles,
//! horns, wing membranes, spikes, manes, tails). Every piece is generated from the BodyPlan and landmarks;
//! no external meshes are used.
use super::noise::*;
use super::scene::*;
use super::style::StyleProfile;
use crate::forge::assemble::Forged;
use crate::forge::spec::Archetype;
use glam::{Mat3, Vec2, Vec3};

fn v3(a: [f32; 3]) -> Vec3 { Vec3::from(a) }
fn frame(right: Vec3, up: Vec3) -> Mat3 { let r = right.normalize(); let u = (up - r * up.dot(r)).normalize(); Mat3::from_cols(r, u, r.cross(u)) }
fn lin(r: u8, g: u8, b: u8) -> [f32; 3] { [(r as f32 / 255.0).powf(2.2), (g as f32 / 255.0).powf(2.2), (b as f32 / 255.0).powf(2.2)] }

pub fn palette_for(f: &Forged) -> Palette {
    let p = f.spec.prompt.to_lowercase();
    let has = |k: &[&str]| k.iter().any(|w| p.contains(w));
    let hair = if has(&["blonde", "blond"]) { lin(226, 178, 84) } else if has(&["red hair", "redhead", "ginger"]) { lin(176, 62, 28) } else if has(&["white hair", "silver"]) { lin(228, 228, 236) }
        else if has(&["pink hair"]) { lin(236, 110, 170) } else if has(&["blue hair"]) { lin(60, 110, 220) } else if has(&["brunette", "brown hair"]) { lin(92, 56, 34) } else { lin(34, 24, 20) };
    let iris = if has(&["green eye"]) { lin(70, 150, 90) } else if has(&["brown eye"]) { lin(104, 62, 30) } else if has(&["blue eye", "blonde", "big expressive eyes"]) { lin(70, 130, 220) } else { lin(88, 62, 40) };
    let skin = if has(&["dark skin", "ebony"]) { lin(110, 70, 50) } else if has(&["tan"]) { lin(205, 150, 112) } else { lin(240, 190, 160) };
    let (body, belly, accent) = match f.spec.archetype {
        Archetype::Quadruped => (lin(122, 74, 44), lin(150, 102, 70), lin(30, 22, 20)),
        Archetype::WingedCreature => (lin(176, 44, 36), lin(240, 190, 96), lin(60, 24, 24)),
        Archetype::Serpentine => (lin(60, 128, 74), lin(226, 214, 140), lin(30, 70, 40)),
        Archetype::RobotMech => (lin(150, 160, 175), lin(80, 88, 102), lin(255, 150, 40)),
        _ => (skin, skin, skin),
    };
    let cloth = if f.spec.archetype == Archetype::RealisticHuman { (lin(46, 66, 104), lin(34, 36, 42)) } else { (lin(232, 84, 120), lin(60, 72, 130)) };
    Palette { skin, skin_deep: [skin[0] * 0.72, skin[1] * 0.38, skin[2] * 0.32], hair, hair_tip: [hair[0] * 1.25 + 0.01, hair[1] * 1.2 + 0.01, hair[2] * 1.1 + 0.005], cloth_a: cloth.0, cloth_b: cloth.1, trim: lin(250, 240, 220),
        iris, lip: if f.spec.archetype == Archetype::RealisticHuman { lin(170, 92, 90) } else { lin(214, 90, 104) }, body, belly, accent, glow: lin(80, 230, 255) }
}

fn collide(f: &Forged, p: Vec3, margin: f32) -> Vec3 {
    let mut q = p;
    for s in &f.plan.segments {
        let (a, b) = (v3(s.a), v3(s.b)); let ab = b - a; let t = ((q - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
        let c = a + ab * t; let r = (s.r0 + (s.r1 - s.r0) * t) * margin; let d = q - c; let l = d.length();
        if l < r && l > 1e-6 { q = c + d / l * r; }
    }
    q
}

struct Strands<'a> { f: &'a Forged, sc: &'a mut Scene }
impl<'a> Strands<'a> {
    /// A lock of hair: one combed guide (gravity + body collision) with `kids` clumped, slightly curling strands around it.
    #[allow(clippy::too_many_arguments)]
    fn lock(&mut self, root: Vec3, dir0: Vec3, len: f32, steps: usize, kids: usize, clump: f32, curl: f32, w: f32, seed: f32, mat: u8, side: Vec3, collide_body: bool) {
        let mut g = vec![root]; let mut d = dir0.normalize(); let step = len / steps as f32; let mut p = root;
        for i in 0..steps { let t = i as f32 / steps as f32; d = (d + Vec3::NEG_Y * (0.22 + 0.55 * t)).normalize(); p += d * step; if collide_body { p = collide(self.f, p, 1.04); } g.push(p); }
        let mut frames = vec![]; let mut a = (g[1] - g[0]).normalize().any_orthonormal_vector();
        for i in 0..g.len() { let tg = (g[(i + 1).min(g.len() - 1)] - g[i.saturating_sub(1)]).normalize_or_zero(); a = (a - tg * a.dot(tg)).normalize_or_zero(); if a.length() < 0.5 { a = tg.any_orthonormal_vector(); } frames.push((a, tg.cross(a))); }
        for k in 0..kids {
            let h1 = hash_u((seed * 1000.0) as u64 * 31 + k as u64 * 7 + 1); let h2 = hash_u((seed * 1000.0) as u64 * 17 + k as u64 * 13 + 5);
            let ang = h1 * std::f32::consts::TAU; let rad = h2.sqrt() * clump;
            let pts: Vec<Vec3> = g.iter().enumerate().map(|(i, gp)| { let t = i as f32 / steps as f32; let (a, b) = frames[i];
                let wob = curl * (t * 8.0 + seed + k as f32 * 0.7).sin(); let r = rad * (0.25 + 0.75 * smooth(0.0, 0.3, t)) * (1.0 - 0.45 * t);
                let q = *gp + (a * (ang + wob).cos() + b * (ang + wob).sin()) * r; if collide_body { collide(self.f, q, 1.02) } else { q } }).collect();
            self.sc.ribbon(&pts, side, w, w * 0.4, mat, 0, seed * 7.0 + k as f32);
        }
    }
}

/// Closed garment: smooth union of selected segments inflated by `offset`, cut by half-spaces, meshed at `cell` resolution.
fn garment(f: &Forged, sel: &dyn Fn(&crate::forge::plan::Segment) -> bool, offset: f32, planes: &[(Vec3, f32)], cell: f32, fold: &dyn Fn(Vec3, Vec3) -> f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<u32>) {
    let segs: Vec<&crate::forge::plan::Segment> = f.plan.segments.iter().filter(|s| sel(s)).collect();
    if segs.is_empty() { return (vec![], vec![], vec![]); }
    let blend = f.plan.blend;
    let sd = |p: Vec3| -> f32 { let mut d = f32::INFINITY;
        for s in &segs { let di = crate::forge::sdf::segment_distance(p, s) - offset; d = if d.is_infinite() { di } else { let k = blend.max(1e-4); let hh = (k - (d - di).abs()).max(0.0) / k; d.min(di) - hh * hh * k * 0.25 }; }
        for (n, d0) in planes { d = d.max(-(n.dot(p) + d0)); } d };
    let mut lo = Vec3::splat(1e9); let mut hi = Vec3::splat(-1e9);
    for s in &segs { let r = s.r0.max(s.r1) + offset + blend; for q in [v3(s.a), v3(s.b)] { lo = lo.min(q - Vec3::splat(r)); hi = hi.max(q + Vec3::splat(r)); } }
    let cells = ((hi - lo).max_element() / cell).ceil() as u32;
    let g = crate::forge::mesher::Grid::sample(lo, hi, cells, &sd);
    let m = crate::forge::mesher::polygonize(&g);
    let pos: Vec<Vec3> = m.positions.iter().map(|a| v3(*a)).collect();
    let nrm: Vec<Vec3> = pos.iter().map(|q| crate::forge::mesher::gradient(&sd, *q, g.h * 0.6)).collect();
    let pos2: Vec<Vec3> = pos.iter().zip(nrm.iter()).map(|(p, n)| *p + *n * fold(*p, *n)).collect();
    (pos2, nrm, m.indices)
}

pub fn dress(f: &Forged, style: &StyleProfile) -> Scene {
    let mut sc = Scene::default();
    let m = f.bundle.mesh.as_ref().expect("production mesh");
    let pal = palette_for(f);
    let arch = f.spec.archetype;
    let h = f.spec.height_m;
    // ---- body ----
    for (i, p) in m.positions.iter().enumerate() {
        let n = v3(m.normals[i]).normalize_or_zero(); let t = n.any_orthonormal_vector();
        sc.push_vert(v3(*p), n, t, Vec2::ZERO);
    }
    let head_seg = f.plan.head.map(|i| &f.plan.segments[i]);
    let (hc, hr) = head_seg.map(|s| (v3(s.a), s.r0)).unwrap_or((Vec3::ZERO, 0.1));
    sc.head_c = hc; sc.head_r = hr; sc.height = h;
    let humanoid = matches!(arch, Archetype::StylizedHumanoid | Archetype::RealisticHuman);
    for (ti, t) in m.indices.chunks(3).enumerate() {
        let seg = m.triangle_parts[ti] as usize; let part = f.plan.segments.get(seg).map(|s| s.part.as_str()).unwrap_or("torso");
        let cen = (sc.pos[t[0] as usize] + sc.pos[t[1] as usize] + sc.pos[t[2] as usize]) / 3.0;
        let mut mt = match arch {
            Archetype::StylizedHumanoid | Archetype::RealisticHuman => mat::SKIN,
            Archetype::Quadruped => if part == "foot" { mat::HOOF } else { mat::COAT },
            Archetype::WingedCreature => if part == "foot" { mat::HORN } else { mat::SCALE },
            Archetype::Serpentine => mat::SCALE,
            Archetype::RobotMech => mat::METAL,
        };
        let _ = cen; if humanoid && part == "head" { continue; }
        let _ = &mut mt; sc.push_tri(t[0], t[1], t[2], mt, seg as u16, false);
    }
    let body_tris = sc.idx.len();
    // ---- face frame ----
    let fwd = Vec3::NEG_Z; let up = Vec3::Y; let right_w = Vec3::X; // character-left is +X
    let lm: Vec<Vec3> = f.bundle.point_clouds.iter().find(|c| c.name == "face_bed").map(|c| c.positions.iter().map(|p| v3(*p)).collect()).unwrap_or_default();
    let landmark = |idx: usize, dir: Vec3| -> Vec3 { lm.get(idx).copied().unwrap_or(hc + dir.normalize() * hr) };
    let hf = |u: f32, v: f32| -> Vec3 { // direction on head sphere: u = +left, v = +up
        (fwd + right_w * u + up * v).normalize() };
    let st = f.spec.stylization;
    let pupil_slit = matches!(arch, Archetype::WingedCreature | Archetype::Serpentine);
    let add_eye = |sc: &mut Scene, c: Vec3, r: f32, fw: Vec3, glow: bool, iris: [f32; 3], iris_r: f32, pupil: f32| {
        let fw = fw.normalize(); let rt = fw.cross(Vec3::Y).normalize(); let upv = rt.cross(fw).normalize();
        let id = sc.eyes.len() as u16;
        sc.eyes.push(Eye { c, r, fwd: fw, up: upv, iris, iris_r, pupil, slit: pupil_slit, glow });
        sc.ellipsoid(c, Vec3::splat(r), frame(rt, upv), mat::EYE, id, 32, 48);
    };
    let mut strand_budget = 0usize;
    if humanoid {
        let nk = f.plan.segments.iter().find(|s| s.name == "neck_0");
        let (na, nb_, nr) = nk.map(|s| (v3(s.a), v3(s.b), s.r0.max(s.r1))).unwrap_or((hc - Vec3::Y * hr * 1.6, hc - Vec3::Y * hr * 0.8, hr * 0.3));
        let fp = super::face::FaceParams { c: hc, r: hr, st, neck_a: na, neck_b: Vec3::new(nb_.x, nb_.y.max(hc.y - 0.55 * hr), nb_.z), neck_r: nr, smile: 0.15 + 0.6 * st, female: f.spec.prompt.to_lowercase().contains("girl") || f.spec.prompt.to_lowercase().contains("woman") };
        let hm = super::face::build(&fp);
        let base = sc.pos.len() as u32;
        for (i, p) in hm.positions.iter().enumerate() { let n = hm.normals[i]; sc.push_vert(*p, n, n.any_orthonormal_vector(), Vec2::new(hm.hair_w[i], 0.0)); }
        for t in hm.indices.chunks(3) {
            let cen = (hm.positions[t[0] as usize] + hm.positions[t[1] as usize] + hm.positions[t[2] as usize]) / 3.0; let l = (cen - hc) / hr; let (lx, ly, lz) = (l.x.abs(), l.y, -l.z);
            let yl = ly - super::face::mouth_y(lx, fp.smile);
            let mt = if lz > 0.55 && lx < 0.27 && yl < 0.075 && yl > -0.095 { if yl.abs() < 0.013 { mat::MOUTH } else { mat::LIP } } else { mat::SKIN };
            sc.push_tri(base + t[0], base + t[1], base + t[2], mt, 7777, false);
        }
        // eyes from the same local layout the sculpt used
        let (eloc, ere) = super::face::eye_local(st); let er = ere * hr;
        for (k, sgn) in [1.0f32, -1.0].iter().enumerate() {
            let c = hc + Vec3::new(sgn * eloc.x * hr, eloc.y * hr, -eloc.z * hr);
            let fw = Vec3::new(-sgn * 0.07, 0.0, -1.0).normalize();
            add_eye(&mut sc, c, er, fw, false, pal.iris, 0.5 + 0.2 * st, 0.38);
            let rt = fw.cross(Vec3::Y).normalize(); let upv = rt.cross(fw).normalize(); let fr = frame(rt, upv);
            let up_a = 0.98 - 0.22 * st; let lo_a = 0.6;
            sc.ellipsoid_patch(c, Vec3::splat(er * 1.045), fr, mat::SKIN, 0, 14, 40, 0.0, up_a, true);
            sc.ellipsoid_patch(c, Vec3::splat(er * 1.04), fr, mat::SKIN, 0, 10, 40, std::f32::consts::PI - lo_a, std::f32::consts::PI, true);
            let lash: Vec<Vec3> = (0..=24).map(|i| { let ph = std::f32::consts::FRAC_PI_2 + (i as f32 / 24.0 - 0.5) * 2.5; let d = Vec3::new(up_a.sin() * ph.cos(), up_a.cos(), up_a.sin() * ph.sin()); c + fr * (d * er * 1.05) }).collect();
            sc.tube(&lash, &|t| er * (0.045 + 0.03 * (1.0 - (2.0 * t - 1.0).abs())), 8, mat::LASH, 0, true);
            if st > 0.4 || fp.female { for i in 0..9 { let t = i as f32 / 8.0; let ph = std::f32::consts::FRAC_PI_2 + (t - 0.5) * 2.3 + (-sgn) * 0.2; let d = Vec3::new(up_a.sin() * ph.cos(), up_a.cos(), up_a.sin() * ph.sin());
                let base = c + fr * (d * er * 1.05); let out = (fr * d).normalize(); let curl = (out + upv * 0.5 + fr.z_axis * 0.35).normalize();
                let pts = [base, base + curl * er * 0.2 + upv * er * 0.03, base + curl * er * 0.4 + upv * er * 0.12 + out * er * 0.05];
                sc.tube(&pts, &|t| er * 0.035 * (1.0 - t * 0.8), 5, mat::LASH, 0, false); } }
            // brows sit on the sculpted brow ridge
            let bpts: Vec<Vec3> = (0..=10).map(|i| { let s = i as f32 / 10.0; let lx = 0.12 + 0.52 * s; let ly = 0.46 + 0.06 * (1.0 - (2.0 * s - 1.0).powi(2)) - 0.09 * s + 0.03 * st;
                let w = hc + Vec3::new(sgn * lx * hr, ly * hr, -0.95 * hr); super::face::project(&fp, w) + (w - hc).normalize() * hr * 0.012 }).collect();
            sc.tube(&bpts, &|t| hr * (0.03 + 0.028 * (1.0 - (2.0 * t - 1.0).abs())) * (1.1 - 0.5 * t) * 0.8, 8, mat::HAIR, 0, true);
            let _ = k;
        }
        if st > 0.4 { for sgn in [1.0f32, -1.0] { sc.decals.push(Decal { kind: DecalKind::Blush, c: hc + Vec3::new(sgn * 0.6 * hr, -0.2 * hr, -0.72 * hr), r: hr * 0.22, color: lin(255, 120, 130), strength: 0.5 });
            for q in 0..8 { let a = q as f32 * 2.4; sc.decals.push(Decal { kind: DecalKind::Freckles, c: hc + Vec3::new(sgn * (0.26 + 0.08 * a.cos()) * hr, (-0.04 + 0.05 * a.sin()) * hr, -0.93 * hr), r: hr * 0.02, color: lin(170, 100, 70), strength: 0.5 }); } } }
        sc.head_params = Some(fp);
        // hair strands
        let roots: Vec<(Vec3, Vec3)> = { let mut v = vec![]; let n = 420; let ga = std::f32::consts::PI * (3.0 - 5f32.sqrt());
            for i in 0..n { let y = 1.0 - (i as f32 + 0.5) / n as f32 * 2.0; let rad = (1.0 - y * y).sqrt(); let th = ga * i as f32; let dir = Vec3::new(rad * th.cos(), y, rad * th.sin());
                let p = super::face::project(&fp, hc + dir * hr * 1.15); if super::face::hair_weight(&fp, p) < 0.92 { continue; } let gdir = (p - hc).normalize(); v.push((p, gdir)); } v };
        let long = f.spec.prompt.to_lowercase().contains("girl") || f.spec.prompt.to_lowercase().contains("long hair") || f.spec.prompt.to_lowercase().contains("woman");
        let hair_len = if long { hr * 3.6 } else { hr * 0.55 };
        let kids = if long { 64 } else { 30 };
        let mut bag = Strands { f, sc: &mut sc };
        for (ri, (rp, rn)) in roots.iter().enumerate() {
            let dr = (*rp - hc) / hr; let sgn = if dr.x >= 0.0 { 1.0 } else { -1.0 }; let front = dr.z < -0.15; let sd = ri as f32 * 1.37 + 0.5;
            let dir = (*rn * 0.3 + Vec3::NEG_Y * 0.5 + Vec3::new(sgn * if front { 0.95 } else { 0.1 }, 0.0, if front { -0.05 } else { 0.35 })).normalize();
            let len = hair_len * (if front { 0.32 } else { 1.0 }) * (0.85 + 0.3 * hash_u((sd * 17.0) as u64 + 2));
            let side = { let s = rn.cross(Vec3::Y); if s.length() < 0.25 { Vec3::X } else { s.normalize() } };
            if crate::envx::var("SAILOR_LOOK_NOHAIR").is_err() { bag.lock(*rp - *rn * hr * 0.03, dir, len, 11, kids, hr * 0.10, if long { 0.55 } else { 0.2 }, hr * 0.0075, sd, mat::HAIR, side, true); }
            strand_budget += kids;
        }
        // ---- clothing ----
        let cut_y = f.plan.segments.iter().find(|s| s.name == "neck_0").map(|s| s.a[1] - hr * 0.1).unwrap_or(h * 0.8);
        let src = bag.sc.clone();
        let hip_y = f.plan.segments.iter().find(|s| s.name == "spine_0").map(|s| s.a[1]).unwrap_or(h * 0.5);
        let seg_of = |p: Vec3| -> usize { let (mut best, mut bi) = (f32::MAX, 0usize);
            for (si, s) in f.plan.segments.iter().enumerate() { let (a, b) = (v3(s.a), v3(s.b)); let ab = b - a; let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0); let r = s.r0 + (s.r1 - s.r0) * t; let dd = (p - (a + ab * t)).length() - r; if dd < best { best = dd; bi = si; } } bi };
        let (mut shirt, mut sleeves, mut pants, mut shoes) = (vec![vec![]; 1], vec![vec![]; 2], vec![vec![]; 2], vec![]);
        for t in 0..body_tris {
            let tr = src.idx[t]; let cen = (src.pos[tr[0] as usize] + src.pos[tr[1] as usize] + src.pos[tr[2] as usize]) / 3.0; let si = seg_of(cen); let s = &f.plan.segments[si];
            match s.part.as_str() {
                "torso" => if cen.y < hip_y - h * 0.015 { pants[0].push(t) } else { shirt[0].push(t) },
                "arm" if s.name.starts_with("arm_0") || s.name.starts_with("arm0_0") => sleeves[if s.name.ends_with(".l") { 0 } else { 1 }].push(t),
                "leg" if s.name.starts_with("leg_0") || (s.name.starts_with("leg_1") && f.spec.archetype == Archetype::RealisticHuman) => pants[if s.name.ends_with(".l") { 0 } else { 1 }].push(t),
                "foot" => shoes.push(t),
                _ => {}
            }
        }
        let sc2 = bag.sc;
        let a = h * 0.0045;
        let fold = move |p: Vec3, _n: Vec3| a * 0.55 * (fbm(p * Vec3::new(9.0, 22.0, 9.0), 3) - 0.35) + a * 0.25 * (p.y * 55.0 + vnoise(p * 6.0) * 4.0).sin();
        let hem = hip_y - h * 0.035; let waist = hip_y + h * 0.04; let cell = (h * 0.0042).max(0.003);
        let top_y = f.plan.segments.iter().find(|s| s.name == "spine_2").map(|s| s.b[1] + s.r1 * 0.5).unwrap_or(cut_y);
        let mut add_g = |sc2: &mut Scene, g: (Vec<Vec3>, Vec<Vec3>, Vec<u32>), m: u8, aux: u16| { let base = sc2.pos.len() as u32; for (i, p) in g.0.iter().enumerate() { sc2.push_vert(*p, g.1[i], g.1[i].any_orthonormal_vector(), Vec2::ZERO); } for t in g.2.chunks(3) { sc2.push_tri(base + t[0], base + t[1], base + t[2], m, aux, false); } };
        let torso_sel = |s: &crate::forge::plan::Segment| s.part == "torso";
        add_g(sc2, garment(f, &torso_sel, a * 1.25, &[(Vec3::Y, -hem), (Vec3::NEG_Y, top_y)], cell, &fold), mat::CLOTH, 1);
        for sgn in [".l", ".r"] {
            if let Some(arm) = f.plan.segments.iter().find(|s| s.name.starts_with("arm_0") && s.name.ends_with(sgn)) {
                let (aa, bb) = (v3(arm.a), v3(arm.b)); let dir = (bb - aa).normalize(); let pe = aa + (bb - aa) * 0.97;
                let nm = arm.name.clone();
                add_g(sc2, garment(f, &|s| s.name == nm, a * 1.15, &[(-dir, dir.dot(pe))], cell, &fold), mat::CLOTH, 1);
                let u = dir.any_orthonormal_vector(); let v = dir.cross(u); let r = arm.r0 + (arm.r1 - arm.r0) * 0.97 + a * 1.15;
                let ring: Vec<Vec3> = (0..=36).map(|i| { let th = std::f32::consts::TAU * i as f32 / 36.0; pe + (u * th.cos() + v * th.sin()) * r }).collect();
                sc2.tube(&ring, &|_| h * 0.0042, 6, mat::TRIM, 0, false);
            }
            let leg_end = if f.spec.archetype == Archetype::RealisticHuman { "leg_1" } else { "leg_0" };
            if let Some(leg) = f.plan.segments.iter().find(|s| s.name.starts_with(leg_end) && s.name.ends_with(sgn)) {
                let (aa, bb) = (v3(leg.a), v3(leg.b)); let dir = (bb - aa).normalize(); let pe = aa + (bb - aa) * 0.96;
                let side_sfx = sgn.to_string(); let real = f.spec.archetype == Archetype::RealisticHuman;
                add_g(sc2, garment(f, &move |s| s.part == "leg" && s.name.ends_with(side_sfx.as_str()) && (s.name.starts_with("leg_0") || (real && s.name.starts_with("leg_1"))), a * 1.35, &[(-dir, dir.dot(pe)), (Vec3::NEG_Y, waist)], cell, &fold), mat::CLOTH2, 2);
                let u = dir.any_orthonormal_vector(); let v = dir.cross(u); let r = leg.r0 + (leg.r1 - leg.r0) * 0.96 + a * 1.35;
                let ring: Vec<Vec3> = (0..=36).map(|i| { let th = std::f32::consts::TAU * i as f32 / 36.0; pe + (u * th.cos() + v * th.sin()) * r }).collect();
                sc2.tube(&ring, &|_| h * 0.0042, 6, mat::TRIM, 0, false);
            }
        }
        // hips / pelvis of the trousers
        add_g(sc2, garment(f, &|s| s.name == "spine_0", a * 1.4, &[(Vec3::NEG_Y, waist), (Vec3::Y, -(hip_y - h * 0.09))], cell, &fold), mat::CLOTH2, 2);
        if let Some(hip) = f.plan.segments.iter().find(|s| s.name == "spine_0") {
            let y = waist - h * 0.012; let r = hip.r0 + a * 1.9;
            let ring: Vec<Vec3> = (0..=48).map(|i| { let th = std::f32::consts::TAU * i as f32 / 48.0; Vec3::new(r * th.cos(), y, hip.a[2] + r * th.sin()) }).collect();
            sc2.tube(&ring, &|_| h * 0.0055, 8, mat::TRIM, 0, false);
        }
        for hs in f.plan.segments.iter().filter(|s| s.part == "hand") {
            let (wa, wb) = (v3(hs.a), v3(hs.b)); let l = (wb - wa).length(); let dir = (wb - wa).normalize(); let sgn = if hs.side == crate::canon::graph::Side::Left { 1.0f32 } else { -1.0 };
            let w = dir.cross(Vec3::Z).normalize_or_zero(); let w = if w.length() < 0.5 { Vec3::X } else { w }; let front = Vec3::NEG_Z; let rf = hs.r1.max(hs.r0) * (0.3 + 0.05 * st);
            let lens = [0.78f32, 1.0, 0.92, 0.7]; let fl = l * (1.0 + 0.5 * (1.0 - st)) * 1.05;
            for (i, ln) in lens.iter().enumerate() { let off = (i as f32 - 1.5) * hs.r1 * 0.55; let start = wb - dir * l * 0.35 + w * off; let len = fl * ln;
                let curl = 0.12 + 0.05 * i as f32;
                let pts = [start, start + dir * len * 0.45 + front * len * curl * 0.3, start + dir * len * 0.8 + front * len * curl * 0.9, start + dir * len * 0.93 + front * len * curl * 1.7];
                sc2.tube(&pts, &|t| rf * (1.0 - 0.28 * t), 8, mat::SKIN, 0, true); }
            let inward = -w * w.dot(Vec3::new(sgn, 0.0, 0.0)).signum() * -1.0;
            let ts = wa + dir * l * 0.35 + inward * hs.r1 * 0.5; let tl = fl * 0.62;
            sc2.tube(&[ts, ts + dir * tl * 0.5 + inward * tl * 0.35 + front * tl * 0.12, ts + dir * tl * 0.85 + inward * tl * 0.5 + front * tl * 0.3], &|t| rf * 1.1 * (1.0 - 0.25 * t), 8, mat::SKIN, 0, true);
        }
        sc2.shell(&src, &shoes, a * 2.0, &|_, _| 0.0, mat::SHOE, 3);
        if let Some(hip) = f.plan.segments.iter().find(|s| s.name == "spine_0") {
            let y = waist - h * 0.012; let r = hip.r0 + a * 1.9;
            let ring: Vec<Vec3> = (0..=48).map(|i| { let th = std::f32::consts::TAU * i as f32 / 48.0; Vec3::new(r * th.cos(), y, hip.a[2] + r * th.sin()) }).collect();
            sc2.tube(&ring, &|_| h * 0.0055, 8, mat::TRIM, 0, false);
        }
    } else {
        // ---------- creatures ----------
        let (ex, ey, ez) = match arch { Archetype::Serpentine => (0.9, 0.35, -0.2), _ => (0.86, 0.3, -0.3) };
        let er = hr * match arch { Archetype::Quadruped => 0.2, Archetype::WingedCreature => 0.2, Archetype::Serpentine => 0.2, _ => 0.16 };
        if arch == Archetype::RobotMech {
            sc.ellipsoid(hc + Vec3::new(0.0, hr * 0.1, -hr * 0.82), Vec3::new(hr * 0.72, hr * 0.16, hr * 0.22), frame(Vec3::NEG_X, Vec3::Y), mat::EMISSIVE, 0, 14, 24);
            sc.ellipsoid(hc + Vec3::new(0.0, hr * 0.1, -hr * 0.95), Vec3::new(hr * 0.74, hr * 0.2, hr * 0.14), frame(Vec3::NEG_X, Vec3::Y), mat::METAL, 0, 14, 24);
            sc.tube(&[hc + Vec3::new(hr * 0.4, hr * 0.9, 0.0), hc + Vec3::new(hr * 0.45, hr * 1.7, 0.1 * hr)], &|_| hr * 0.03, 8, mat::METAL, 0, true);
            sc.ellipsoid(hc + Vec3::new(hr * 0.45, hr * 1.78, 0.1 * hr), Vec3::splat(hr * 0.07), frame(Vec3::X, Vec3::Y), mat::EMISSIVE, 0, 8, 12);
            for sgn in [1.0f32, -1.0] { if let Some(a0) = f.plan.segments.iter().find(|s| s.name == if sgn > 0.0 { "arm_0.l" } else { "arm_0.r" }) {
                sc.ellipsoid(v3(a0.a) + Vec3::new(sgn * a0.r0 * 0.7, a0.r0 * 0.3, 0.0), Vec3::new(a0.r0 * 1.6, a0.r0 * 1.1, a0.r0 * 1.5), frame(Vec3::NEG_X, Vec3::Y), mat::METAL, 0, 14, 22); } }
        } else {
            for sgn in [1.0f32, -1.0] {
                let d = Vec3::new(sgn * ex, ey, ez).normalize(); let e = hc + d * hr * 0.97;
                add_eye(&mut sc, e, er, Vec3::new(sgn * 0.55, 0.0, -0.8), false, if arch == Archetype::Serpentine { lin(235, 190, 40) } else if arch == Archetype::WingedCreature { lin(255, 170, 30) } else { lin(70, 44, 24) }, 0.78, 0.2);
                let rt = Vec3::new(sgn * 0.55, 0.0, -0.8).cross(Vec3::Y).normalize(); let upv = rt.cross(Vec3::new(sgn * 0.55, 0.0, -0.8)).normalize();
                sc.ellipsoid_patch(e, Vec3::splat(er * 1.1), frame(rt, upv), if arch == Archetype::Quadruped { mat::COAT } else { mat::SCALE }, 0, 10, 28, 0.0, 1.0, true);
            }
        }
        let mat_body = match arch { Archetype::Quadruped => mat::COAT, _ => mat::SCALE };
        if arch == Archetype::Quadruped {
            let c = hc + Vec3::new(0.0, -0.4 * hr, -1.45 * hr);
            sc.ellipsoid(c, Vec3::new(0.62 * hr, 0.6 * hr, 1.5 * hr), frame(Vec3::NEG_X, Vec3::new(0.0, 1.0, -0.38)), mat_body, 0, 18, 28);
            for sgn in [1.0f32, -1.0] {
                sc.ellipsoid(c + Vec3::new(sgn * 0.3 * hr, -0.2 * hr, -1.35 * hr), Vec3::new(0.12, 0.1, 0.12) * hr, frame(Vec3::X, Vec3::Y), mat::MOUTH, 0, 8, 12);
                let base = hc + Vec3::new(sgn * 0.5 * hr, 0.8 * hr, 0.3 * hr);
                sc.horn(&[base, base + Vec3::new(sgn * 0.12 * hr, 0.55 * hr, -0.05 * hr), base + Vec3::new(sgn * 0.1 * hr, 1.05 * hr, -0.25 * hr)], hr * 0.2, mat::COAT, 0);
            }
            // mane + tail strands
            let neck_pts: Vec<(Vec3, Vec3)> = f.plan.segments.iter().filter(|s| s.part == "neck" || s.name == "head").flat_map(|s| (0..14).map(move |k| { let t = k as f32 / 13.0; (v3(s.a).lerp(v3(s.b), t) + Vec3::Y * (s.r0 + (s.r1 - s.r0) * t) * 0.9, Vec3::Y) })).collect();
            let mut bag = Strands { f, sc: &mut sc };
            for (i, (p, _)) in neck_pts.iter().enumerate() { for k in 0..2 { let sd = i as f32 * 1.9 + k as f32 * 0.37 + 0.3; let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                bag.lock(*p, Vec3::new(side * 0.7, 0.55, 0.25), hr * (2.0 + 1.4 * hash_u((sd * 99.0) as u64 + 8)), 9, 10, hr * 0.12, 0.3, hr * 0.035, sd, mat::HAIR, Vec3::Z, true); strand_budget += 10; } }
            if let Some(tl) = f.plan.segments.iter().rev().find(|s| s.part == "tail") { let tp = v3(tl.b);
                for k in 0..9 { let sd = k as f32 * 1.7 + 0.2; let a = k as f32 * 0.7; let off = Vec3::new(a.cos(), a.sin(), 0.0) * hr * 0.25;
                    bag.lock(tp + off, Vec3::new(0.0, -0.3, 1.0), h * 0.3, 10, 26, hr * 0.2, 0.3, hr * 0.035, sd, mat::HAIR, Vec3::X, true); strand_budget += 26; } }
        }
        if arch == Archetype::WingedCreature {
            let c = hc + Vec3::new(0.0, -0.25 * hr, -1.0 * hr);
            sc.ellipsoid(c, Vec3::new(0.62 * hr, 0.5 * hr, 1.1 * hr), frame(Vec3::NEG_X, Vec3::new(0.0, 1.0, -0.25)), mat_body, 0, 18, 28);
            sc.ellipsoid(c + Vec3::new(0.0, -0.35 * hr, -0.1 * hr), Vec3::new(0.5 * hr, 0.2 * hr, 1.0 * hr), frame(Vec3::NEG_X, Vec3::new(0.0, 1.0, -0.2)), mat_body, 0, 12, 24);
            for sgn in [1.0f32, -1.0] {
                let base = hc + Vec3::new(sgn * 0.45 * hr, 0.7 * hr, 0.35 * hr);
                sc.horn(&[base, base + Vec3::new(sgn * 0.25 * hr, 0.7 * hr, 0.6 * hr), base + Vec3::new(sgn * 0.3 * hr, 1.0 * hr, 1.5 * hr), base + Vec3::new(sgn * 0.2 * hr, 0.9 * hr, 2.2 * hr)], hr * 0.2, mat::HORN, 0);
                for q in 0..7 { let t = q as f32 / 6.0; let tp = c + Vec3::new(sgn * (0.34 - 0.05 * t) * hr, -0.55 * hr, -0.55 * hr - t * 1.1 * hr);
                    sc.horn(&[tp, tp + Vec3::new(0.0, -0.22 * hr, 0.0)], hr * 0.05, mat::TEETH, 0); sc.horn(&[tp + Vec3::new(0.0, 0.35 * hr, 0.0), tp + Vec3::new(0.0, 0.12 * hr, 0.0)], hr * 0.045, mat::TEETH, 0); }
                sc.ellipsoid(hc + Vec3::new(sgn * 0.5 * hr, 0.42 * hr, -0.45 * hr), Vec3::new(0.3, 0.12, 0.38) * hr, frame(Vec3::NEG_X, Vec3::Y), mat::SCALE, 0, 8, 14);
            }
            let sp: Vec<&crate::forge::plan::Segment> = f.plan.segments.iter().filter(|s| s.part == "torso" || s.part == "neck" || s.part == "tail").collect();
            for (i, s) in sp.iter().enumerate() { for k in 0..3 { let t = k as f32 / 3.0; let p = v3(s.a).lerp(v3(s.b), t) + Vec3::Y * (s.r0 + (s.r1 - s.r0) * t) * 0.92;
                let hh = (s.r0 * 0.6).max(0.04) * (1.0 - 0.04 * i as f32).max(0.3); sc.horn(&[p, p + Vec3::new(0.0, hh, hh * 0.5)], hh * 0.45, mat::HORN, 0); } }
            // wing membranes
            for sgn in [1.0f32, -1.0] {
                let name = if sgn > 0.0 { ".l" } else { ".r" };
                let ws: Vec<&crate::forge::plan::Segment> = f.plan.segments.iter().filter(|s| s.part == "wing" && s.name.ends_with(name) && s.name.starts_with("wing_")).collect();
                if ws.is_empty() { continue; }
                let mut lead = vec![v3(ws[0].a)]; for s in &ws { lead.push(v3(s.b)); }
                let root_body = lead[0] + Vec3::new(-sgn * 0.12, -hr * 3.0, 0.9);
                let span = (lead[lead.len() - 1] - lead[0]).length();
                let n = 28usize; let rows = 12usize; let base = sc.pos.len() as u32;
                let sample = |u: f32| -> Vec3 { let t = u * (lead.len() - 1) as f32; let i = (t.floor() as usize).min(lead.len() - 2); lead[i].lerp(lead[i + 1], t - i as f32) };
                for i in 0..=n { let u = i as f32 / n as f32; let l = sample(u);
                    let scallop = 0.55 + 0.45 * ((u * 3.0 * std::f32::consts::PI).cos().abs()).powf(0.7);
                    let trail = l + Vec3::new(-sgn * 0.0, -span * 0.5 * scallop * (1.0 - 0.6 * u), span * 0.42 * scallop * (1.0 - 0.3 * u));
                    let trail = trail.lerp(root_body, (1.0 - u * 3.0).clamp(0.0, 1.0).powi(2));
                    for j in 0..=rows { let v = j as f32 / rows as f32; let sag = (v * (1.0 - v)) * span * 0.08; let p = l.lerp(trail, v) + Vec3::new(0.0, -sag, sag * 0.5);
                        sc.push_vert(p, Vec3::Y, (trail - l).normalize_or_zero(), Vec2::new(u, v)); } }
                for i in 0..n as u32 { for j in 0..rows as u32 { let a = base + i * (rows as u32 + 1) + j; let b = a + 1; let c = a + rows as u32 + 1; let d = c + 1;
                    sc.push_tri(a, b, c, mat::MEMBRANE, 0, true); sc.push_tri(b, d, c, mat::MEMBRANE, 0, true); } }
                // recompute normals for the membrane
                let nb = base as usize; let nv = sc.pos.len();
                for i in nb..nv { let (iu, ij) = ((i - nb) / (rows + 1), (i - nb) % (rows + 1)); let i2 = if iu < n { i + rows + 1 } else { i - rows - 1 }; let j2 = if ij < rows { i + 1 } else { i - 1 };
                    let nrm = (sc.pos[i2] - sc.pos[i]).cross(sc.pos[j2] - sc.pos[i]).normalize_or_zero() * if (iu < n) == (ij < rows) { 1.0 } else { -1.0 }; sc.nrm[i] = if nrm.y < 0.0 { -nrm } else { nrm }; }
                // finger struts
                for q in 1..=4 { let u = q as f32 / 4.5; let l = sample(u); let tr = sc.pos[nb + ((u * n as f32) as usize) * (rows + 1) + rows]; sc.tube(&[l, l.lerp(tr, 0.5) + Vec3::new(0.0, -span * 0.02, 0.0), tr], &|t| span * 0.012 * (1.0 - t * 0.7), 6, mat::HORN, 0, false); }
            }
        }
        if arch == Archetype::Serpentine {
            let c = hc + Vec3::new(0.0, 0.0, -0.1 * hr);
            sc.ellipsoid(c, Vec3::new(0.95 * hr, 0.6 * hr, 1.2 * hr), frame(Vec3::NEG_X, Vec3::Y), mat::SCALE, 0, 14, 24);
            for sgn in [1.0f32, -1.0] { let tg: Vec<Vec3> = (0..=10).map(|i| { let t = i as f32 / 10.0; hc + Vec3::new(sgn * 0.0, -0.1 * hr, -1.1 * hr - t * 1.8 * hr) + Vec3::new(sgn * (t * t * 0.45) * hr, 0.0, 0.0) }).collect();
                sc.tube(&tg, &|t| hr * 0.035 * (1.0 - 0.6 * t), 6, mat::LIP, 0, true); }
        }
        let _ = (mat_body, st);
    }
    let _ = strand_budget;
    sc.palette = Some(pal);
    // ground disc
    let (lo, hi) = sc.bounds();
    let ext = (hi.x - lo.x).max(hi.z - lo.z).max(hi.y - lo.y) * 3.2;
    let base = sc.pos.len() as u32; let cen = Vec3::new((lo.x + hi.x) * 0.5, lo.y - 0.001, (lo.z + hi.z) * 0.5);
    sc.push_vert(cen, Vec3::Y, Vec3::X, Vec2::ZERO);
    for i in 0..=64 { let th = std::f32::consts::TAU * i as f32 / 64.0; sc.push_vert(cen + Vec3::new(th.cos(), 0.0, th.sin()) * ext, Vec3::Y, Vec3::X, Vec2::new(1.0, 0.0)); }
    for i in 0..64u32 { sc.push_tri(base, base + 2 + i, base + 1 + i, mat::GROUND, 0, true); }
    sc
}
