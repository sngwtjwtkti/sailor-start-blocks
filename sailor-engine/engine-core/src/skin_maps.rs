//! Procedural AAA skin texture set for the ICT head topology, baked in its UV layout (two tiles, u in [0,2)):
//! albedo (sRGB) and a packed detail map (R height, G roughness, B cavity). Every feature is defined in the neutral head's
//! 3D space (metres, +Z forward) from landmarks measured on the mesh, so the maps have no UV seams and work for any fitted
//! identity: multi-scale pores (larger on the nose and cheeks, none on the lips), forehead lines, crow's feet, lower-lid lines,
//! vertical lip lines, haemoglobin redness (cheeks, nose, ears, lips), under-eye tint, freckles, mottling and strand-drawn brows.
//! Deterministic: the same seed and tone always give the same maps.
use glam::{Vec2, Vec3};

pub struct Landmarks { pub eye_l: Vec3, pub eye_r: Vec3, pub nose_tip: Vec3, pub mouth: Vec3, pub mouth_half_w: f32 }

pub fn landmarks(neutral: &[Vec3]) -> Landmarks {
    use crate::head_swap::{EYEBALLS, MOUTH, SKIN};
    let c = |r: std::ops::Range<usize>| r.clone().fold(Vec3::ZERO, |a, i| a + neutral[i]) / r.len() as f32;
    let (e0, e1) = (c(EYEBALLS[0].clone()), c(EYEBALLS[1].clone()));
    let nose_tip = SKIN.map(|i| neutral[i]).filter(|p| p.x.abs() < 0.01).fold(Vec3::new(0.0, 0.0, f32::MIN), |a, p| if p.z > a.z { p } else { a });
    // the mouth socket's front rim is the inner lip line
    let zmax = MOUTH.map(|i| neutral[i].z).fold(f32::MIN, f32::max);
    let rim: Vec<Vec3> = MOUTH.map(|i| neutral[i]).filter(|p| p.z > zmax - 0.012).collect();
    let mouth = rim.iter().fold(Vec3::ZERO, |a, p| a + *p) / rim.len() as f32;
    let mouth_half_w = rim.iter().map(|p| p.x.abs()).fold(0.0, f32::max);
    Landmarks { eye_l: if e0.x > 0.0 { e0 } else { e1 }, eye_r: if e0.x > 0.0 { e1 } else { e0 }, nose_tip, mouth, mouth_half_w }
}

fn hash(p: [i32; 3], seed: u32) -> u32 {
    let mut h = (p[0] as u32).wrapping_mul(0x8da6b343) ^ (p[1] as u32).wrapping_mul(0xd8163841) ^ (p[2] as u32).wrapping_mul(0xcb1ab31f) ^ seed.wrapping_mul(0x9e3779b9);
    h ^= h >> 13; h = h.wrapping_mul(0x5bd1e995); h ^= h >> 15; h
}
fn h01(p: [i32; 3], seed: u32, k: u32) -> f32 { (hash(p, seed.wrapping_add(k * 7919)) & 0xffffff) as f32 / 16777216.0 }

