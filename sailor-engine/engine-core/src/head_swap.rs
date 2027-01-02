//! Replaces an AI-generated character's face with the ICT FaceKit Light head (MIT): solves the 100 ICT identity coefficients plus
//! a similarity transform so the head matches the generated head's shape, adds a smoothed residual for likeness, carries skin
//! weights over from the rigged body, cuts the generated face out where the new head covers it, and labels every ICT part
//! (skin, eyeballs, corneas, teeth, mouth socket, lashes) with its own material.
use glam::{Mat3, Vec3};
use std::collections::HashMap;

pub const SKIN: std::ops::Range<usize> = 0..14_062;
pub const MOUTH: std::ops::Range<usize> = 14_062..17_039;
pub const TEETH: std::ops::Range<usize> = 17_039..21_451;
pub const CORNEAS: [std::ops::Range<usize>; 2] = [21_451..22_221, 23_021..23_791];
pub const EYEBALLS: [std::ops::Range<usize>; 2] = [22_221..23_021, 23_791..24_591];
pub const WET: std::ops::Range<usize> = 24_591..25_351; // tear line / occlusion shells: not drawn
pub const LASHES: std::ops::Range<usize> = 25_351..26_719;

/// Material ids carried per vertex into the hero renderer.
pub mod mat { pub const GENERATED: f32 = 0.0; pub const SKIN: f32 = 1.0; pub const EYE: f32 = 2.0; pub const TEETH: f32 = 3.0; pub const MOUTH: f32 = 4.0; pub const LASH: f32 = 5.0; pub const CORNEA: f32 = 6.0; pub const HAIR: f32 = 8.0; }

pub struct Ict { pub neutral: Vec<Vec3>, pub ids: Vec<Vec<Vec3>>, pub tris: Vec<u32>, pub uv_tris: Vec<[(u32, [f32; 2]); 3]> }

pub fn load(dir: &str) -> Result<Ict, String> {
    let rd = |s: &str| std::fs::read_to_string(format!("{dir}/{s}.obj")).map_err(|e| format!("{s}: {e}"));
    let neutral_txt = rd("generic_neutral_mesh")?;
    let conv = |v: Vec<[f32; 3]>| v.into_iter().map(|p| Vec3::from(p) * 0.01).collect::<Vec<Vec3>>();
    let neutral = conv(crate::ict_import::parse_obj_vertices(&neutral_txt));
    let mut tris = vec![]; let mut uv_tris = vec![];
    let vts: Vec<[f32; 2]> = neutral_txt.lines().filter(|l| l.starts_with("vt ")).map(|l| { let v: Vec<f32> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect(); [v[0], v[1]] }).collect();
    for l in neutral_txt.lines().filter(|l| l.starts_with("f ")) {
        let c: Vec<(u32, u32)> = l.split_whitespace().skip(1).filter_map(|t| { let mut it = t.split('/'); Some((it.next()?.parse::<u32>().ok()? - 1, it.next()?.parse::<u32>().ok()? - 1)) }).collect();
        for k in 1..c.len().saturating_sub(1) { tris.extend([c[0].0, c[k].0, c[k + 1].0]);
            uv_tris.push([(c[0].0, vts[c[0].1 as usize]), (c[k].0, vts[c[k].1 as usize]), (c[k + 1].0, vts[c[k + 1].1 as usize])]); }
    }
    let mut ids = vec![];
    for k in 0..100 {
        let v = conv(crate::ict_import::parse_obj_vertices(&rd(&format!("identity{k:03}"))?));
        if v.len() != neutral.len() { return Err(format!("identity{k:03}: vertex count mismatch")); }
        ids.push(v.iter().zip(&neutral).map(|(a, b)| *a - *b).collect());
    }
    Ok(Ict { neutral, ids, tris, uv_tris })
}

struct Grid { cell: f32, map: HashMap<(i32, i32, i32), Vec<u32>> }
impl Grid {
    fn new(p: &[Vec3], ids: &[u32], cell: f32) -> Self { let mut map: HashMap<_, Vec<u32>> = HashMap::new(); for &i in ids { map.entry(Self::k(p[i as usize], cell)).or_default().push(i); } Grid { cell, map } }
    fn k(p: Vec3, c: f32) -> (i32, i32, i32) { ((p.x / c).floor() as i32, (p.y / c).floor() as i32, (p.z / c).floor() as i32) }
    fn nearest(&self, pts: &[Vec3], q: Vec3, max_ring: i32) -> Option<(u32, f32)> {
        let c = Self::k(q, self.cell); let mut best: Option<(u32, f32)> = None;
        for r in 0..=max_ring {
            for dx in -r..=r { for dy in -r..=r { for dz in -r..=r { if dx.abs().max(dy.abs()).max(dz.abs()) != r { continue; }
                if let Some(v) = self.map.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) { for &i in v { let d = pts[i as usize].distance(q); if best.map_or(true, |b| d < b.1) { best = Some((i, d)); } } } } } }
            if let Some(b) = best { if b.1 < r as f32 * self.cell { break; } }
        }
        best
    }
}

