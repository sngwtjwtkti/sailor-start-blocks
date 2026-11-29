//! Per-pixel surface evaluation and lighting for every StyleProfile.
use super::noise::*;
use super::raster::*;
use super::scene::*;
use super::style::*;
use glam::{Vec2, Vec3};

pub struct Lights { pub key: Vec3, pub fill: Vec3, pub rim: Vec3 }
pub struct Shadow { pub cam: Cam, pub depth: Vec<f32> }
pub struct Env<'a> { pub sc: &'a Scene, pub style: &'a StyleProfile, pub cam: &'a Cam, pub lights: &'a Lights, pub shadow: &'a Shadow, pub scale: f32, pub center: Vec3 }

#[derive(Clone, Copy, Default)]
pub struct Px { pub irr: Vec3, pub alb: Vec3, pub spec: Vec3, pub sss: f32, pub n: Vec3, pub mat: u8, pub part: u16, pub lum_light: f32 }

fn v3(a: [f32; 3]) -> Vec3 { Vec3::from(a) }
fn lum(c: Vec3) -> f32 { c.dot(Vec3::new(0.2126, 0.7152, 0.0722)) }
fn sat(c: Vec3, s: f32) -> Vec3 { let l = lum(c); Vec3::splat(l) + (c - Vec3::splat(l)) * s }
fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 { a + (b - a) * t }

pub fn ramp(x: f32, bands: u8, soft: f32) -> f32 {
    if bands < 2 { return x.clamp(0.0, 1.0); }
    let b = bands as f32; let mut s = 0.0;
    for k in 1..bands { let c = k as f32 / b; s += smooth(c - soft, c + soft, x); }
    s / (b - 1.0)
}

pub fn shadow_vis(env: &Env, p: Vec3, n: Vec3) -> f32 {
    let q = p + n * 0.004 * env.scale;
    let (x, y, z, _) = env.shadow.cam.project(q);
    let (w, h) = (env.shadow.cam.w as i32, env.shadow.cam.h as i32);
    let mut vis = 0.0; let mut cnt = 0.0;
    for dy in -1..=1 { for dx in -1..=1 {
        let (ix, iy) = (x as i32 + dx, y as i32 + dy); cnt += 1.0;
        if ix < 0 || iy < 0 || ix >= w || iy >= h { vis += 1.0; continue; }
        let d = env.shadow.depth[iy as usize * w as usize + ix as usize];
        if z - 0.0009 <= d { vis += 1.0; }
    } }
    vis / cnt
}

struct Surf { alb: Vec3, rough: f32, spec: f32, metal: f32, emis: Vec3, sss: f32, aniso: bool, trans: f32, n: Vec3, wrap: f32, rimk: f32, eye: Option<Vec3>, dark_ring: f32 }
impl Surf { fn new(alb: Vec3) -> Surf { Surf { alb, rough: 0.6, spec: 0.5, metal: 0.0, emis: Vec3::ZERO, sss: 0.0, aniso: false, trans: 0.0, n: Vec3::Z, wrap: 0.0, rimk: 1.0, eye: None, dark_ring: 0.0 } } }

