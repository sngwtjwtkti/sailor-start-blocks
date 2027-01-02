//! Hair cards grown from the fitted head's scalp to fill the generated character's hair volume, plus the card texture atlas.
//! Roots are area-sampled on the scalp skin under the generated hair; each card follows a curled centreline whose length
//! comes from the local hair thickness, tapers toward the tip, and samples one of 8 strand-clump columns of the atlas.
//! Atlas: RGB strand albedo (root darkening, per-strand hue jitter, lighter tips), A coverage. Card vertices carry the
//! strand tangent so the renderer can shade with an anisotropic two-lobe hair model.
use glam::{Vec2, Vec3};

fn hsh(a: u32, b: u32) -> f32 { let mut v = a.wrapping_mul(0x8da6b343) ^ b.wrapping_mul(0xd8163841); v ^= v >> 13; v = v.wrapping_mul(0x5bd1e995); v ^= v >> 15; (v & 0xffffff) as f32 / 16777216.0 }

pub const COLUMNS: u32 = 8;

pub fn atlas(base: Vec3, size: u32, seed: u32) -> image::RgbaImage {
    let mut img = image::RgbaImage::new(size, size);
    let colw = size / COLUMNS;
    let enc = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
    for col in 0..COLUMNS {
        let strands = 14;
        let mut cov = vec![0.0f32; (colw * size) as usize]; let mut alb = vec![Vec3::ZERO; (colw * size) as usize];
        for s in 0..strands {
            let x0 = 0.12 + 0.76 * hsh(col * 97 + s, seed); let amp = 0.03 + 0.05 * hsh(s, col + seed * 3); let freq = 3.0 + 5.0 * hsh(s + 11, col);
            let ph = hsh(s + 5, col + 7) * 6.28; let len = 0.75 + 0.25 * hsh(s + 3, col + 1); let thick = 0.010 + 0.008 * hsh(s + 9, col);
            let tint = 0.8 + 0.4 * hsh(s + 21, col + 2);
            for y in 0..size { let v = y as f32 / size as f32; if v > len { break; }
                let xc = x0 + amp * (v * freq * 6.28 + ph).sin(); let taper = 1.0 - (v / len).powf(3.0);
                let half = thick * (0.35 + 0.65 * taper);
                let px0 = ((xc - half * 2.0) * colw as f32).floor().max(0.0) as u32; let px1 = (((xc + half * 2.0) * colw as f32).ceil() as u32).min(colw - 1);
                for x in px0..=px1 { let u = (x as f32 + 0.5) / colw as f32; let d = (u - xc).abs() / half;
                    let a = (1.0 - d).clamp(0.0, 1.0); if a <= 0.0 { continue; }
                    let i = (y * colw + x) as usize; let shade = (0.55 + 0.45 * v) * tint * (0.85 + 0.3 * (1.0 - d));
                    let c = base * shade * 0.8;
                    alb[i] = if cov[i] > 0.0 { alb[i] * (1.0 - a) + c * a } else { c }; cov[i] = cov[i] + a * (1.0 - cov[i]); }
            }
        }
        for y in 0..size { for x in 0..colw { let i = (y * colw + x) as usize; let c = if cov[i] > 0.0 { alb[i] } else { base * 0.6 };
            img.put_pixel(col * colw + x, y, image::Rgba([enc(c.x), enc(c.y), enc(c.z), (cov[i].clamp(0.0, 1.0) * 255.0) as u8])); } }
    }
    img
}

pub struct Cards { pub pos: Vec<Vec3>, pub uv: Vec<[f32; 2]>, pub tangent: Vec<Vec3>, pub idx: Vec<u32>, pub root_of: Vec<usize> }

/// `scalp`: (position, normal, owning ICT vertex) samples; `hair_pts`: generated hair surface points; units in raw mesh units.
pub fn grow(scalp_tris: &[[Vec3; 3]], scalp_n: &[[Vec3; 3]], under_hair: &dyn Fn(Vec3) -> Option<f32>, upm: f32, count: usize, seed: u32) -> Cards {
    // area-weighted root sampling
    let areas: Vec<f32> = scalp_tris.iter().map(|t| (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5).collect();
    let total: f32 = areas.iter().sum(); let mut cdf = vec![]; let mut acc = 0.0; for a in &areas { acc += a / total; cdf.push(acc); }
    let mut c = Cards { pos: vec![], uv: vec![], tangent: vec![], idx: vec![], root_of: vec![] };
    let segs = 10;
    let mut made = 0; let mut tries = 0;
    while made < count && tries < count * 6 {
        tries += 1;
        let r = hsh(tries as u32, seed); let ti = cdf.partition_point(|x| *x < r).min(scalp_tris.len() - 1);
        let (mut a, mut b) = (hsh(tries as u32, seed + 1), hsh(tries as u32, seed + 2)); if a + b > 1.0 { a = 1.0 - a; b = 1.0 - b; }
        let t = scalp_tris[ti]; let nn = scalp_n[ti];
        let root = t[0] + (t[1] - t[0]) * a + (t[2] - t[0]) * b;
        let n = (nn[0] * (1.0 - a - b) + nn[1] * a + nn[2] * b).normalize_or_zero();
        let Some(thick) = under_hair(root) else { continue };
        let height = (thick * 1.3).clamp(0.028 * upm, 0.065 * upm);
        let (t1, t2) = n.any_orthonormal_pair();
        let rc = (0.0035 + 0.003 * hsh(tries as u32, seed + 3)) * upm; let period = (0.010 + 0.006 * hsh(tries as u32, seed + 4)) * upm;
        let ph = hsh(tries as u32, seed + 5) * 6.283; let spin = if hsh(tries as u32, seed + 6) > 0.5 { 1.0 } else { -1.0 };
        let length = height * 1.35; let lean = (Vec3::new(0.0, -1.0, 0.0) - n * n.y).normalize_or_zero() * 0.25;
        let pts: Vec<Vec3> = (0..=segs).map(|k| { let s = k as f32 / segs as f32; let ang = ph + spin * s * length / period * 6.283;
            let rad = rc * (s / 0.2).min(1.0);
            root + (n + lean * s).normalize() * (height * s) + (t1 * ang.cos() + t2 * ang.sin()) * rad }).collect();
        let col = (hsh(tries as u32, seed + 7) * COLUMNS as f32).floor().min(COLUMNS as f32 - 1.0);
        let width = (0.006 + 0.004 * hsh(tries as u32, seed + 8)) * upm;
        let side0 = (t1 * (hsh(tries as u32, seed + 9) * 6.28).cos() + t2 * (hsh(tries as u32, seed + 9) * 6.28).sin()).normalize();
        let base = c.pos.len() as u32;
        for k in 0..=segs { let s = k as f32 / segs as f32;
            let tan = (pts[(k + 1).min(segs)] - pts[k.saturating_sub(1)]).normalize_or_zero();
            let side = (side0 - tan * side0.dot(tan)).normalize_or_zero(); let w = width * (1.0 - 0.6 * s);
            for e in [-0.5f32, 0.5] { c.pos.push(pts[k] + side * w * e); c.uv.push([(col + 0.5 + e * 0.98) / COLUMNS as f32, s * 0.98]); c.tangent.push(tan); c.root_of.push(made); }
        }
        for k in 0..segs as u32 { let i = base + k * 2; c.idx.extend([i, i + 1, i + 2, i + 1, i + 3, i + 2]); }
        made += 1;
    }
    c
}

pub fn _unused(_: Vec2) {}