/// Distance to the nearest feature point and that point's random id, cell size `c` metres.
fn worley(p: Vec3, c: f32, seed: u32) -> (f32, f32) {
    let q = p / c; let b = q.floor();
    let mut best = (f32::MAX, 0.0);
    for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
        let cell = [b.x as i32 + dx, b.y as i32 + dy, b.z as i32 + dz];
        let f = Vec3::new(cell[0] as f32 + h01(cell, seed, 0), cell[1] as f32 + h01(cell, seed, 1), cell[2] as f32 + h01(cell, seed, 2));
        let d = (f - q).length(); if d < best.0 { best = (d, h01(cell, seed, 3)); }
    } } }
    (best.0 * c, best.1)
}
fn vnoise(p: Vec3, seed: u32) -> f32 {
    let b = p.floor(); let f = p - b; let w = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let g = |x: i32, y: i32, z: i32| h01([b.x as i32 + x, b.y as i32 + y, b.z as i32 + z], seed, 9);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(l(g(0, 0, 0), g(1, 0, 0), w.x), l(g(0, 1, 0), g(1, 1, 0), w.x), w.y), l(l(g(0, 0, 1), g(1, 0, 1), w.x), l(g(0, 1, 1), g(1, 1, 1), w.x), w.y), w.z)
}
fn fbm(p: Vec3, seed: u32) -> f32 { let mut a = 0.0; let mut amp = 0.5; let mut q = p; for o in 0..4 { a += vnoise(q, seed + o) * amp; q *= 2.03; amp *= 0.5; } a }
fn gauss(d: f32, s: f32) -> f32 { (-(d * d) / (2.0 * s * s)).exp() }
fn smooth(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

pub struct Texel { pub albedo: Vec3, pub height: f32, pub rough: f32 }

/// Evaluate the skin at neutral-space point `p` (metres). `tone` is the linear base albedo.
pub fn shade(p: Vec3, lm: &Landmarks, tone: Vec3, seed: u32) -> Texel {
    let ax = p.x.abs(); let side_eye = if p.x > 0.0 { lm.eye_l } else { lm.eye_r };
    let front = smooth(0.0, 0.04, p.z);
    // ---- regions
    let lip_dy = p.y - lm.mouth.y; let lip_h = if lip_dy > 0.0 { 0.0085 } else { 0.0105 };
    let lip_e = (p.x / (lm.mouth_half_w * 1.08)).powi(2) + (lip_dy / lip_h).powi(2);
    let lips = (1.0 - smooth(0.75, 1.05, lip_e)) * smooth(lm.mouth.z - 0.03, lm.mouth.z - 0.01, p.z);
    let nose = gauss(Vec2::new(p.x, p.y - lm.nose_tip.y).length(), 0.012) * front;
    let cheek = gauss(Vec2::new(ax - 0.042, p.y - (lm.nose_tip.y + 0.002)).length(), 0.016) * front;
    let brow_y = side_eye.y + 0.018;
    let forehead = smooth(brow_y + 0.006, brow_y + 0.016, p.y) * front * (1.0 - smooth(0.05, 0.07, ax));
    let eye_d = Vec2::new(p.x - side_eye.x, p.y - side_eye.y).length();
    let lids = gauss(eye_d, 0.011) * front;
    let under_eye = gauss(Vec2::new(p.x - side_eye.x, p.y - (side_eye.y - 0.013)).length(), 0.008) * front;
    let ears = smooth(0.062, 0.072, ax) * (1.0 - smooth(0.0, 0.03, p.z.abs() - 0.02));
    let tzone = (forehead * (1.0 - smooth(0.02, 0.045, ax))).max(nose);
    // ---- pores: two Worley scales, density by region
    let pore_c = 0.00045 * (1.0 + 0.45 * nose + 0.25 * cheek - 0.35 * lids);
    let (d1, id1) = worley(p, pore_c, seed);
    let pore = (1.0 - smooth(0.0, pore_c * 0.38, d1)) * (0.6 + 0.4 * id1);
    let (d2, _) = worley(p * 1.7, 0.00028, seed + 1);
    let fine = 1.0 - smooth(0.0, 0.00009, d2 / 1.7);
    let pore_w = (1.0 - lips) * (1.0 - 0.6 * lids);
    let mut h = -(pore * 0.9 + fine * 0.35) * pore_w;
    // micro relief everywhere (cross-hatched skin texture)
    h += (vnoise(p * 9000.0, seed + 2) - 0.5) * 0.25 + (vnoise(Vec3::new(p.x * 3000.0, p.y * 14000.0, p.z * 3000.0), seed + 3) - 0.5) * 0.15;
    // forehead lines
    let fl = (std::f32::consts::PI * (p.y - brow_y) / 0.0075 + 3.0 * fbm(p * 60.0, seed + 4)).sin().abs();
    h -= (1.0 - smooth(0.0, 0.22, fl)) * forehead * 0.28 * smooth(0.25, 0.65, fbm(p * 30.0, seed + 5));
    // crow's feet: radial lines from the outer eye corner
    let corner = Vec2::new(side_eye.x + p.x.signum() * 0.017, side_eye.y - 0.002); let cv = Vec2::new(p.x, p.y) - corner;
    let cr = cv.length(); let ca = cv.y.atan2(cv.x * p.x.signum());
    let cf = ((ca * 9.0 + 2.0 * fbm(p * 80.0, seed + 6)).sin()).abs();
    h -= (1.0 - smooth(0.0, 0.25, cf)) * smooth(0.003, 0.006, cr) * (1.0 - smooth(0.012, 0.022, cr)) * (ca.abs() < 1.1) as i32 as f32 * front * 0.22;
    // lower-lid lines
    let ul = (std::f32::consts::PI * (p.y - side_eye.y) / 0.0022).sin().abs();
    h -= (1.0 - smooth(0.0, 0.2, ul)) * under_eye * 0.25;
    // vertical lip lines
    let ll = (std::f32::consts::PI * p.x / 0.0011 + 2.0 * fbm(p * 400.0, seed + 7)).sin().abs();
    h -= (1.0 - smooth(0.0, 0.3, ll)) * lips * 0.7;
    // ---- brows: strands along a growth field (up-and-out medially, lateral further out)
    let bt = ((ax - 0.008) / 0.05).clamp(0.0, 1.0);
    let byc = side_eye.y + 0.020 + 0.009 * (std::f32::consts::PI * bt.powf(0.8)).sin() - 0.004 * bt;
    let bhalf = 0.0052 * (1.0 - 0.55 * bt) + 0.0012;
    let in_brow = if p.z > 0.05 && ax > 0.006 && ax < 0.06 { (1.0 - ((p.y - byc).abs() / bhalf).min(1.5)).max(0.0) } else { 0.0 };
    let mut brow = 0.0;
    if in_brow > 0.0 {
        let ang = 1.2 - 1.0 * bt; // medial hairs point up, lateral hairs sweep sideways
        let dir = Vec2::new(ang.cos() * p.x.signum(), ang.sin()); let perp = Vec2::new(-dir.y, dir.x);
        let q = Vec2::new(p.x, p.y); let across = q.dot(perp) / 0.00024; let along = q.dot(dir) / 0.004;
        let lane = across.floor(); let jitter = h01([lane as i32, (along + h01([lane as i32, 0, 0], seed, 11) * 3.0).floor() as i32, 0], seed, 12);
        let strand = (1.0 - smooth(0.2, 0.45, (across.rem_euclid(1.0) - 0.5).abs())) * (jitter > 0.12) as i32 as f32;
        brow = (strand * smooth(0.0, 0.35, in_brow) + 0.35 * smooth(0.0, 0.6, in_brow)).min(1.0) * (1.0 - smooth(0.85, 1.0, bt)).max(0.0) * smooth(0.0, 0.08, bt + 0.02);
        h += brow * 0.6;
    }
    // ---- albedo: tone, mottling, haemoglobin, melanin features
    let mottle = fbm(p * 120.0, seed + 8) - 0.5;
    let mut a = tone * (1.0 + mottle * 0.10) * (1.0 + (fbm(p * 600.0, seed + 9) - 0.5) * 0.06);
    let red = (cheek * 0.55 + nose * 0.5 + ears * 0.6 + gauss(Vec2::new(p.x, p.y - (lm.mouth.y - 0.03)).length(), 0.012) * 0.2 + lids * 0.25).min(1.0);
    a = a.lerp(a * Vec3::new(1.12, 0.78, 0.80), red * 0.6);
    a = a.lerp(a * Vec3::new(0.86, 0.80, 0.92), under_eye * 0.45);
    a = a.lerp(tone * Vec3::new(1.02, 0.52, 0.52) * (0.92 + mottle * 0.1), lips * 0.85);
    // freckles across nose and cheekbones
    let (fd, fid) = worley(p, 0.0026, seed + 10);
    let fr = (1.0 - smooth(0.0002, 0.0007 + 0.0004 * fid, fd)) * (fid > 0.55) as i32 as f32 * (nose * 0.9 + cheek * 0.8).min(1.0);
    a = a.lerp(a * Vec3::new(0.72, 0.58, 0.48), fr * 0.55);
    a *= 1.0 - 0.07 * pore * pore_w;
    a = a.lerp(Vec3::new(0.016, 0.010, 0.007), brow * 0.95);
    // ---- roughness
    let rough = (0.5 - 0.1 * tzone - 0.16 * lips + 0.06 * pore + 0.15 * brow + (fbm(p * 200.0, seed + 13) - 0.5) * 0.06).clamp(0.25, 0.75);
    Texel { albedo: a, height: h, rough }
}

pub struct Maps { pub albedo: image::RgbaImage, pub detail: image::RgbaImage }

/// Bake the maps over the skin triangles. `uv_tris` gives (vertex, uv) per corner; uv u spans two tiles [0,2).
pub fn bake(neutral: &[Vec3], tris: &[[(u32, [f32; 2]); 3]], tone: Vec3, seed: u32, h: u32) -> Maps {
    let lm = landmarks(neutral);
    bake_with(neutral, tris, 2, h, tone, &move |p| shade(p, &lm, tone, seed))
}

/// Bake any shading function over UV triangles; `tiles` = horizontal UV tiles packed side by side.
pub fn bake_with(neutral: &[Vec3], tris: &[[(u32, [f32; 2]); 3]], tiles: u32, h: u32, tone: Vec3, shade_fn: &(dyn Fn(Vec3) -> Texel + Sync)) -> Maps {
    let w = h * tiles;
    let mut pos = vec![Vec3::NAN; (w * h) as usize];
    for t in tris {
        let px: Vec<Vec2> = t.iter().map(|(_, uv)| Vec2::new(uv[0] / tiles as f32 * w as f32, (1.0 - uv[1]) * h as f32)).collect();
        let (x0, x1) = (px.iter().map(|p| p.x).fold(f32::MAX, f32::min).floor().max(0.0) as u32, px.iter().map(|p| p.x).fold(f32::MIN, f32::max).ceil().min(w as f32 - 1.0) as u32);
        let (y0, y1) = (px.iter().map(|p| p.y).fold(f32::MAX, f32::min).floor().max(0.0) as u32, px.iter().map(|p| p.y).fold(f32::MIN, f32::max).ceil().min(h as f32 - 1.0) as u32);
        let d = (px[1] - px[0]).perp_dot(px[2] - px[0]); if d.abs() < 1e-12 { continue; }
        for y in y0..=y1 { for x in x0..=x1 {
            let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let b1 = (q - px[0]).perp_dot(px[2] - px[0]) / d; let b2 = (px[1] - px[0]).perp_dot(q - px[0]) / d;
            let b0 = 1.0 - b1 - b2;
            if b0 < -1e-4 || b1 < -1e-4 || b2 < -1e-4 { continue; }
            pos[(y * w + x) as usize] = neutral[t[0].0 as usize] * b0 + neutral[t[1].0 as usize] * b1 + neutral[t[2].0 as usize] * b2;
        } }
    }
    // dilate positions into the gutters so mip filtering never pulls in background
    for _ in 0..6 { let p0 = pos.clone(); for y in 1..h - 1 { for x in 1..w - 1 { let i = (y * w + x) as usize; if p0[i].is_nan() {
        for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] { let j = ((y as i32 + dy) as u32 * w + (x as i32 + dx) as u32) as usize; if !p0[j].is_nan() { pos[i] = p0[j]; break; } } } } } }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let rows = (h as usize).div_ceil(threads);
    let texels: Vec<Option<Texel>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|t| { let pos = &pos; s.spawn(move || {
            let r0 = t * rows; let r1 = ((t + 1) * rows).min(h as usize);
            (r0 * w as usize..r1 * w as usize).map(|i| if pos[i].is_nan() { None } else { Some(shade_fn(pos[i])) }).collect::<Vec<_>>() }) }).collect();
        hs.into_iter().flat_map(|x| x.join().unwrap()).collect()
    });
    let mut albedo = image::RgbaImage::new(w, h); let mut detail = image::RgbaImage::new(w, h);
    let enc = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
    // cavity = height minus its local average (box blur of the height field)
    let hraw: Vec<f32> = texels.iter().map(|t| t.as_ref().map_or(0.0, |t| t.height)).collect();
    let blur = |src: &[f32], r: i32| -> Vec<f32> { let mut tmp = vec![0.0; src.len()]; let mut out = vec![0.0; src.len()];
        for y in 0..h as i32 { for x in 0..w as i32 { let mut a = 0.0; let mut n = 0.0; for k in -r..=r { let xx = (x + k).clamp(0, w as i32 - 1); a += src[(y * w as i32 + xx) as usize]; n += 1.0; } tmp[(y * w as i32 + x) as usize] = a / n; } }
        for y in 0..h as i32 { for x in 0..w as i32 { let mut a = 0.0; let mut n = 0.0; for k in -r..=r { let yy = (y + k).clamp(0, h as i32 - 1); a += tmp[(yy * w as i32 + x) as usize]; n += 1.0; } out[(y * w as i32 + x) as usize] = a / n; } }
        out };
    let low = blur(&hraw, 6);
    for (i, t) in texels.iter().enumerate() {
        let (x, y) = ((i as u32) % w, (i as u32) / w);
        match t {
            Some(t) => {
                albedo.put_pixel(x, y, image::Rgba([enc(t.albedo.x), enc(t.albedo.y), enc(t.albedo.z), 255]));
                let cav = (0.5 + (hraw[i] - low[i]) * 0.6).clamp(0.0, 1.0);
                detail.put_pixel(x, y, image::Rgba([((t.height * 0.25 + 0.5).clamp(0.0, 1.0) * 255.0) as u8, (t.rough * 255.0) as u8, (cav * 255.0) as u8, 255]));
            }
            None => { albedo.put_pixel(x, y, image::Rgba([enc(tone.x), enc(tone.y), enc(tone.z), 255])); detail.put_pixel(x, y, image::Rgba([128, 128, 128, 255])); }
        }
    }
    Maps { albedo, detail }
}