fn height(env: &Env, m: u8, p: Vec3) -> f32 {
    let st = env.style; let k = st.bump;
    if st.shading == Shading::Clay { return (fbm(p * 70.0 / env.scale.sqrt(), 3) * 1.0 + vnoise(p * 380.0) * 0.35 + (vnoise(p * Vec3::new(900.0, 40.0, 900.0)) - 0.5) * 0.4) * k * 0.0035; }
    match m {
        mat::SKIN | mat::LIP => { let (d1, _, _) = cellular(p * (300.0 / env.scale.max(0.4).sqrt())); (-(1.0 - smooth(0.0, 0.3, d1)) * 0.6 + fbm(p * 140.0, 2) * 0.4) * k * 0.0009 }
        mat::COAT => fbm(p * Vec3::new(320.0, 50.0, 320.0), 3) * k * 0.0016,
        mat::SCALE => { let s = 62.0 / env.sc.height.max(0.3).sqrt(); let (d1, d2, _) = cellular(p * s); (smooth(0.0, 0.55, d1) * 1.0 - smooth(0.0, 0.14, d2 - d1) * 0.5) * -0.0 + (1.0 - smooth(0.0, 0.8, d1)) * 0.0028 * (env.sc.height / 2.0).max(0.5) }
        mat::CLOTH | mat::CLOTH2 => ((p.x * 900.0).sin() * (p.z * 900.0).sin() * 0.5 + fbm(p * 90.0, 2)) * k * 0.0006,
        mat::METAL => fbm(p * 220.0, 2) * 0.0004,
        mat::MEMBRANE => { let (d1, d2, _) = cellular(p * (14.0 / env.sc.height.max(0.5).sqrt())); (1.0 - smooth(0.0, 0.1, d2 - d1)) * 0.0015 }
        mat::HORN => fbm(p * Vec3::new(40.0, 400.0, 40.0), 2) * 0.0008,
        _ => 0.0,
    }
}

fn bump(env: &Env, m: u8, p: Vec3, n: Vec3) -> Vec3 {
    if env.style.bump <= 0.0 && env.style.shading != Shading::Clay { return n; }
    let e = 0.0006 * env.scale.max(0.5);
    let h0 = height(env, m, p);
    let g = Vec3::new(height(env, m, p + Vec3::X * e) - h0, height(env, m, p + Vec3::Y * e) - h0, height(env, m, p + Vec3::Z * e) - h0) / e;
    let g = g - n * g.dot(n);
    (n - g).normalize()
}

fn cloth_surf(env: &Env, p: Vec3, base: Vec3, strong: bool) -> Surf {
    let mut s = Surf::new(base * (0.92 + 0.12 * fbm(p * 50.0, 2)));
    let weave = 0.5 + 0.5 * (p.y * 800.0).sin() * (p.x * 800.0 + p.z * 800.0).sin();
    s.alb *= 0.94 + 0.08 * weave; s.rough = 0.85; s.spec = 0.2; s.wrap = 0.25; s.rimk = 1.6;
    if strong { let st = (p.y * 140.0).sin().max(0.0).powf(30.0); s.alb *= 1.0 - st * 0.1; }
    s
}

