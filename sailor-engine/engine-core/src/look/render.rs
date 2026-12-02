//! Frame renderer: G-buffer → shadows → SSAO → shading → screen-space subsurface → outlines → bloom → tone map →
//! style post (bands/halftone/hatch/painterly) → supersample resolve → PNG.
use super::noise::*;
use super::raster::*;
use super::scene::*;
use super::shade::*;
use super::style::*;
use glam::{Vec2, Vec3};

#[derive(Clone, Copy)]
pub struct RenderOpts { pub size: usize, pub ss: usize, pub yaw: f32, pub pitch: f32, pub fov: f32, pub face: bool, pub shadow_size: usize }
impl Default for RenderOpts { fn default() -> Self { RenderOpts { size: 900, ss: 2, yaw: 0.5, pitch: 0.08, fov: 26.0, face: false, shadow_size: 2048 } } }

pub struct Image { pub w: usize, pub h: usize, pub rgb: Vec<[f32; 3]> }
impl Image {
    pub fn save_png(&self, path: &str) -> Result<(), String> {
        let mut buf = Vec::with_capacity(self.w * self.h * 3);
        for c in &self.rgb { for k in 0..3 { buf.push((c[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8); } }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb); enc.set_depth(png::BitDepth::Eight);
        enc.write_header().map_err(|e| e.to_string())?.write_image_data(&buf).map_err(|e| e.to_string())
    }
}

fn aces(x: Vec3) -> Vec3 { let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14; ((x * (x * a + Vec3::splat(b))) / (x * (x * c + Vec3::splat(d)) + Vec3::splat(e))).clamp(Vec3::ZERO, Vec3::ONE) }
fn lum(c: Vec3) -> f32 { c.dot(Vec3::new(0.2126, 0.7152, 0.0722)) }
fn v3(a: [f32; 3]) -> Vec3 { Vec3::from(a) }

fn blur_h(src: &[Vec3], w: usize, h: usize, rad: usize, sigma: f32) -> Vec<Vec3> {
    let k: Vec<f32> = (0..=rad).map(|i| (-(i as f32 * i as f32) / (2.0 * sigma * sigma)).exp()).collect(); let norm: f32 = k[0] + 2.0 * k[1..].iter().sum::<f32>();
    let mut out = vec![Vec3::ZERO; w * h];
    for y in 0..h { for x in 0..w { let mut a = src[y * w + x] * k[0]; for i in 1..=rad { let xl = x.saturating_sub(i); let xr = (x + i).min(w - 1); a += (src[y * w + xl] + src[y * w + xr]) * k[i]; } out[y * w + x] = a / norm; } }
    out
}
fn blur_v(src: &[Vec3], w: usize, h: usize, rad: usize, sigma: f32) -> Vec<Vec3> {
    let k: Vec<f32> = (0..=rad).map(|i| (-(i as f32 * i as f32) / (2.0 * sigma * sigma)).exp()).collect(); let norm: f32 = k[0] + 2.0 * k[1..].iter().sum::<f32>();
    let mut out = vec![Vec3::ZERO; w * h];
    for y in 0..h { for x in 0..w { let mut a = src[y * w + x] * k[0]; for i in 1..=rad { let yl = y.saturating_sub(i); let yr = (y + i).min(h - 1); a += (src[yl * w + x] + src[yr * w + x]) * k[i]; } out[y * w + x] = a / norm; } }
    out
}

pub fn render(sc: &Scene, style: &StyleProfile, o: &RenderOpts) -> Image {
    let tt = std::time::Instant::now(); let dbg = crate::envx::var("SAILOR_LOOK_DEBUG").is_ok(); let lap = |n: &str| if dbg { println!("  [{:.1}s] {n}", tt.elapsed().as_secs_f32()); };
    let (w, h) = (o.size * o.ss, o.size * o.ss);
    // character bounds (without ground)
    let mut lo = Vec3::splat(1e9); let mut hi = Vec3::splat(-1e9);
    for (t, tr) in sc.idx.iter().enumerate() { if sc.tmat[t] == mat::GROUND { continue; } for k in 0..3 { lo = lo.min(sc.pos[tr[k] as usize]); hi = hi.max(sc.pos[tr[k] as usize]); } }
    let (target, rad) = if o.face { (sc.head_c + Vec3::new(0.0, sc.head_r * 0.0, 0.0), sc.head_r * 1.55) } else { ((lo + hi) * 0.5, (hi - lo).length() * 0.5 * 0.97) };
    let dist = rad / (o.fov.to_radians() * 0.5).sin() * 1.02;
    let dir = Vec3::new(o.yaw.sin() * o.pitch.cos(), o.pitch.sin(), -o.yaw.cos() * o.pitch.cos());
    let eye = target + dir * dist;
    let cam = Cam::persp(eye, target, o.fov, w, h);
    let fwd = (target - eye).normalize(); let right = fwd.cross(Vec3::Y).normalize(); let up = right.cross(fwd).normalize();
    let lights = Lights { key: (-fwd * 0.55 - right * 0.55 + up * 0.8).normalize(), fill: (-fwd * 0.7 + right * 0.8 + up * 0.15).normalize(), rim: (fwd * 0.6 + right * 0.55 + up * 0.55).normalize() };
    // shadow map
    let sh_half = rad * 2.0; let sh_cam = Cam::ortho(target + lights.key * rad * 4.0, target, sh_half, rad * 8.0, o.shadow_size, o.shadow_size);
    let sg = raster(sc, &sh_cam, false, false, &|t| sc.tmat[t] != mat::GROUND);
    lap("shadow raster");
    let shadow = Shadow { cam: sh_cam, depth: sg.depth };
    let scale = (hi - lo).y.max(0.3) / 1.7;
    let env = Env { sc, style, cam: &cam, lights: &lights, shadow: &shadow, scale, center: (lo + hi) * 0.5 };
    // G-buffer
    let g = raster(sc, &cam, true, false, &|_| true);
    let n = w * h; lap("gbuffer");
    // SSAO
    let focal = h as f32 * 0.5 / (o.fov.to_radians() * 0.5).tan();
    let lin: Vec<f32> = g.depth.iter().map(|&d| if d.is_finite() { cam.linear(d) } else { 1e9 }).collect();
    let mut ao = vec![1.0f32; n];
    if style.ao > 0.0 {
        let taps: Vec<Vec2> = (0..12).map(|i| { let a = i as f32 * 2.399963; let r = ((i as f32 + 0.5) / 12.0).sqrt(); Vec2::new(a.cos(), a.sin()) * r }).collect();
        let r_world = rad * 0.07;
        let ao_ptr = std::sync::Mutex::new(&mut ao);
        let rows = (h + 1) / 2;
        let parts: Vec<Vec<f32>> = std::thread::scope(|s| { let hs: Vec<_> = (0..2).map(|ti| { let (lin, taps) = (&lin, &taps); s.spawn(move || {
            let (y0, y1) = (ti * rows, ((ti + 1) * rows).min(h)); let mut out = vec![1.0f32; (y1 - y0) * w];
            for y in y0..y1 { for x in 0..w { let d = lin[y * w + x]; if d > 1e8 { continue; }
                let rp = (r_world / d * focal).max(2.0); let mut occ = 0.0;
                for t in taps { let sx = (x as f32 + t.x * rp) as i32; let sy = (y as f32 + t.y * rp) as i32; if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 { continue; }
                    let ds = lin[sy as usize * w + sx as usize]; let diff = d - ds; if diff > 0.004 * rad { occ += (1.0 - smooth(r_world * 1.5, r_world * 4.0, diff)).max(0.0); } }
                out[(y - y0) * w + x] = (1.0 - 1.15 * occ / taps.len() as f32).clamp(0.0, 1.0); } }
            out }) }).collect(); hs.into_iter().map(|h| h.join().unwrap()).collect() });
        drop(ao_ptr); let mut v = vec![]; for p in parts { v.extend(p); } ao = v;
    }
    lap("ssao");
    // shading
    let rows = (h + 1) / 2;
    let results: Vec<Vec<Px>> = std::thread::scope(|s| { let hs: Vec<_> = (0..2).map(|ti| { let (env, g, ao) = (&env, &g, &ao); s.spawn(move || {
        let (y0, y1) = (ti * rows, ((ti + 1) * rows).min(h)); let mut out = Vec::with_capacity((y1 - y0) * w);
        for y in y0..y1 { for x in 0..w { let i = y * w + x; if g.tri[i] == NONE { out.push(Px { mat: 255, ..Default::default() }); } else { out.push(shade(env, g, i, ao[i], y as f32 / h as f32)); } } }
        out }) }).collect(); hs.into_iter().map(|h| h.join().unwrap()).collect() });
    let mut px: Vec<Px> = Vec::with_capacity(n); for r in results { px.extend(r); }
    lap("shading");
    // subsurface scattering: separable, depth-aware, per-channel profile (red wide, blue narrow)
    let px_per_m = focal / dist;
    let sss_on = style.sss > 0.0 && px.iter().any(|p| p.sss > 0.0);
    let mut irr_final: Vec<Vec3> = px.iter().map(|p| p.irr).collect();
    if sss_on {
        let sig = [0.0062f32, 0.0034, 0.0020]; // metres, R,G,B
        let mask: Vec<f32> = px.iter().map(|p| p.sss).collect();
        let mut cur = irr_final.clone();
        for pass in 0..2 {
            let mut next = cur.clone();
            for ch in 0..3 {
                let sp = (sig[ch] * px_per_m * (0.6 + 0.4 * style.sss) / scale.sqrt()).max(0.6); let rad_px = (sp * 3.0).ceil() as usize;
                let kern: Vec<f32> = (0..=rad_px).map(|i| (-(i as f32 * i as f32) / (2.0 * sp * sp)).exp()).collect();
                let rows = (h + 1) / 2;
                let outs: Vec<Vec<f32>> = std::thread::scope(|s| { let hs: Vec<_> = (0..2).map(|ti| { let (cur, lin, mask, kern) = (&cur, &lin, &mask, &kern); s.spawn(move || {
                    let (y0, y1) = (ti * rows, ((ti + 1) * rows).min(h)); let mut out = vec![0.0f32; (y1 - y0) * w];
                    for y in y0..y1 { for x in 0..w { let i = y * w + x; let c = cur[i][ch]; if mask[i] <= 0.0 { out[(y - y0) * w + x] = c; continue; }
                        let mut a = c * kern[0]; let mut ws = kern[0]; let d0 = lin[i];
                        for k in 1..=rad_px { for sgn in [-1i32, 1] { let (xx, yy) = if pass == 0 { (x as i32 + sgn * k as i32, y as i32) } else { (x as i32, y as i32 + sgn * k as i32) };
                            if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 { continue; } let j = yy as usize * w + xx as usize;
                            if mask[j] <= 0.0 || (lin[j] - d0).abs() > 0.012 * rad { continue; } a += cur[j][ch] * kern[k]; ws += kern[k]; } }
                        out[(y - y0) * w + x] = a / ws; } }
                    out }) }).collect(); hs.into_iter().map(|h| h.join().unwrap()).collect() });
                let mut flat = vec![]; for o in outs { flat.extend(o); }
                for i in 0..n { next[i][ch] = flat[i]; }
            }
            cur = next;
        }
        for i in 0..n { let m = (px[i].sss).min(1.0); irr_final[i] = irr_final[i] * (1.0 - m) + cur[i] * m; }
    }
    lap("sss");
    // compose HDR
    let mut hdr = vec![Vec3::ZERO; n];
    for i in 0..n { let p = &px[i];
        if p.mat == 255 { let yf = (i / w) as f32 / h as f32; hdr[i] = bg_color(style, yf); continue; }
        let mut irr = irr_final[i];
        if p.sss > 0.0 { let deep = v3(sc.palette.as_ref().unwrap().skin_deep); let shade_k = 1.0 - smooth(0.0, 1.2, lum(irr)); irr += deep * 0.55 * shade_k * p.sss * style.sss.min(1.0) * 0.5; }
        hdr[i] = p.alb * irr + p.spec; }
    // outlines
    let mut line = vec![0.0f32; n];
    if style.outline.enabled {
        let ss = o.ss as f32; let bpx = style.outline.px * ss; let ipx = style.outline.inner_px * ss;
        if style.outline.hull {
            let mut hull = sc.clone(); let hw = style.outline.hull_width * scale;
            for (i, p) in hull.pos.iter_mut().enumerate() { *p += sc.nrm[i] * hw; }
            let hg = raster(&hull, &cam, true, true, &|t| !matches!(sc.tmat[t], mat::GROUND | mat::EYE | mat::LASH));
            for i in 0..n { if hg.tri[i] != NONE && (g.tri[i] == NONE || sc.tmat[g.tri[i] as usize] == mat::GROUND || g.depth[i] > hg.depth[i]) { line[i] = 1.0; } }
        }
        // screen-space: silhouette (depth jumps) + creases (normal) + material/part borders
        let thick = |d: f32| -> f32 { (dist / d.max(0.1)).clamp(0.5, 2.0) };
        let rows = (h + 1) / 2;
        let parts: Vec<Vec<f32>> = std::thread::scope(|s| { let hs: Vec<_> = (0..2).map(|ti| { let (g, px, lin) = (&g, &px, &lin); s.spawn(move || {
            let (y0, y1) = (ti * rows, ((ti + 1) * rows).min(h)); let mut out = vec![0.0f32; (y1 - y0) * w];
            for y in y0..y1 { for x in 0..w { let i = y * w + x; if g.tri[i] == NONE || px[i].mat == mat::GROUND { continue; }
                let r = (bpx * 0.5 * thick(lin[i])).round().max(1.0) as i32; let ri = (ipx * 0.5 * thick(lin[i])).round().max(1.0) as i32; let mut best = 0.0f32;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                    for (rr, kind) in [(r, 0), (ri, 1)] {
                        let (xx, yy) = (x as i32 + dx * rr, y as i32 + dy * rr); if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 { continue; } let j = yy as usize * w + xx as usize;
                        let bgn = g.tri[j] == NONE || px[j].mat == mat::GROUND; let dd = lin[i] - lin[j];
                        let sil = bgn || dd > 0.015 * lin[i] * 0.5;
                        let crease = kind == 1 && px[i].n.dot(px[j].n) < 0.35 && !bgn;
                        let border = kind == 1 && !bgn && px[i].mat != px[j].mat && px[i].mat != mat::SKIN && px[j].mat != mat::SKIN;
                        let eyeb = kind == 1 && !bgn && (px[i].mat == mat::EYE) != (px[j].mat == mat::EYE) && px[i].mat != mat::SKIN;
                        if kind == 0 && sil { best = 1.0; } else if kind == 1 && (crease || border || (sil && !bgn && dd.abs() > 0.02 * lin[i]) || eyeb) { best = best.max(0.8); }
                    } }
                out[(y - y0) * w + x] = best; } }
            out }) }).collect(); hs.into_iter().map(|h| h.join().unwrap()).collect() });
        let mut k = 0; for p in parts { for v in p { line[k] = line[k].max(v); k += 1; } }
    }
    lap("outline");
    // bloom
    let mut bright: Vec<Vec3> = hdr.iter().map(|c| { let l = lum(*c); if l > 1.0 { *c * ((l - 1.0) / l).min(3.0) } else { Vec3::ZERO } }).collect();
    let (bw, bh) = (w / 4, h / 4);
    let mut small = vec![Vec3::ZERO; bw * bh];
    for y in 0..bh { for x in 0..bw { let mut a = Vec3::ZERO; for dy in 0..4 { for dx in 0..4 { a += bright[(y * 4 + dy) * w + x * 4 + dx]; } } small[y * bw + x] = a / 16.0; } }
    bright.clear();
    let sm = blur_v(&blur_h(&small, bw, bh, 18, 7.0), bw, bh, 18, 7.0);
    // tone map + style post (display space)
    let mut disp = vec![Vec3::ZERO; n];
    for y in 0..h { for x in 0..w { let i = y * w + x; let b = sm[(y / 4).min(bh - 1) * bw + (x / 4).min(bw - 1)] * style.bloom;
        let mut c = hdr[i] * style.exposure * 0.9 + b; c = aces(c);
        c = Vec3::new(c.x.powf(1.0 / 2.2), c.y.powf(1.0 / 2.2), c.z.powf(1.0 / 2.2));
        // contrast about mid grey
        c = (c - Vec3::splat(0.5)) * style.contrast + Vec3::splat(0.5);
        disp[i] = c.clamp(Vec3::ZERO, Vec3::ONE); } }
    // vector posterise + halftone, hatch
    if matches!(style.shading, Shading::Vector | Shading::Toon) && (style.halftone > 0.0 || style.hatch > 0.0) {
        for y in 0..h { for x in 0..w { let i = y * w + x; if px[i].mat == 255 || px[i].mat == mat::GROUND { continue; } let l = lum(disp[i]); let shade_amt = (1.0 - l / 0.8).clamp(0.0, 1.0);
            if style.halftone > 0.0 && shade_amt > 0.28 { let cell = 7.0 * o.ss as f32 / 2.0; let (u, v) = ((x as f32 + y as f32) * 0.7071 / cell, (x as f32 - y as f32) * 0.7071 / cell); let (fu, fv) = (u - u.floor() - 0.5, v - v.floor() - 0.5);
                let d = (fu * fu + fv * fv).sqrt(); let rr = shade_amt * 0.62 * style.halftone * 2.0; if d < rr.min(0.5) { disp[i] *= 0.62; } }
            if style.hatch > 0.0 && shade_amt > 0.4 { let cell = 9.0 * o.ss as f32 / 2.0; let t = ((x + y) as f32 / cell).fract(); if t < 0.16 * style.hatch * 2.0 { disp[i] *= 0.66; } } } }
    }
    // lines on top
    let lc = v3(style.outline.color); let lc = Vec3::new(lc.x.powf(1.0 / 2.2), lc.y.powf(1.0 / 2.2), lc.z.powf(1.0 / 2.2));
    if style.outline.enabled { for i in 0..n { if line[i] > 0.0 { disp[i] = disp[i] * (1.0 - line[i]) + lc * line[i]; } } }
    // painterly (Kuwahara)
    if style.painterly_radius > 0 { disp = kuwahara(&disp, w, h, style.painterly_radius as usize * o.ss / 2); }
    lap("post");
    // resolve supersampling
    let (ow, oh) = (o.size, o.size); let mut out = vec![[0.0f32; 3]; ow * oh];
    for y in 0..oh { for x in 0..ow { let mut a = Vec3::ZERO; for dy in 0..o.ss { for dx in 0..o.ss { a += disp[(y * o.ss + dy) * w + x * o.ss + dx]; } } a /= (o.ss * o.ss) as f32;
        // vignette + grain
        let (u, v) = (x as f32 / ow as f32 - 0.5, y as f32 / oh as f32 - 0.5); let vig = 1.0 - style.vignette * (u * u + v * v) * 2.2;
        let gr = (hash_u((y * ow + x) as u64 * 7919 + 3) - 0.5) * style.grain; a = a * vig + Vec3::splat(gr);
        if style.shading == Shading::Painterly { let canvas = (vnoise(Vec3::new(x as f32 * 0.9, y as f32 * 0.9, 1.0)) - 0.5) * 0.05 + (vnoise(Vec3::new(x as f32 * 0.07, y as f32 * 0.5, 4.0)) - 0.5) * 0.06; a += Vec3::splat(canvas); }
        out[y * ow + x] = a.clamp(Vec3::ZERO, Vec3::ONE).to_array(); } }
    Image { w: ow, h: oh, rgb: out }
}