/// Nearest rotation to a 3x3 matrix (polar decomposition by Newton iteration).
fn polar(m: Mat3) -> Mat3 { let mut r = m; for _ in 0..30 { let it = r.inverse().transpose(); if !it.is_finite() { break; } r = (r + it) * 0.5; } r }

fn solve_spd(mut a: Vec<f64>, mut b: Vec<f64>, n: usize) -> Vec<f64> {
    // Cholesky in place
    for j in 0..n { let mut s = a[j * n + j]; for k in 0..j { s -= a[j * n + k] * a[j * n + k]; } let d = s.max(1e-12).sqrt(); a[j * n + j] = d;
        for i in j + 1..n { let mut s = a[i * n + j]; for k in 0..j { s -= a[i * n + k] * a[j * n + k]; } a[i * n + j] = s / d; } }
    for i in 0..n { let mut s = b[i]; for k in 0..i { s -= a[i * n + k] * b[k]; } b[i] = s / a[i * n + i]; }
    for i in (0..n).rev() { let mut s = b[i]; for k in i + 1..n { s -= a[k * n + i] * b[k]; } b[i] = s / a[i * n + i]; }
    b
}

pub struct Fitted { pub pos: Vec<Vec3>, pub coeffs: Vec<f32>, pub rms: f32, pub scale: f32 }