fn surface(env: &Env, m: u8, aux: u16, p: Vec3, n: Vec3, t: Vec3, uv: Vec2) -> Surf {
    let pal = env.sc.palette.as_ref().unwrap(); let st = env.style; let hgt = env.sc.height;
    let mut s = match m {
        mat::SKIN => {
            let mut c = v3(pal.skin) * (0.96 + 0.08 * fbm(p * 18.0, 3));
            // tone: warmer toward extremities/ears via curvature-free proxy (height of point)
            let flush = smooth(0.0, 1.0, 0.5 + 0.5 * vnoise(p * 9.0)) * 0.06; c += Vec3::new(flush, -flush * 0.2, -flush * 0.3);
            for d in &env.sc.decals { let r = (p - d.c).length(); match d.kind {
                DecalKind::Blush => { let w = (1.0 - smooth(0.0, d.r, r)) * d.strength; c = lerp(c, v3(d.color), w * 0.65); }
                DecalKind::Freckles => { if r < d.r { c = lerp(c, v3(d.color), d.strength * (1.0 - r / d.r)); } }
                DecalKind::Scar => { let w = (1.0 - smooth(0.0, d.r, r)) * d.strength; c = lerp(c, v3(d.color), w); }
                _ => {} } }
            let hw = if aux == 7777 { smooth(0.45, 0.55, uv.x + (fbm(p * 220.0, 2) - 0.5) * 0.25) } else { 0.0 };
            let hc = lerp(v3(pal.hair) * 0.9, v3(pal.hair_tip) * 0.75, fbm(p * 60.0, 2));
            let mut s = Surf::new(lerp(c, hc, hw)); s.rough = 0.42 + 0.12 * fbm(p * 30.0, 2) + 0.3 * hw; s.spec = 0.55 - 0.3 * hw; s.sss = 1.0 - 0.8 * hw; s.wrap = 0.18; s.rimk = 1.0; s
        }
        mat::LIP => { let mut s = Surf::new(v3(pal.lip) * (0.92 + 0.12 * vnoise(p * Vec3::new(500.0, 60.0, 500.0)))); s.rough = 0.32; s.spec = 0.8; s.sss = 0.7; s.wrap = 0.15; s }
        mat::HAIR => {
            let strand = hash_u(aux as u64 * 977 + 13); let root = (1.0 - smooth(0.0, 0.18, uv.y)) * 0.55; let tipk = smooth(0.55, 1.0, uv.y) * 0.5;
            let base = sat(v3(pal.hair) * (0.7 + 0.55 * strand), 0.85); let c = lerp(lerp(base, v3(pal.hair_tip), tipk), base * 0.28, root);
            let mut s = Surf::new(c); s.aniso = true; s.rough = 0.35; s.spec = 1.0; s.wrap = 0.35; s.sss = 0.0; s.trans = 0.25; s
        }
        mat::CLOTH => cloth_surf(env, p, v3(pal.cloth_a), true),
        mat::CLOTH2 => cloth_surf(env, p, v3(pal.cloth_b), false),
        mat::SHOE => { let sole = smooth(0.012 * hgt / 1.7, 0.0, p.y); let mut s = Surf::new(lerp(v3(pal.cloth_b) * 0.35, Vec3::splat(0.75), sole)); s.rough = 0.5; s.spec = 0.6; s }
        mat::TEETH => { let mut s = Surf::new(Vec3::new(0.82, 0.78, 0.68)); s.rough = 0.3; s.spec = 0.7; s.sss = 0.2; s }
        mat::MOUTH => { let mut s = Surf::new(Vec3::new(0.06, 0.008, 0.01)); s.rough = 0.6; s.spec = 0.1; s }
        mat::LASH => { let mut s = Surf::new(Vec3::splat(0.012)); s.rough = 0.4; s.spec = 0.4; s }
        mat::IMPORTED => {
            let im = env.sc.imp_mats.get(aux as usize); let mut c = Vec3::splat(0.6); let (mut r, mut me) = (0.6, 0.0);
            if let Some(im) = im { c = Vec3::new(im.base[0], im.base[1], im.base[2]); r = im.rough; me = im.metal; if let Some(t) = im.albedo.and_then(|i| env.sc.textures.get(i)) { c *= t.sample(uv); } }
            let mut s = Surf::new(c); s.rough = r; s.metal = me; s.spec = 0.6; s.sss = 0.25; s.wrap = 0.12; s
        }
        mat::TRIM => { let mut s = Surf::new(v3(pal.trim)); s.rough = 0.5; s }
        mat::HOOF => { let mut s = Surf::new(Vec3::new(0.05, 0.04, 0.035) * (0.8 + 0.4 * fbm(p * Vec3::new(30.0, 300.0, 30.0), 2))); s.rough = 0.45; s.spec = 0.7; s }
        mat::COAT => {
            let belly = smooth(0.1, -0.5, n.y); let mut c = lerp(v3(pal.body), v3(pal.belly), belly * 0.6);
            let low = smooth(0.40 * hgt / 1.6, 0.1 * hgt / 1.6, p.y); c = lerp(c, v3(pal.accent), low * 0.9);
            let patch = smooth(0.5, 0.75, fbm(p * 5.0, 3)); c = lerp(c, c * 0.62, patch * 0.4);
            let streak = fbm(p * Vec3::new(420.0, 30.0, 420.0), 3); c *= 0.8 + 0.4 * streak;
            let mut s = Surf::new(c); s.rough = 0.65; s.spec = 0.35; s.sss = 0.2; s.wrap = 0.3; s.rimk = 1.4; s
        }
        mat::SCALE => {
            let dens = 62.0 / hgt.max(0.3).sqrt(); let (d1, d2, id) = cellular(p * dens); let edge = 1.0 - smooth(0.0, 0.16, d2 - d1);
            let belly = smooth(-0.05, -0.55, n.y); let body = lerp(v3(pal.body), v3(pal.belly), belly);
            let mut c = body * (0.65 + 0.7 * id) * (1.0 - 0.55 * edge); let hue = lerp(c, v3(pal.accent) * (0.6 + id), 0.25 * (1.0 - belly) * smooth(0.3, 0.8, fbm(p * 3.0, 2))); c = lerp(c, hue, 0.5);
            let mut s = Surf::new(c * (0.82 + 0.3 * (1.0 - smooth(0.0, 0.7, d1)))); s.rough = 0.38 + 0.2 * edge; s.spec = 0.85; s.sss = 0.15; s.rimk = 1.2; s
        }
        mat::METAL => {
            let g = p * (2.2 / hgt.max(0.8) * 1.6); let (d1, d2, id) = cellular(Vec3::new(g.x * 3.0, g.y * 3.0, g.z * 3.0)); let line = 1.0 - smooth(0.0, 0.07, d2 - d1);
            let paint = smooth(0.62, 0.7, id); let steel = v3(pal.body) * (0.82 + 0.25 * fbm(p * 60.0, 2)); let ac = v3(pal.accent) * 0.7;
            let mut c = lerp(steel, ac, paint * 0.9); c *= 1.0 - 0.7 * line; c *= 1.0 - 0.18 * smooth(0.4, 0.8, fbm(p * 14.0, 3));
            let mut s = Surf::new(c); s.metal = 1.0 - 0.25 * paint; s.rough = 0.3 + 0.35 * line + 0.2 * smooth(0.4, 0.8, fbm(p * 30.0, 3)); s.spec = 1.0; s.rimk = 1.0; s
        }
        mat::MEMBRANE => {
            let (d1, d2, id) = cellular(p * (14.0 / hgt.max(0.5).sqrt())); let vein = 1.0 - smooth(0.0, 0.1, d2 - d1);
            let c = lerp(lerp(v3(pal.belly), v3(pal.body), smooth(0.0, 1.0, uv.y)), v3(pal.accent), vein * 0.6) * (0.85 + 0.25 * id);
            let mut s = Surf::new(c); s.rough = 0.5; s.spec = 0.35; s.trans = 0.9; s.sss = 0.0; s.wrap = 0.3; s
        }
        mat::HORN => { let c = lerp(Vec3::new(0.62, 0.55, 0.42), Vec3::new(0.08, 0.06, 0.05), smooth(0.1, 1.0, uv.y)); let mut s = Surf::new(c * (0.85 + 0.3 * fbm(p * Vec3::new(30.0, 300.0, 30.0), 2))); s.rough = 0.4; s.spec = 0.65; s }
        mat::EMISSIVE => { let mut s = Surf::new(Vec3::ZERO); s.emis = v3(if env.sc.palette.as_ref().map(|p| p.accent[0] > 0.5).unwrap_or(false) { pal.accent } else { pal.glow }) * 6.0; s }
        _ => Surf::new(Vec3::splat(0.5)),
    };
    s.n = n; let _ = t;
    // clay recolour: matte, hand-mixed colour, dust
    if st.shading == Shading::Clay && !matches!(m, mat::EYE | mat::LASH | mat::EMISSIVE) {
        let mix = 0.9 + 0.2 * fbm(p * 14.0, 3); s.alb = sat(s.alb * mix, 0.9) * (0.95 + 0.1 * vnoise(p * 800.0)); s.rough = 0.8; s.spec = 0.18; s.metal = 0.0; s.sss = 0.0; s.wrap = 0.35; s.aniso = false;
        if m == mat::HAIR { s.alb *= 0.9; s.rough = 0.8; }
    }
    s
}

