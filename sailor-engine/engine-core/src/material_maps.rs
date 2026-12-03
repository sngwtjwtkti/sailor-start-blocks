//! Material maps for an AI-generated character's own texture atlas (clothes, boots, straps, bare skin):
//! * per-vertex de-lighting factor (regional / local luminance ratio over the mesh) that removes the generator's baked
//!   fold shading, since the renderer adds its own lighting and AO;
//! * a skin tone transfer so generated hands/neck match the swapped head;
//! * a packed material map in the atlas: R relief (high-passed albedo detail), G roughness, B class
//!   (0 fabric, 85 leather, 170 skin, 255 hair), A sheen.
use glam::{Vec2, Vec3};
use std::collections::HashMap;

pub const FABRIC: u8 = 0; pub const LEATHER: u8 = 85; pub const SKIN: u8 = 170; pub const HAIR: u8 = 255;

fn srgb(tex: &image::RgbaImage, uv: [f32; 2]) -> [f32; 3] {
    let (w, h) = tex.dimensions(); let p = tex.get_pixel(((uv[0].rem_euclid(1.0)) * w as f32) as u32 % w, ((uv[1].rem_euclid(1.0)) * h as f32) as u32 % h);
    [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]
}
fn lum(c: [f32; 3]) -> f32 { 0.2126 * c[0].powf(2.2) + 0.7152 * c[1].powf(2.2) + 0.0722 * c[2].powf(2.2) }

/// Per-vertex class from bone region + colour.
pub fn vertex_class(bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]], cols: &[[f32; 3]], head_w: &[f32], bare: &[f32]) -> Vec<u8> {
    let feet: Vec<bool> = bones.iter().map(|b| { let n = b.name.to_lowercase(); n.contains("foot") || n.contains("toe") || n.contains("ball") }).collect();
    (0..cols.len()).map(|i| {
        let fw: f32 = skin[i].iter().map(|(j, w)| if feet[*j as usize] { *w } else { 0.0 }).sum();
        let c = cols[i]; let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        if crate::head_swap::is_skin(c) && fw < 0.3 && bare[i] > 0.6 { SKIN }
        else if head_w[i] > 0.5 && l < 0.22 { HAIR }
        else if fw > 0.4 { LEATHER }
        else if l < 0.22 && c[0] > c[2] * 1.15 && c[0] > c[1] { LEATHER } // dark brown straps, belts, bags
        else { FABRIC }
    }).collect()
}

/// De-lighting factor per vertex: regional luminance / local luminance (welded mesh smoothing), clamped.
pub fn delight(pos: &[Vec3], idx: &[u32], l: &[f32]) -> Vec<f32> {
    let q = |p: Vec3| ((p.x * 20000.0).round() as i64, (p.y * 20000.0).round() as i64, (p.z * 20000.0).round() as i64);
    let mut weld: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let rep: Vec<usize> = pos.iter().enumerate().map(|(i, p)| *weld.entry(q(*p)).or_insert(i)).collect();
    let mut adj: Vec<Vec<u32>> = vec![vec![]; pos.len()];
    for t in idx.chunks(3) { for k in 0..3 { let (a, b) = (rep[t[k] as usize], rep[t[(k + 1) % 3] as usize]); if a != b { adj[a].push(b as u32); adj[b].push(a as u32); } } }
    let smooth = |src: &[f32], it: usize| { let mut v = src.to_vec(); for _ in 0..it { let v0 = v.clone(); for i in 0..v.len() { if rep[i] != i || adj[i].is_empty() { continue; }
        v[i] = (v0[i] + adj[i].iter().map(|&j| v0[j as usize]).sum::<f32>()) / (adj[i].len() + 1) as f32; } } v };
    let mut lr = vec![0.0; pos.len()]; for i in 0..pos.len() { lr[rep[i]] = l[i]; }
    let local = smooth(&lr, 6); let regional = smooth(&lr, 160);
    (0..pos.len()).map(|i| { let r = rep[i]; (regional[r] / local[r].max(1e-4)).clamp(0.78, 1.3).powf(0.7) }).collect()
}