/// Fit the ICT head (similarity + identity coefficients + smoothed residual) to `target` points (generated face skin), in the
/// target's units. `height_m` converts metric thresholds (target units per metre).
pub fn fit(ict: &Ict, target: &[Vec3], units_per_m: f32, nose: Vec3) -> Fitted {
    let tid: Vec<u32> = (0..target.len() as u32).collect(); let tg = Grid::new(target, &tid, 0.01 * units_per_m);
    let fitset: Vec<usize> = SKIN.filter(|&i| { let p = ict.neutral[i]; p.z > 0.01 && p.y > -0.11 && p.y < 0.09 && p.x.abs() < 0.075 }).collect();
    let nb = ict.ids.len();
    let mut c = vec![0.0f64; nb];
    let model = |c: &[f64], i: usize| -> Vec3 { let mut p = ict.neutral[i]; for k in 0..nb { if c[k] != 0.0 { p += ict.ids[k][i] * c[k] as f32; } } p };
    // initial similarity from centroids and spread
    let mean = |v: &[Vec3]| v.iter().fold(Vec3::ZERO, |a, p| a + *p) / v.len() as f32;
    let ys: Vec<Vec3> = fitset.iter().map(|&i| ict.neutral[i]).collect();
    let (cy, ct) = (mean(&ys), mean(target));
    let spread = |v: &[Vec3], c: Vec3| (v.iter().map(|p| (p.x - c.x).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
    let ict_nose = fitset.iter().map(|&i| ict.neutral[i]).filter(|p| p.x.abs() < 0.01).fold(Vec3::new(0.0, 0.0, f32::MIN), |a, p| if p.z > a.z { p } else { a });
    let mut s = units_per_m; let mut r = Mat3::IDENTITY; let mut t = nose - ict_nose * s;
    eprintln!("head init: target nose {nose:?}, ict nose {ict_nose:?}, fit set {}", fitset.len());
    let _ = (cy, ct);
    // B^T B for identity solve over the fit set
    let mut btb = vec![0.0f64; nb * nb];
    for a in 0..nb { for b in a..nb { let mut acc = 0.0f64; for &i in &fitset { acc += ict.ids[a][i].dot(ict.ids[b][i]) as f64; } btb[a * nb + b] = acc; btb[b * nb + a] = acc; } }
    let tr: f64 = (0..nb).map(|k| btb[k * nb + k]).sum::<f64>() / nb as f64;
    let mut rms = 0.0;
    for it in 0..40 {
        let ym: Vec<Vec3> = fitset.iter().map(|&i| model(&c, i)).collect();
        let world: Vec<Vec3> = ym.iter().map(|y| r * *y * s + t).collect();
        let mut pairs: Vec<(usize, Vec3, f32)> = world.iter().enumerate().filter_map(|(k, w)| tg.nearest(target, *w, 8).map(|(j, d)| (k, target[j as usize], d))).collect();
        pairs.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap()); pairs.truncate(pairs.len() * 3 / 4);
        if pairs.len() < 50 { eprintln!("head fit: only {} pairs at iteration {it}", pairs.len()); break; }
        rms = (pairs.iter().map(|p| p.2 * p.2).sum::<f32>() / pairs.len() as f32).sqrt();
        // similarity (Umeyama with polar rotation)
        let (my, mq) = (pairs.iter().fold(Vec3::ZERO, |a, p| a + ym[p.0]) / pairs.len() as f32, pairs.iter().fold(Vec3::ZERO, |a, p| a + p.1) / pairs.len() as f32);
        let mut cov = Mat3::ZERO; let mut vy = 0.0;
        for p in &pairs { let (a, b) = (ym[p.0] - my, p.1 - mq); cov += Mat3::from_cols(b * a.x, b * a.y, b * a.z); vy += a.length_squared(); }
        let _ = polar(cov); r = Mat3::IDENTITY; let mut num = 0.0; for p in &pairs { num += (p.1 - mq).dot(r * (ym[p.0] - my)); } s = (num / vy).clamp(units_per_m * 0.85, units_per_m * 1.15); t = mq - r * my * s;
        // identity coefficients (after the similarity has settled)
        if it >= 6 {
            let rinv = r.transpose(); let lam = tr * if it < 20 { 0.3 } else { 0.12 };
            let mut a = btb.clone(); for k in 0..nb { a[k * nb + k] += lam; }
            // only paired points contribute: rebuild normal equations on the trimmed set
            let mut a2 = vec![0.0f64; nb * nb]; let mut rhs = vec![0.0f64; nb];
            for p in &pairs { let i = fitset[p.0]; let res = rinv * ((p.1 - t) / s) - ict.neutral[i];
                for x in 0..nb { let bx = ict.ids[x][i]; rhs[x] += bx.dot(res) as f64; for y in x..nb { a2[x * nb + y] += bx.dot(ict.ids[y][i]) as f64; } } }
            for x in 0..nb { for y in 0..x { a2[x * nb + y] = a2[y * nb + x]; } a2[x * nb + x] += lam; }
            let _ = a; c = solve_spd(a2, rhs, nb);
        }
    }
    eprintln!("head fit: scale {s:.4} (units/m), offset {t:?}, rms {rms:.4}, init spread target {:.4}", spread(target, ct));
    let mut pos: Vec<Vec3> = (0..ict.neutral.len()).map(|i| r * model(&c, i) * s + t).collect();
    // smoothed residual on the skin: pull towards the generated face, but never more than 8 mm and only where it is close
    let n = ict.neutral.len(); let mut disp = vec![Vec3::ZERO; n]; let mut wgt = vec![0.0f32; n];
    for i in SKIN { if let Some((j, d)) = tg.nearest(target, pos[i], 3) { if d < 0.008 * units_per_m { disp[i] = target[j as usize] - pos[i]; wgt[i] = 1.0; } } }
    let mut adj: Vec<Vec<u32>> = vec![vec![]; n];
    for tri in ict.tris.chunks(3) { for k in 0..3 { let (a, b) = (tri[k], tri[(k + 1) % 3]); if SKIN.contains(&(a as usize)) && SKIN.contains(&(b as usize)) { adj[a as usize].push(b); adj[b as usize].push(a); } } }
    for _ in 0..25 { let d0 = disp.clone(); let w0 = wgt.clone();
        for i in SKIN { if adj[i].is_empty() { continue; } let k = 1.0 / (adj[i].len() + 1) as f32;
            disp[i] = (d0[i] + adj[i].iter().fold(Vec3::ZERO, |a, &j| a + d0[j as usize])) * k; wgt[i] = (w0[i] + adj[i].iter().map(|&j| w0[j as usize]).sum::<f32>()) * k; } }
    let residual = std::env::var("SAILOR_HEAD_RESIDUAL").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    for i in SKIN { pos[i] += disp[i] * residual * wgt[i].min(1.0); }
    Fitted { pos, coeffs: c.iter().map(|x| *x as f32).collect(), rms, scale: s }
}

/// Per-vertex material id for every ICT vertex (WET shells get -2: skip).
/// Scalp weight from the neutral head: hair grows above a hairline that is high at the forehead and drops to ear level at the sides/back.
pub fn scalp_weight(np: Vec3) -> f32 {
    let front = ((np.z - 0.0) / 0.06).clamp(0.0, 1.0); let hairline = -0.03 + 0.125 * front * front;
    let w = ((np.y - hairline + 0.004) / 0.008).clamp(0.0, 1.0);
    if np.x.abs() > 0.062 && np.y < 0.03 && np.z > -0.02 { 0.0 } else { w } // keep the ears clear
}

pub fn materials(n: usize) -> Vec<f32> {
    (0..n).map(|i| if SKIN.contains(&i) { mat::SKIN } else if MOUTH.contains(&i) { mat::MOUTH } else if TEETH.contains(&i) { mat::TEETH }
        else if CORNEAS.iter().any(|r| r.contains(&i)) { mat::CORNEA } else if EYEBALLS.iter().any(|r| r.contains(&i)) { mat::EYE }
        else if LASHES.contains(&i) { mat::LASH } else if (24_591..25_047).contains(&i) { mat::CORNEA } else { -2.0 }).collect()
}

/// Eye-space coordinates for eyeball/cornea vertices: (angle from the gaze axis, azimuth) — drives the procedural iris.
pub fn eye_coords(pos: &[Vec3], fwd: Vec3) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; pos.len()];
    for (k, r) in EYEBALLS.iter().enumerate() {
        let c = r.clone().fold(Vec3::ZERO, |a, i| a + pos[i]) / r.len() as f32;
        let (tx, ty) = (Vec3::X, Vec3::Y); let _ = fwd;
        for i in r.clone().chain(CORNEAS[k].clone()) { let d = (pos[i] - c).normalize_or_zero();
            out[i] = [d.dot(fwd).clamp(-1.0, 1.0).acos(), d.dot(ty).atan2(d.dot(tx))]; }
        // lash cards on this side: azimuth around the eye drives the strand pattern
        for i in LASHES { if (pos[i].x - c.x).abs() < 0.03 && (pos[i].x > 0.0) == (c.x > 0.0) || (pos[i].x - c.x).abs() < 0.025 * 0.0 { let d = pos[i] - c; out[i] = [if d.y < 0.0 { -1.0 } else { 1.0 }, d.y.atan2(d.x)]; } }
    }
    out
}