fn eye_color(env: &Env, e: &Eye, p: Vec3, v: Vec3, vis: f32) -> (Vec3, f32) {
    let st = env.style; let nrm = (p - e.c).normalize(); let right = e.fwd.cross(Vec3::Y).normalize(); let up = right.cross(e.fwd).normalize();
    let l = env.lights.key; let fl = env.lights.fill;
    // refract view ray through the cornea (n=1.33) to the iris plane
    let eta = 1.0 / 1.33; let i = -v; let cosi = -nrm.dot(i); let k = 1.0 - eta * eta * (1.0 - cosi * cosi);
    let rdir = if k > 0.0 { (i * eta + nrm * (eta * cosi - k.sqrt())).normalize() } else { i };
    let plane_d = e.r * 0.78; let q0 = e.c + e.fwd * plane_d;
    let denom = rdir.dot(-e.fwd).abs().max(0.05); let tt = (p - q0).dot(e.fwd) / denom; let q = p + rdir * tt;
    let rel = q - q0; let (lx, ly) = (rel.dot(right), rel.dot(up));
    let (lxs, lys) = if e.slit { (lx, ly) } else { (lx, ly) };
    let rho = (lxs * lxs + lys * lys).sqrt() / (e.r * e.iris_r * 0.62);
    let ang = lys.atan2(lxs);
    // ---- colour ----
    let local = Vec3::new(nrm.dot(right), nrm.dot(up), nrm.dot(e.fwd));
    let front = smooth(0.2, 0.55, local.z);
    let mut col; let mut iris_w = 1.0 - smooth(0.96, 1.04, rho);
    let sclera_tint = if st.shading == Shading::Clay { Vec3::new(0.86, 0.84, 0.78) } else { Vec3::new(0.86, 0.83, 0.8) };
    let limb = smooth(0.78, 1.0, rho);
    let pupil_r = e.pupil * if e.slit { 0.6 } else { 1.0 };
    let in_pupil = if e.slit { ((lxs / (e.r * e.iris_r * 0.62)).abs() * 3.3 + (lys / (e.r * e.iris_r * 0.62)).abs() * 0.35 < pupil_r * 1.6) as i32 as f32 } else { 1.0 - smooth(pupil_r - 0.04, pupil_r + 0.04, rho) };
    match st.eyes {
        EyeStyle::Bead => { col = Vec3::new(0.02, 0.02, 0.025); iris_w = 1.0; let sc = sclera_tint; let ring = smooth(0.93, 1.0, local.z); col = lerp(sc, col, smooth(0.28, 0.4, local.z) * ring + (1.0 - ring) * 0.0 + if local.z > 0.62 { 1.0 } else { 0.0 }); }
        _ => {
            let fib = 0.75 + 0.45 * (fbm(Vec3::new(ang * 3.2, rho * 6.0, 0.0), 3));
            let radial = (ang * 22.0).sin() * 0.5 + 0.5;
            let iris_c = v3(e.iris); let inner = iris_c; let outer = iris_c * Vec3::new(0.35, 0.45, 0.55);
            let ring_c = lerp(inner * 1.45, outer, smooth(0.15, 0.95, rho));
            let mut ic = ring_c * fib * (0.86 + 0.24 * radial);
            if matches!(st.eyes, EyeStyle::Flat | EyeStyle::Vector) { ic = lerp(inner * 1.1, outer * 1.4, smooth(0.2, 1.0, rho)); }
            if st.eyes == EyeStyle::Glossy { ic = lerp(inner * 1.7, outer * 1.25, smooth(0.0, 1.0, rho)) * (0.9 + 0.2 * radial) + Vec3::splat(0.04) * smooth(0.5, 0.0, (rho - 0.55).abs()); }
            ic *= 1.0 - 0.6 * limb * if st.eyes == EyeStyle::Realistic { 1.0 } else { 0.5 };
            let veins = if st.eyes == EyeStyle::Realistic { let (d1, d2, _) = cellular(Vec3::new(local.x * 9.0, local.y * 9.0, 0.0)); (1.0 - smooth(0.0, 0.07, d2 - d1)) * 0.08 * (1.0 - local.z) } else { 0.0 };
            let sclera = sclera_tint * (1.0 - veins) + Vec3::new(veins * 0.5, 0.0, 0.0);
            col = lerp(sclera, ic, iris_w);
            col = lerp(col, Vec3::splat(0.004), in_pupil * iris_w);
            let _ = front;
        }
    }
    // lid shadow / ambient occlusion on the globe
    let top = smooth(0.15, 0.95, local.y); let ao = 1.0 - 0.55 * top * if matches!(st.eyes, EyeStyle::Glossy | EyeStyle::Realistic) { 1.0 } else { 0.35 };
    let edge_ao = 1.0 - 0.6 * smooth(0.55, 0.0, local.z + 0.05);
    let lightv = (0.18 + 0.82 * vis * nrm.dot(l).max(0.0).powf(0.8)) + 0.2 * nrm.dot(fl).max(0.0);
    let mut rgb = col * ao * edge_ao * (0.35 + 1.15 * lightv);
    if e.glow { return (v3(e.iris) * 4.0, 1.0); }
    // cornea reflections: key window, fill softbox, environment gradient
    let h1 = (l + v).normalize(); let a1 = nrm.dot(h1).clamp(-1.0, 1.0).acos();
    let h2 = (fl + v).normalize(); let a2 = nrm.dot(h2).clamp(-1.0, 1.0).acos();
    let (r1, r2) = match st.eyes { EyeStyle::Glossy => (0.2, 0.08), EyeStyle::Realistic => (0.055, 0.09), EyeStyle::Bead => (0.13, 0.0), EyeStyle::Flat => (0.16, 0.07), EyeStyle::Vector => (0.18, 0.08) };
    let hard = matches!(st.eyes, EyeStyle::Flat | EyeStyle::Vector);
    let w1 = if hard { (a1 < r1) as i32 as f32 } else { 1.0 - smooth(r1 * 0.75, r1, a1) };
    let w2 = if hard { (a2 < r2) as i32 as f32 } else { 1.0 - smooth(r2 * 0.7, r2, a2) } * 0.7;
    let gl = (w1 * vis.max(0.35) + w2) * if st.shading == Shading::Clay { 0.8 } else { 1.0 };
    rgb = lerp(rgb, Vec3::splat(2.6), gl.clamp(0.0, 1.0));
    // fresnel environment sheen over the cornea
    let fres = (1.0 - nrm.dot(v).max(0.0)).powi(4) * 0.5; let rr = (-v + nrm * 2.0 * nrm.dot(v)).normalize();
    let envc = lerp(Vec3::new(0.2, 0.22, 0.28), Vec3::new(0.9, 0.95, 1.1), smooth(-0.3, 0.8, rr.y)) * 0.6;
    rgb += envc * fres * if st.eyes == EyeStyle::Bead { 0.2 } else { 1.0 };
    (rgb, 1.0)
}