/// Rasterise the material map over the atlas. `vclass` per vertex; `size` output resolution.
pub fn bake(uv: &[[f32; 2]], idx: &[u32], vclass: &[u8], tex: &image::RgbaImage, size: u32) -> image::RgbaImage {
    let mut cls = vec![255u16; (size * size) as usize]; // 255+ = empty
    for t in idx.chunks(3) {
        let px: Vec<Vec2> = t.iter().map(|&k| Vec2::new(uv[k as usize][0].rem_euclid(1.0) * size as f32, uv[k as usize][1].rem_euclid(1.0) * size as f32)).collect();
        let d = (px[1] - px[0]).perp_dot(px[2] - px[0]); if d.abs() < 1e-9 { continue; }
        let (x0, x1) = (px.iter().map(|p| p.x).fold(f32::MAX, f32::min).floor().max(0.0) as u32, px.iter().map(|p| p.x).fold(f32::MIN, f32::max).ceil().min(size as f32 - 1.0) as u32);
        let (y0, y1) = (px.iter().map(|p| p.y).fold(f32::MAX, f32::min).floor().max(0.0) as u32, px.iter().map(|p| p.y).fold(f32::MIN, f32::max).ceil().min(size as f32 - 1.0) as u32);
        if x1 < x0 || y1 < y0 || (x1 - x0) > size / 2 { continue; }
        for y in y0..=y1 { for x in x0..=x1 { let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let b1 = (q - px[0]).perp_dot(px[2] - px[0]) / d; let b2 = (px[1] - px[0]).perp_dot(q - px[0]) / d; let b0 = 1.0 - b1 - b2;
            if b0 < -0.02 || b1 < -0.02 || b2 < -0.02 { continue; }
            // majority class of the triangle's corners, weighted by barycentrics
            let k = if b0 >= b1 && b0 >= b2 { 0 } else if b1 >= b2 { 1 } else { 2 };
            cls[(y * size + x) as usize] = vclass[t[k] as usize] as u16; } }
    }
    // luminance + high-pass relief from the albedo at this resolution
    let small = image::imageops::resize(tex, size, size, image::imageops::FilterType::Triangle);
    let l: Vec<f32> = small.pixels().map(|p| lum([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]).powf(0.5)).collect();
    let blur = |src: &[f32], r: i32| -> Vec<f32> { let n = size as i32; let mut tmp = vec![0.0; src.len()]; let mut out = vec![0.0; src.len()];
        for y in 0..n { let mut acc = 0.0; for k in -r..=r { acc += src[(y * n + k.clamp(0, n - 1)) as usize]; }
            for x in 0..n { tmp[(y * n + x) as usize] = acc / (2 * r + 1) as f32; acc += src[(y * n + (x + r + 1).min(n - 1)) as usize] - src[(y * n + (x - r).max(0)) as usize]; } }
        for x in 0..n { let mut acc = 0.0; for k in -r..=r { acc += tmp[(k.clamp(0, n - 1) * n + x) as usize]; }
            for y in 0..n { out[(y * n + x) as usize] = acc / (2 * r + 1) as f32; acc += tmp[((y + r + 1).min(n - 1) * n + x) as usize] - tmp[((y - r).max(0) * n + x) as usize]; } }
        out };
    let lo = blur(&l, (size / 512).max(2) as i32);
    let mut out = image::RgbaImage::new(size, size);
    for i in 0..(size * size) as usize {
        let c = if cls[i] > 255 { FABRIC } else { cls[i] as u8 };
        let relief = ((l[i] - lo[i]) * 2.2 + 0.5).clamp(0.0, 1.0);
        let n = l[i];
        let (rough, sheen) = match c { LEATHER => (0.42 + 0.25 * (1.0 - n), 0.05), SKIN => (0.5, 0.0), HAIR => (0.45, 0.0), _ => (0.78 + 0.12 * (0.5 - relief), 0.6) };
        out.put_pixel((i as u32) % size, (i as u32) / size, image::Rgba([(relief * 255.0) as u8, (rough.clamp(0.0, 1.0) * 255.0) as u8, c, (sheen * 255.0) as u8]));
    }
    out
}

pub fn vertex_lum(uv: &[[f32; 2]], tex: &image::RgbaImage) -> (Vec<[f32; 3]>, Vec<f32>) {
    let c: Vec<[f32; 3]> = uv.iter().map(|u| srgb(tex, *u)).collect(); let l = c.iter().map(|x| lum(*x)).collect(); (c, l)
}

/// Weight of each vertex on the head bone and its descendants.
pub fn head_weights(bones: &[crate::anny_import::Bone], skin: &[[(u16, f32); 4]]) -> Vec<f32> {
    let head = bones.iter().position(|b| b.name == "head").unwrap_or(0);
    let in_head: Vec<bool> = (0..bones.len()).map(|mut i| loop { if i == head { break true; } match bones[i].parent { Some(p) => i = p, None => break false } }).collect();
    skin.iter().map(|s| s.iter().map(|(j, w)| if in_head[*j as usize] { *w } else { 0.0 }).sum()).collect()
}