/// Laplacian-smooth per-vertex colours over the ICT skin.
pub fn smooth_colors(tris: &[u32], col: &mut [Vec3], iters: usize) {
    let n = col.len(); let mut adj: Vec<Vec<u32>> = vec![vec![]; n];
    for t in tris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); if SKIN.contains(&a) && SKIN.contains(&b) { adj[a].push(b as u32); adj[b].push(a as u32); } } }
    for _ in 0..iters { let c0 = col.to_vec(); for i in SKIN { if adj[i].is_empty() { continue; }
        col[i] = (c0[i] + adj[i].iter().fold(Vec3::ZERO, |a, &j| a + c0[j as usize])) / (adj[i].len() + 1) as f32; } }
}

pub fn nearest_index<'a>(pts: &'a [Vec3], ids: &[u32], cell: f32) -> impl Fn(Vec3) -> Option<(u32, f32)> + 'a {
    let g = Grid::new(pts, ids, cell); move |q| g.nearest(pts, q, 6)
}

fn srgb_px(tex: &image::RgbaImage, uv: [f32; 2]) -> [f32; 3] {
    let (w, h) = tex.dimensions(); let x = ((uv[0].fract() + 1.0).fract() * w as f32) as u32; let y = ((uv[1].fract() + 1.0).fract() * h as f32) as u32;
    let p = tex.get_pixel(x.min(w - 1), y.min(h - 1)); [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]
}
fn lin(c: [f32; 3]) -> Vec3 { Vec3::new(c[0].powf(2.2), c[1].powf(2.2), c[2].powf(2.2)) }
/// Same test as the shader's skin_mask (sRGB input).
pub fn is_skin(s: [f32; 3]) -> bool {
    let chroma = (s[0] - s[2]) / s[0].max(1e-3);
    s[0] > 0.28 && s[0] >= s[1] && s[1] >= s[2] * 0.92 && (s[0] - s[1]) > 0.035 && chroma > 0.1 && chroma < 0.72
}

pub struct Assembled { pub pos: Vec<Vec3>, pub uv: Vec<[f32; 2]>, pub idx: Vec<u32>, pub region: Vec<f32>, pub mats: Vec<f32>, pub cols: Vec<[f32; 3]>,
    pub skin: Vec<[(u16, f32); 4]>, pub eyes: Vec<usize>, pub fit_rms_mm: f32, pub removed_tris: usize, pub target_points: usize, pub maps: crate::skin_maps::Maps,
    pub hair_cards: usize, pub tone_ratio: Vec3, pub hair_color: Vec3, pub skin_tone: Vec3 }