fn ground_color(env: &Env, p: Vec3, bgc: Vec3) -> Vec3 {
    let c = Vec3::new(env.center.x, 0.0, env.center.z);
    let d = ((p.x - c.x).powi(2) + (p.z - c.z).powi(2)).sqrt() / (env.scale * 1.15);
    let base = lerp(bgc, v3(env.style.background[1]) * 0.75, 0.55);
    let _ = base; let floorc = lerp(bgc * 1.3 + Vec3::splat(0.03), bgc, smooth(0.3, 2.2, d));
    floorc * (0.97 + 0.04 * vnoise(p * 4.0))
}

pub fn bg_color(st: &StyleProfile, yf: f32) -> Vec3 { lerp(v3(st.background[0]), v3(st.background[1]), yf.clamp(0.0, 1.0).powf(0.9)) }

/// Shade one pixel; returns the linear radiance split for the SSS pass.
pub fn shade(env: &Env, g: &GBuf, i: usize, ao: f32, ypos: f32) -> Px {
    let t = g.tri[i] as usize; let sc = env.sc; let st = env.style;
    let tr = sc.idx[t]; let (b1, b2) = (g.b1[i], g.b2[i]); let b0 = 1.0 - b1 - b2;
    let p = sc.pos[tr[0] as usize] * b0 + sc.pos[tr[1] as usize] * b1 + sc.pos[tr[2] as usize] * b2;
    let mut n = (sc.nrm[tr[0] as usize] * b0 + sc.nrm[tr[1] as usize] * b1 + sc.nrm[tr[2] as usize] * b2).normalize_or_zero();
    let tn = (sc.tan[tr[0] as usize] * b0 + sc.tan[tr[1] as usize] * b1 + sc.tan[tr[2] as usize] * b2).normalize_or_zero();
    let uv = sc.uv[tr[0] as usize] * b0 + sc.uv[tr[1] as usize] * b1 + sc.uv[tr[2] as usize] * b2;
    let m = sc.tmat[t]; let aux = sc.taux[t];
    let v = env.cam.view_dir(p);
    if sc.two_sided[t] && n.dot(v) < 0.0 { n = -n; }
    let mut px = Px { mat: m, part: aux, n, ..Default::default() };
    let l = env.lights;
    if m == mat::GROUND {
        let bgc = bg_color(st, ypos); let vis = shadow_vis(env, p, Vec3::Y); let gc = ground_color(env, p, bgc);
        let sh = if st.bands > 0 && st.shading != Shading::Painterly { (vis > 0.5) as i32 as f32 } else { vis };
        let shade_c = lerp(Vec3::splat(1.0), Vec3::new(0.52, 0.5, 0.68), (1.0 - sh) * (0.55 + 0.25 * st.shadow_hue_shift));
        let ao_f = 1.0 - (1.0 - ao) * 0.7;
        px.alb = gc * shade_c * ao_f; px.irr = Vec3::ONE; return px;
    }
    if m == mat::EYE {
        let e = &sc.eyes[aux as usize]; let vis = shadow_vis(env, p, n);
        let (c, _) = eye_color(env, e, p, v, vis);
        px.alb = Vec3::ONE; px.irr = c * (1.0 - (1.0 - ao) * 0.35); return px;
    }
    let mut s = surface(env, m, aux, p, n, tn, uv);
    n = bump(env, m, p, n); px.n = n;
    let ndv = n.dot(v).max(0.0);
    let vis = shadow_vis(env, p, n);
    let ambc_sky = lerp(v3(st.background[0]), Vec3::ONE, 0.45); let ambc_gnd = lerp(v3(st.background[1]), Vec3::new(0.7, 0.55, 0.45), 0.5) * 0.7;
    let tint = Vec3::new(0.42, 0.38, 0.85);
    let mut amb = lerp(ambc_gnd, ambc_sky, n.y * 0.5 + 0.5) * 0.55;
    amb = lerp(amb, amb * tint * 1.4, (0.25 * st.shadow_hue_shift).min(0.9));
    let aoe = 1.0 - (1.0 - ao) * st.ao;
    let key_i = 2.7 * st.exposure; let key_c = v3(st.key_color) * key_i; let fill_c = v3(st.fill_color) * 0.55; let rim_c = v3(st.rim_color) * 1.6;
    let ndl = n.dot(l.key); let ndf = n.dot(l.fill); let ndr = n.dot(l.rim);
    let wrap = s.wrap + if st.shading == Shading::Stylized || st.shading == Shading::Painterly { 0.2 } else { 0.0 };
    let dk = ((ndl + wrap) / (1.0 + wrap)).clamp(0.0, 1.0); let df = ((ndf + 0.3) / 1.3).clamp(0.0, 1.0);
    let mut irr; let mut spec = Vec3::ZERO;
    let toon = matches!(st.shading, Shading::Toon | Shading::Vector) || (st.shading == Shading::Painterly && st.bands > 0);
    if toon {
        let t = (dk * (0.25 + 0.75 * vis)) * aoe.powf(0.6); let r = ramp(t, st.bands, st.band_soft);
        let shadow_tint = lerp(Vec3::ONE, Vec3::new(0.52, 0.5, 1.15), st.shadow_hue_shift).normalize() * 1.35;
        let shadow_c = (amb * 1.1 + Vec3::splat(0.1)) * shadow_tint * 0.55; let lit_c = Vec3::splat(0.55) + key_c * 0.36;
        irr = lerp(shadow_c, lit_c, r);
        let spec_t = ndl.max(0.0).powf(1.0 / (0.15 + s.rough * 0.4)) * vis; let sp = if st.band_soft < 0.04 { (spec_t > 0.55) as i32 as f32 } else { smooth(0.5, 0.58, spec_t) };
        spec += key_c * 0.12 * sp * s.spec * st.spec;
    } else {
        irr = amb * aoe + key_c * dk * vis + fill_c * df * (0.5 + 0.5 * aoe) + v3(st.rim_color) * 0.0;
        if s.trans > 0.0 { let back = (-ndl).max(0.0).powf(0.8) * vis; irr += key_c * back * s.trans * 0.5; }
        // GGX specular (key + fill)
        let spec_i = st.spec * s.spec;
        for (lt, lc, vv) in [(l.key, key_c, vis), (l.fill, fill_c * 0.6, 1.0)] {
            let h = (lt + v).normalize(); let nl = n.dot(lt).max(0.0); let nh = n.dot(h).max(0.0); let vh = v.dot(h).max(0.0);
            if nl <= 0.0 { continue; }
            if s.aniso {
                let tt = (tn - n * tn.dot(n)).normalize_or_zero(); let sh = |shift: f32| { let tt2 = (tt + n * shift).normalize(); (1.0 - tt2.dot(h).powi(2)).max(0.0).sqrt() };
                let s1 = sh(-0.09).powf(110.0) * 1.2; let s2 = sh(0.14).powf(26.0) * 0.5; let hc = s.alb;
                spec += (lc * s1 + lc * hc * s2 * 1.5) * vv * nl * spec_i * 0.55;
            } else {
                let a = (s.rough * s.rough).max(0.02); let a2 = a * a; let d = a2 / (std::f32::consts::PI * (nh * nh * (a2 - 1.0) + 1.0).powi(2));
                let f0 = lerp(Vec3::splat(0.045), s.alb, s.metal); let f = f0 + (Vec3::ONE - f0) * (1.0 - vh).powi(5);
                let k = (s.rough + 1.0).powi(2) / 8.0; let g = (nl / (nl * (1.0 - k) + k)) * (ndv / (ndv * (1.0 - k) + k));
                spec += lc * f * (d * g / (4.0 * nl.max(0.05) * ndv.max(0.05)) * nl).min(14.0) * vv * spec_i;
            }
        }
        // sky reflection for glossy/metal
        let rr = (-v + n * 2.0 * n.dot(v)).normalize(); let env_c = lerp(ambc_gnd, ambc_sky * 1.2, smooth(-0.4, 0.7, rr.y));
        let f0 = lerp(Vec3::splat(0.04), s.alb, s.metal); let fr = f0 + (Vec3::ONE - f0) * (1.0 - ndv).powi(5);
        spec += env_c * fr * (1.0 - s.rough * 0.8) * s.spec * st.spec * aoe * if s.metal > 0.5 { 1.6 } else { 0.6 };
    }
    // rim light
    let rim = (1.0 - ndv).powf(2.4) * (0.25 + 0.75 * ndr.max(0.0)) * st.rim * s.rimk * (0.4 + 0.6 * aoe);
    let rimc = rim_c * rim * if toon { if rim > 0.35 { 0.8 } else { 0.0 } } else { 0.5 };
    spec += rimc;
    // sheen for cloth / coat
    if matches!(m, mat::CLOTH | mat::CLOTH2 | mat::COAT) { spec += v3(st.rim_color) * (1.0 - ndv).powf(3.0) * 0.25 * aoe; }
    // translucent skin: warm bleed in shadow edge
    px.alb = s.alb; px.irr = irr; px.spec = spec + s.emis; px.sss = if s.sss > 0.0 { (s.sss * st.sss).min(1.0) } else { 0.0 };
    // stylization of the albedo
    if st.saturation != 1.0 { px.alb = sat(px.alb, st.saturation); }
    px.lum_light = lum(irr);
    px
}