/// Body landmarks (metres, same frame as the shaded positions).
pub struct BodyMarks { pub elbows: [Vec3; 2], pub knees: [Vec3; 2], pub knuckles: Vec<Vec3>, pub navel: Vec3, pub chest: [Vec3; 2], pub shoulders: [Vec3; 2], pub tips: Vec<Vec3> }

/// Full-body skin: same tone and skin model as the face, finer pores, cross-hatched micro relief, knee/elbow/knuckle
/// redness and creases, navel dimple, subtle areolae, shoulder freckles, mottling and faint veins on forearms and hands.
pub fn shade_body(p: Vec3, bm: &BodyMarks, tone: Vec3, seed: u32) -> Texel {
    let near = |c: Vec3, r: f32| gauss((p - c).length(), r);
    let joints = bm.elbows.iter().chain(bm.knees.iter()).map(|c| near(*c, 0.035)).fold(0.0f32, f32::max);
    let knuck = bm.knuckles.iter().map(|c| near(*c, 0.009)).fold(0.0f32, f32::max);
    let tips = bm.tips.iter().map(|c| near(*c, 0.008)).fold(0.0f32, f32::max);
    let navel = near(bm.navel, 0.006);
    let areola = bm.chest.iter().map(|c| near(*c, 0.013)).fold(0.0f32, f32::max);
    let shoulder = bm.shoulders.iter().map(|c| near(*c, 0.08)).fold(0.0f32, f32::max);
    let (d1, id1) = worley(p, 0.0006, seed + 20);
    let pore = (1.0 - smooth(0.0, 0.00018, d1)) * (0.5 + 0.5 * id1);
    let mut h = -pore * 0.55;
    h += (vnoise(p * 7000.0, seed + 21) - 0.5) * 0.3 + (vnoise(Vec3::new(p.x * 2500.0, p.y * 9000.0, p.z * 2500.0), seed + 22) - 0.5) * 0.2;
    // joint creases (horizontal folds across elbows/knees/knuckles)
    let crease = (1.0 - smooth(0.0, 0.25, (std::f32::consts::PI * p.y / 0.0035 + 2.0 * fbm(p * 90.0, seed + 23)).sin().abs())) * (joints * 0.8 + knuck);
    h -= crease * 0.7; h -= navel * 2.5;
    let mottle = fbm(p * 60.0, seed + 24) - 0.5;
    let mut a = tone * (1.0 + mottle * 0.09) * (1.0 + (fbm(p * 500.0, seed + 25) - 0.5) * 0.05);
    a = a.lerp(a * Vec3::new(1.12, 0.80, 0.80), (joints * 0.45 + knuck * 0.5 + tips * 0.45).min(1.0));
    a = a.lerp(a * Vec3::new(0.78, 0.6, 0.55), areola * 0.5);
    a *= 1.0 - navel * 0.4;
    let vein = (1.0 - smooth(0.0, 0.04, (fbm(p * 70.0, seed + 26) - 0.5).abs())) * 0.25;
    a = a.lerp(a * Vec3::new(0.85, 0.9, 1.08), vein * (1.0 - joints));
    let (fd, fid) = worley(p, 0.004, seed + 27);
    let fr = (1.0 - smooth(0.0003, 0.0009, fd)) * (fid > 0.6) as i32 as f32 * shoulder;
    a = a.lerp(a * Vec3::new(0.75, 0.6, 0.5), fr * 0.45);
    a *= 1.0 - 0.05 * pore;
    let rough = (0.55 + 0.06 * pore - 0.1 * tips + (fbm(p * 150.0, seed + 28) - 0.5) * 0.06).clamp(0.3, 0.8);
    Texel { albedo: a, height: h, rough }
}