/// Swap the generated face for a fitted ICT head. Inputs are the rigged generated mesh in its own (rest) units.
pub fn assemble(pos: &[Vec3], uv: &[[f32; 2]], idx: &[u32], bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]], region: &[f32],
                tex: &image::RgbaImage, ict: &Ict) -> Assembled { assemble_layered(pos, uv, idx, idx, pos.len(), bones, skin, region, tex, ict) }

/// `idx`: triangles to keep (garments + body); `sample_idx`: the full generated mesh, used to measure the face/hair;
/// vertices at or after `gen_n` belong to the real body layer: never cut, and preferred for the neck join and head weights.
#[allow(clippy::too_many_arguments)]
pub fn assemble_layered(pos: &[Vec3], uv: &[[f32; 2]], idx: &[u32], sample_idx: &[u32], gen_n: usize, bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]], region: &[f32],
                tex: &image::RgbaImage, ict: &Ict) -> Assembled {
    let head = bones.iter().position(|b| b.name == "head").unwrap_or(0);
    let in_head: Vec<bool> = (0..bones.len()).map(|mut i| loop { if i == head { break true; } match bones[i].parent { Some(p) => i = p, None => break false } }).collect();
    let neck: Vec<bool> = bones.iter().map(|b| b.name.contains("neck")).collect();
    let hw: Vec<f32> = skin.iter().map(|s| s.iter().map(|(j, w)| if in_head[*j as usize] { *w } else { 0.0 }).sum()).collect();
    let nw: Vec<f32> = skin.iter().map(|s| s.iter().map(|(j, w)| if neck[*j as usize] { *w } else { 0.0 }).sum()).collect();
    let srgb: Vec<[f32; 3]> = uv.iter().map(|u| srgb_px(tex, *u)).collect();
    let lo = pos.iter().fold(f32::MAX, |a, p| a.min(p.y)); let hi = pos.iter().fold(f32::MIN, |a, p| a.max(p.y));
    let upm = (hi - lo) / 1.72;
    let hy = bones[head].head[1];
    let in_reg = |i: usize| pos[i].y > hy - 0.06 * upm && hw[i] > 0.4;
    // dense surface samples (~1.5 mm) over head-region triangles, kept where the texture is skin
    let mut target: Vec<Vec3> = vec![]; let mut tcol: Vec<Vec3> = vec![];
    let step = 0.0015 * upm;
    for t in sample_idx.chunks(3) {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if !(in_reg(a) || in_reg(b) || in_reg(c)) { continue; }
        let e = (pos[b] - pos[a]).length().max((pos[c] - pos[a]).length()).max((pos[c] - pos[b]).length());
        let n = (e / step).ceil().max(1.0) as usize;
        for i in 0..=n { for j in 0..=(n - i) { let (u, v) = (i as f32 / n as f32, j as f32 / n as f32); let w = 1.0 - u - v;
            let uvp = [uv[a][0] * w + uv[b][0] * u + uv[c][0] * v, uv[a][1] * w + uv[b][1] * u + uv[c][1] * v];
            let px = srgb_px(tex, uvp);
            if is_skin(px) { target.push(pos[a] * w + pos[b] * u + pos[c] * v); tcol.push(lin(px)); } } }
    }
    { let l = target.iter().fold(Vec3::splat(f32::MAX), |a, p| a.min(*p)); let h = target.iter().fold(Vec3::splat(f32::MIN), |a, p| a.max(*p));
      eprintln!("head target: {} samples, extent (m) {:?}, head bone y {hy:.4}", target.len(), (h - l) / upm); }
    // nose tip: front-most sample near the head's centre line, between skull base and 15 cm above it
    let mut xs: Vec<f32> = target.iter().map(|p| p.x).collect(); xs.sort_by(|a, b| a.partial_cmp(b).unwrap()); let hx = xs[xs.len() / 2];
    let nose = target.iter().filter(|p| (p.x - hx).abs() < 0.02 * upm).fold(Vec3::new(0.0, 0.0, f32::MIN), |a, p| if p.z > a.z { *p } else { a });
    { let l = target.iter().fold(Vec3::splat(f32::MAX), |a, p| a.min(*p)); let h = target.iter().fold(Vec3::splat(f32::MIN), |a, p| a.max(*p)); eprintln!("head target bbox {l:?}..{h:?}"); }
    let tids: Vec<u32> = (0..gen_n as u32).filter(|&i| in_reg(i as usize) && is_skin(srgb[i as usize])).collect();
    let mut f = fit(ict, &target, upm, nose);
    // blend the lower ICT neck onto the generated neck so the seam has no step
    { let nk: Vec<u32> = (if gen_n < pos.len() { gen_n as u32..pos.len() as u32 } else { 0..pos.len() as u32 }).filter(|&i| hw[i as usize] + nw[i as usize] > 0.2 && pos[i as usize].y < hy + 0.02 * upm).collect();
      let near = nearest_index(pos, &nk, 0.01 * upm);
      let mut d = vec![Vec3::ZERO; f.pos.len()];
      for i in SKIN { let y = ict.neutral[i].y; if y < -0.07 { if let Some((j, _)) = near(f.pos[i]) { let w = ((-0.07 - y) / 0.04).clamp(0.0, 1.0); d[i] = (pos[j as usize] - f.pos[i]) * w; } } }
      let mut w = vec![0.0f32; f.pos.len()]; for i in SKIN { if d[i] != Vec3::ZERO { w[i] = 1.0; } }
      let mut adj: Vec<Vec<u32>> = vec![vec![]; f.pos.len()];
      for t in ict.tris.chunks(3) { for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); if SKIN.contains(&a) && SKIN.contains(&b) { adj[a].push(b as u32); adj[b].push(a as u32); } } }
      for _ in 0..8 { let d0 = d.clone(); for i in SKIN { if ict.neutral[i].y < -0.07 && !adj[i].is_empty() { d[i] = (d0[i] + adj[i].iter().fold(Vec3::ZERO, |a, &j| a + d0[j as usize])) / (adj[i].len() + 1) as f32; } } }
      let nrm = crate::hero_render::welded_normals(&f.pos, &ict.tris);
      for i in SKIN { let w = ((-0.06 - ict.neutral[i].y) / 0.03).clamp(0.0, 1.0); f.pos[i] += d[i] + nrm[i] * 0.004 * upm * w; } }
    let n_ict = ict.neutral.len();
    let mats_ict = materials(n_ict);
    // carry rig weights from the nearest generated vertex (head/neck area)
    let hn: Vec<u32> = (if gen_n < pos.len() { gen_n as u32..pos.len() as u32 } else { 0..pos.len() as u32 }).filter(|&i| hw[i as usize] + nw[i as usize] > 0.3).collect();
    let near_hn = nearest_index(pos, &hn, 0.01 * upm);
    let near_all_ids: Vec<u32> = (0..pos.len() as u32).collect(); let near_all = nearest_index(pos, &near_all_ids, 0.02 * upm);
    let ict_skin: Vec<[(u16, f32); 4]> = f.pos.iter().map(|p| near_hn(*p).filter(|x| x.1 < 0.03 * upm).or_else(|| near_all(*p)).map(|(j, _)| skin[j as usize]).unwrap_or(skin[0])).collect();
    // skin colours from the nearest generated face-skin point, then smoothed
    let sids: Vec<u32> = (0..target.len() as u32).collect(); let near_face = nearest_index(&target, &sids, 0.01 * upm);
    let mut raw: Vec<Vec3> = f.pos.iter().map(|p| near_face(*p).map(|(j, _)| tcol[j as usize]).unwrap_or(Vec3::splat(0.4))).collect();
    let median = { let mut l: Vec<Vec3> = tcol.clone(); let _ = &tids; l.sort_by(|a, b| a.length().partial_cmp(&b.length()).unwrap()); l[l.len() / 2] };
    for (i, c) in raw.iter_mut().enumerate() { if !SKIN.contains(&i) { *c = median; } }
    let mut smooth = raw.clone(); smooth_colors(&ict.tris, &mut smooth, 60);
    let hair = { let mut l: Vec<Vec3> = (0..pos.len()).filter(|&i| hw[i] > 0.5 && pos[i].y > hy + 0.08 * upm).map(|i| lin(srgb[i])).collect();
        l.sort_by(|a, b| a.length().partial_cmp(&b.length()).unwrap()); if l.is_empty() { Vec3::new(0.03, 0.02, 0.015) } else { l[l.len() / 3] } };
    let brow = |p: Vec3| -> f32 { let x = p.x.abs(); if p.z < 0.05 || !(0.008..0.058).contains(&x) { return 0.0; }
        let t = (x - 0.008) / 0.05; let yc = 0.054 + 0.012 * (std::f32::consts::PI * t.powf(0.8)).sin() - 0.004 * t;
        let half = 0.0055 * (1.0 - 0.6 * t) + 0.0012; let dy = ((p.y - yc).abs() / half).min(2.0);
        (1.0 - dy).max(0.0).powf(0.6) * (1.0 - (t - 0.05).max(0.0).powf(3.0)) * if t < 0.05 { t / 0.05 } else { 1.0 } };
    let cols_ict: Vec<[f32; 3]> = (0..n_ict).map(|i| { let bw = if SKIN.contains(&i) { brow(ict.neutral[i]) * 0.85 } else { 0.0 };
        let base: [f32; 3] = { let c = smooth[i] * 0.7 + raw[i] * 0.3; let l = c.dot(Vec3::new(0.2126, 0.7152, 0.0722)); (Vec3::splat(l).lerp(c, 0.72) * Vec3::new(1.1, 1.04, 1.04)).into() }; (Vec3::from(base).lerp(hair, bw)).into() }).collect();
    // ICT parts kept: everything but the wet shells, lash cards (need alpha) and the neck below ~9 cm under the eye line
    let keep_ict: Vec<bool> = (0..n_ict).map(|i| mats_ict[i] > -1.5 && true).collect();
    let brow_y = EYEBALLS.iter().flat_map(|r| r.clone()).fold(0.0, |a, i| a + f.pos[i].y) / (EYEBALLS[0].len() + EYEBALLS[1].len()) as f32 + 0.015 * upm;
    let hair_ids: Vec<u32> = (0..gen_n as u32).filter(|&i| { let c = srgb[i as usize]; hw[i as usize] > 0.5 && 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] < 0.22 && pos[i as usize].y > hy }).collect();
    let near_hair = nearest_index(pos, &hair_ids, 0.01 * upm);
    let under_hair = |p: Vec3| -> Option<f32> { near_hair(p).filter(|x| x.1 < 0.055 * upm).map(|x| x.1 + 0.006 * upm) };
    // cut the generated face where the kept ICT skin now covers it (keep hair: dark texels above the brows)
    let skin_ids: Vec<u32> = SKIN.filter(|&i| keep_ict[i]).map(|i| i as u32).collect();
    let eye_cx = EYEBALLS.iter().flat_map(|r| r.clone()).fold(0.0, |a, i| a + f.pos[i].x) / (EYEBALLS[0].len() + EYEBALLS[1].len()) as f32;
    let jaw_y = { let v: Vec<f32> = SKIN.filter(|&i| ict.neutral[i].y > -0.075 && ict.neutral[i].y < -0.065).map(|i| f.pos[i].y).collect(); v.iter().sum::<f32>() / v.len().max(1) as f32 };
    let neck_cut = skin_ids.iter().fold(f32::MAX, |a, &i| a.min(f.pos[i as usize].y));
    let near_ict = nearest_index(&f.pos, &skin_ids, 0.01 * upm);
    let covered: Vec<bool> = (0..pos.len()).map(|i| {
        if i >= gen_n { return false; }
        if hw[i] + nw[i] < 0.3 { return false; }
        let l = 0.2126 * srgb[i][0] + 0.7152 * srgb[i][1] + 0.0722 * srgb[i][2];
        let d = near_ict(pos[i]).map_or(f32::MAX, |x| x.1);
        if hw[i] > 0.5 && l < 0.22 && pos[i].y > jaw_y { return true; } // the generated hair lump: replaced by cards
        if pos[i].y < neck_cut + 0.01 * upm { return false; }
        if pos[i].y < jaw_y { return hw[i] > 0.5 && d < 0.03 * upm; } // the ICT neck sits just outside the generated neck: no cut, no sawtooth
        if pos[i].y < brow_y && (l > 0.24 || (pos[i].x - eye_cx).abs() < 0.045 * upm) { return d < 0.045 * upm; }
        d < 0.012 * upm && (l > 0.24 || d < 0.004 * upm)
    }).collect();
    let mut out_idx = vec![]; let mut removed = 0;
    let ict_only = std::env::var("SAILOR_HEAD_DEBUG").as_deref() == Ok("ict");
    for t in idx.chunks(3) {
        let any = t.iter().any(|&k| covered[k as usize]); let all = t.iter().all(|&k| covered[k as usize]);
        let cy = t.iter().map(|&k| pos[k as usize].y).sum::<f32>() / 3.0;
        if ict_only || all || (any && cy > jaw_y) { removed += 1; } else { out_idx.extend_from_slice(t); } }
    let base = pos.len() as u32;
    // non-skin parts index the per-vertex copies; skin triangles get UV-split duplicates appended after them
    for t in ict.tris.chunks(3) { if t.iter().all(|&k| keep_ict[k as usize] && !SKIN.contains(&(k as usize))) { out_idx.extend(t.iter().map(|k| k + base)); } }
    let ecoord = eye_coords(&f.pos, Vec3::Z);
    let mut a = Assembled { pos: pos.to_vec(), uv: uv.to_vec(), idx: out_idx, region: region.to_vec(), mats: vec![mat::GENERATED; pos.len()], cols: vec![[1.0; 3]; pos.len()],
        skin: skin.to_vec(), eyes: vec![], fit_rms_mm: f.rms / upm * 1000.0, removed_tris: removed, target_points: target.len(),
        hair_cards: 0, tone_ratio: Vec3::ONE, hair_color: Vec3::ZERO, skin_tone: Vec3::splat(0.4),
        maps: { let l = median.dot(Vec3::new(0.2126, 0.7152, 0.0722)); let tone = Vec3::splat(l).lerp(median, 0.75) * 1.05;
            let t0 = std::time::Instant::now(); let m = crate::skin_maps::bake(&ict.neutral, &ict.uv_tris.iter().filter(|t| t.iter().all(|c| SKIN.contains(&(c.0 as usize)))).cloned().collect::<Vec<_>>(), tone, 7, 2048);
            eprintln!("skin maps baked 4096x2048 in {:.1}s", t0.elapsed().as_secs_f32()); m } };
    for i in 0..n_ict {
        a.pos.push(f.pos[i]); a.uv.push(ecoord[i]); a.region.push(0.0); a.mats.push(mats_ict[i]); a.cols.push(cols_ict[i]); a.skin.push(ict_skin[i]);
        if EYEBALLS.iter().any(|r| r.contains(&i)) { a.eyes.push(base as usize + i); }
    }
    let mut dup: HashMap<(u32, u32, u32), u32> = HashMap::new();
    for t in &ict.uv_tris { if !t.iter().all(|c| SKIN.contains(&(c.0 as usize)) && keep_ict[c.0 as usize]) { continue; }
        for c in t { let key = (c.0, (c.1[0] * 1e6) as u32, (c.1[1] * 1e6) as u32);
            let id = *dup.entry(key).or_insert_with(|| { let i = c.0 as usize; a.pos.push(f.pos[i]); a.uv.push([c.1[0] * 0.5, 1.0 - c.1[1]]); a.region.push(1.0);
                a.mats.push(mat::SKIN); a.cols.push([scalp_weight(ict.neutral[i]), 1.0, 0.0]); a.skin.push(ict_skin[i]); (a.pos.len() - 1) as u32 });
            a.idx.push(id); } }
    { let l = median.dot(Vec3::new(0.2126, 0.7152, 0.0722)); let tone = Vec3::splat(l).lerp(median, 0.75) * 1.05;
      let mut body: Vec<Vec3> = (0..gen_n).filter(|&i| hw[i] < 0.3 && region[i] > 0.6 && is_skin(srgb[i])).map(|i| lin(srgb[i])).collect();
      body.sort_by(|a, b| a.length().partial_cmp(&b.length()).unwrap());
      a.skin_tone = tone;
      if !body.is_empty() { let bm = body[body.len() / 2]; a.tone_ratio = (tone / bm.max(Vec3::splat(1e-3))).clamp(Vec3::splat(0.5), Vec3::splat(1.8)); } }
    // hair cards from the scalp under the generated hair volume
    let eye_y = brow_y - 0.015 * upm;
    let fn_ict = crate::hero_render::welded_normals(&f.pos, &ict.tris);
    let mut stris = vec![]; let mut snrm = vec![];
    for t in ict.tris.chunks(3) { let (x, y, z) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if !(SKIN.contains(&x) && SKIN.contains(&y) && SKIN.contains(&z)) { continue; }
        let nc = (ict.neutral[x] + ict.neutral[y] + ict.neutral[z]) / 3.0; if scalp_weight(nc) < 0.5 { continue; } let _ = eye_y;
        stris.push([f.pos[x], f.pos[y], f.pos[z]]); snrm.push([fn_ict[x], fn_ict[y], fn_ict[z]]); }
    let hair_lin = { let mut l: Vec<Vec3> = hair_ids.iter().map(|&i| lin(srgb[i as usize])).collect(); l.sort_by(|a, b| a.length().partial_cmp(&b.length()).unwrap()); if l.is_empty() { Vec3::new(0.03, 0.02, 0.015) } else { l[l.len() / 2] } };
    let root_thick = |p: Vec3| -> Option<f32> { Some(under_hair(p).unwrap_or(0.03 * upm)) };
    let cards = crate::hair_cards::grow(&stris, &snrm, &root_thick, upm, 6500, 11);
    let head_bone = head as u16; let hb = base + 0; let _ = hb;
    let cb = a.pos.len() as u32;
    for k in 0..cards.pos.len() { a.pos.push(cards.pos[k]); a.uv.push(cards.uv[k]); a.region.push(0.0); a.mats.push(mat::HAIR); a.cols.push(cards.tangent[k].into()); a.skin.push([(head_bone, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]); }
    a.idx.extend(cards.idx.iter().map(|i| i + cb));
    a.hair_cards = cards.pos.len() / 22; a.hair_color = hair_lin;
    a
}