fn kuwahara(src: &[Vec3], w: usize, h: usize, r: usize) -> Vec<Vec3> {
    let r = r.max(2); let mut out = src.to_vec(); let rows = (h + 1) / 2;
    let parts: Vec<Vec<Vec3>> = std::thread::scope(|s| { let hs: Vec<_> = (0..2).map(|ti| s.spawn(move || {
        let (y0, y1) = (ti * rows, ((ti + 1) * rows).min(h)); let mut o = vec![Vec3::ZERO; (y1 - y0) * w];
        for y in y0..y1 { for x in 0..w { let mut best = (f32::MAX, Vec3::ZERO);
            for (sx, sy) in [(-1i32, -1i32), (1, -1), (-1, 1), (1, 1)] { let (mut m, mut m2, mut cnt) = (Vec3::ZERO, 0.0f32, 0.0f32);
                for dy in (0..=r as i32).step_by(2) { for dx in (0..=r as i32).step_by(2) { let xx = (x as i32 + sx * dx).clamp(0, w as i32 - 1) as usize; let yy = (y as i32 + sy * dy).clamp(0, h as i32 - 1) as usize; let c = src[yy * w + xx]; m += c; let l = lum(c); m2 += l * l; cnt += 1.0; } }
                let mean = m / cnt; let ml = lum(mean); let var = m2 / cnt - ml * ml; if var < best.0 { best = (var, mean); } }
            o[(y - y0) * w + x] = best.1; } } o })).collect(); hs.into_iter().map(|h| h.join().unwrap()).collect() });
    let mut k = 0; for p in parts { for v in p { out[k] = v; k += 1; } } out
}
