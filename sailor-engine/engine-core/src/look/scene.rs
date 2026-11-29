//! Renderable scene: triangles with per-vertex attributes and per-triangle material / part ids.
use glam::{Mat3, Vec2, Vec3};

pub mod mat {
    pub const SKIN: u8 = 0; pub const EYE: u8 = 1; pub const LIP: u8 = 2; pub const HAIR: u8 = 3; pub const CLOTH: u8 = 4; pub const CLOTH2: u8 = 5;
    pub const SHOE: u8 = 6; pub const TEETH: u8 = 7; pub const COAT: u8 = 8; pub const SCALE: u8 = 9; pub const METAL: u8 = 10; pub const MEMBRANE: u8 = 11;
    pub const HORN: u8 = 12; pub const EMISSIVE: u8 = 13; pub const MOUTH: u8 = 14; pub const LASH: u8 = 15; pub const GROUND: u8 = 16; pub const HOOF: u8 = 17; pub const TRIM: u8 = 18; pub const IMPORTED: u8 = 19;
}

#[derive(Clone, Debug)]
pub struct Eye { pub c: Vec3, pub r: f32, pub fwd: Vec3, pub up: Vec3, pub iris: [f32; 3], pub iris_r: f32, pub pupil: f32, pub slit: bool, pub glow: bool }

#[derive(Clone, Debug)]
pub struct Palette {
    pub skin: [f32; 3], pub skin_deep: [f32; 3], pub hair: [f32; 3], pub hair_tip: [f32; 3], pub cloth_a: [f32; 3], pub cloth_b: [f32; 3], pub trim: [f32; 3],
    pub iris: [f32; 3], pub lip: [f32; 3], pub body: [f32; 3], pub belly: [f32; 3], pub accent: [f32; 3], pub glow: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct Decal { pub kind: DecalKind, pub c: Vec3, pub r: f32, pub color: [f32; 3], pub strength: f32 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DecalKind { Freckles, Blush, Scar, Stripe, Eyeshadow, Tattoo }

#[derive(Default, Clone)]
pub struct Scene {
    pub pos: Vec<Vec3>, pub nrm: Vec<Vec3>, pub tan: Vec<Vec3>, pub uv: Vec<Vec2>,
    pub idx: Vec<[u32; 3]>, pub tmat: Vec<u8>, pub taux: Vec<u16>, pub two_sided: Vec<bool>,
    pub eyes: Vec<Eye>, pub decals: Vec<Decal>, pub palette: Option<Palette>,
    pub head_c: Vec3, pub head_r: f32, pub height: f32, pub head_params: Option<super::face::FaceParams>,
    pub textures: Vec<Tex>, pub imp_mats: Vec<ImpMat>,
}

/// RGBA8 texture (sRGB) for imported assets.
#[derive(Clone, Debug, Default)]
pub struct Tex { pub w: u32, pub h: u32, pub px: Vec<u8> }
impl Tex {
    /// Bilinear, wrapping, sRGB->linear.
    pub fn sample(&self, uv: Vec2) -> Vec3 {
        if self.w == 0 || self.h == 0 { return Vec3::splat(0.5); }
        let (u, v) = (uv.x - uv.x.floor(), uv.y - uv.y.floor()); let (fx, fy) = (u * self.w as f32 - 0.5, v * self.h as f32 - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor()); let (tx, ty) = (fx - x0, fy - y0);
        let g = |x: i32, y: i32| -> Vec3 { let xi = x.rem_euclid(self.w as i32) as usize; let yi = y.rem_euclid(self.h as i32) as usize; let i = (yi * self.w as usize + xi) * 4;
            Vec3::new(self.px[i] as f32, self.px[i + 1] as f32, self.px[i + 2] as f32) / 255.0 };
        let a = g(x0 as i32, y0 as i32).lerp(g(x0 as i32 + 1, y0 as i32), tx); let b = g(x0 as i32, y0 as i32 + 1).lerp(g(x0 as i32 + 1, y0 as i32 + 1), tx);
        let c = a.lerp(b, ty); Vec3::new(c.x.powf(2.2), c.y.powf(2.2), c.z.powf(2.2))
    }
}
#[derive(Clone, Debug)]
pub struct ImpMat { pub base: [f32; 4], pub rough: f32, pub metal: f32, pub albedo: Option<usize> }

impl Scene {
    pub fn push_vert(&mut self, p: Vec3, n: Vec3, t: Vec3, uv: Vec2) -> u32 { self.pos.push(p); self.nrm.push(n); self.tan.push(t); self.uv.push(uv); (self.pos.len() - 1) as u32 }
    pub fn push_tri(&mut self, a: u32, b: u32, c: u32, m: u8, aux: u16, two: bool) { self.idx.push([a, b, c]); self.tmat.push(m); self.taux.push(aux); self.two_sided.push(two); }

    /// Ellipsoid (radii in the local frame x=right, y=up, z=forward) with smooth analytic normals.
    pub fn ellipsoid(&mut self, c: Vec3, radii: Vec3, frame: Mat3, m: u8, aux: u16, lat: u32, lon: u32) {
        self.ellipsoid_patch(c, radii, frame, m, aux, lat, lon, 0.0, std::f32::consts::PI, false)
    }
    /// Latitude range `[t0,t1]` measured from local +Y (up). `two` marks double-sided shells.
    pub fn ellipsoid_patch(&mut self, c: Vec3, radii: Vec3, frame: Mat3, m: u8, aux: u16, lat: u32, lon: u32, t0: f32, t1: f32, two: bool) {
        let base = self.pos.len() as u32;
        for i in 0..=lat { let th = t0 + (t1 - t0) * i as f32 / lat as f32;
            for j in 0..=lon { let ph = std::f32::consts::TAU * j as f32 / lon as f32;
                let d = Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
                let p = c + frame * (d * radii);
                let n = (frame * (d / radii)).normalize();
                let t = (frame * Vec3::new(-ph.sin(), 0.0, ph.cos())).normalize();
                self.push_vert(p, n, t, Vec2::new(j as f32 / lon as f32, i as f32 / lat as f32));
            } }
        for i in 0..lat { for j in 0..lon {
            let a = base + i * (lon + 1) + j; let b = a + 1; let cc = a + lon + 1; let d = cc + 1;
            self.push_tri(a, b, cc, m, aux, two); self.push_tri(b, d, cc, m, aux, two);
        } }
    }
    /// Tube along a polyline with radius function of arclength fraction.
    pub fn tube(&mut self, pts: &[Vec3], radius: &dyn Fn(f32) -> f32, sides: u32, m: u8, aux: u16, cap: bool) {
        if pts.len() < 2 { return; }
        let base = self.pos.len() as u32; let n = pts.len();
        let mut lens = vec![0.0f32; n]; for i in 1..n { lens[i] = lens[i - 1] + (pts[i] - pts[i - 1]).length(); }
        let total = lens[n - 1].max(1e-6);
        let mut prev = Vec3::Y;
        for i in 0..n {
            let t = if i + 1 < n { (pts[i + 1] - pts[i]).normalize_or_zero() } else { (pts[i] - pts[i - 1]).normalize_or_zero() };
            let mut a = prev - t * prev.dot(t); if a.length() < 1e-4 { a = t.any_orthonormal_vector(); }
            let a = a.normalize(); let b = t.cross(a).normalize(); prev = a;
            let r = radius(lens[i] / total);
            for k in 0..=sides { let ph = std::f32::consts::TAU * k as f32 / sides as f32; let d = a * ph.cos() + b * ph.sin();
                self.push_vert(pts[i] + d * r, d, t, Vec2::new(lens[i] / total, k as f32 / sides as f32)); }
        }
        for i in 0..n as u32 - 1 { for k in 0..sides { let a = base + i * (sides + 1) + k; let b = a + 1; let c = a + sides + 1; let d = c + 1;
            self.push_tri(a, b, c, m, aux, false); self.push_tri(b, d, c, m, aux, false); } }
        if cap { for end in [0usize, n - 1] { let r = radius(if end == 0 { 0.0 } else { 1.0 }); let t = if end == 0 { (pts[0] - pts[1]).normalize_or_zero() } else { (pts[n - 1] - pts[n - 2]).normalize_or_zero() };
            let c = self.push_vert(pts[end] + t * r * 0.6, t, t.any_orthonormal_vector(), Vec2::ZERO);
            let ring = base + if end == 0 { 0 } else { (n as u32 - 1) * (sides + 1) };
            for k in 0..sides { if end == 0 { self.push_tri(c, ring + k + 1, ring + k, m, aux, false) } else { self.push_tri(c, ring + k, ring + k + 1, m, aux, false) } } } }
    }
    /// Cone/horn: base at `p0` radius r0 to tip along a curved path.
    pub fn horn(&mut self, pts: &[Vec3], r0: f32, m: u8, aux: u16) { self.tube(pts, &|t| r0 * (1.0 - t).powf(0.9) + 0.0008, 12, m, aux, false); }

    /// Offset shell of selected body triangles with fold displacement.
    pub fn shell(&mut self, src: &Scene, sel: &[usize], offset: f32, fold: &dyn Fn(Vec3, Vec3) -> f32, m: u8, aux: u16) {
        use std::collections::HashMap;
        let mut remap: HashMap<u32, u32> = HashMap::new();
        for &t in sel { let tri = src.idx[t]; let mut ids = [0u32; 3];
            for k in 0..3 { let v = tri[k]; ids[k] = *remap.entry(v).or_insert_with(|| { let n = src.nrm[v as usize]; let p = src.pos[v as usize]; let d = offset + fold(p, n);
                self.push_vert(p + n * d, n, src.tan[v as usize], src.uv[v as usize]) }); }
            self.push_tri(ids[0], ids[1], ids[2], m, aux, true);
        }
    }

    /// Offset shell clipped by half-spaces (`n·p + d >= 0` is inside) so garment edges are crisp planes, not mesh staircases.
    pub fn shell_clipped(&mut self, src: &Scene, sel: &[usize], offset: f32, fold: &dyn Fn(Vec3, Vec3) -> f32, planes: &[(Vec3, f32)], m: u8, aux: u16) {
        for &t in sel {
            let tri = src.idx[t];
            let mut poly: Vec<(Vec3, Vec3, Vec3, Vec2)> = (0..3).map(|k| { let v = tri[k] as usize; let n = src.nrm[v]; let p = src.pos[v]; (p + n * (offset + fold(p, n)), n, src.tan[v], src.uv[v]) }).collect();
            for (pn, pd) in planes {
                if poly.is_empty() { break; }
                let mut out = Vec::with_capacity(poly.len() + 2);
                for i in 0..poly.len() { let a = poly[i]; let b = poly[(i + 1) % poly.len()];
                    let (da, db) = (pn.dot(a.0) + pd, pn.dot(b.0) + pd);
                    if da >= 0.0 { out.push(a); }
                    if (da >= 0.0) != (db >= 0.0) { let t = da / (da - db); out.push((a.0.lerp(b.0, t), a.1.lerp(b.1, t).normalize_or_zero(), a.2.lerp(b.2, t), a.3.lerp(b.3, t))); } }
                poly = out;
            }
            if poly.len() < 3 { continue; }
            let ids: Vec<u32> = poly.iter().map(|v| self.push_vert(v.0, v.1, v.2, v.3)).collect();
            for k in 1..ids.len() - 1 { self.push_tri(ids[0], ids[k], ids[k + 1], m, aux, true); }
        }
    }
    /// Camera-agnostic hair ribbon: width along `side`, tapered.
    pub fn ribbon(&mut self, pts: &[Vec3], side: Vec3, w0: f32, w1: f32, m: u8, aux: u16, seed: f32) {
        let base = self.pos.len() as u32; let n = pts.len();
        for i in 0..n { let t = i as f32 / (n - 1) as f32; let tg = if i + 1 < n { pts[i + 1] - pts[i] } else { pts[i] - pts[i - 1] }.normalize_or_zero();
            let nn = tg.cross(side).normalize_or_zero(); let w = w0 + (w1 - w0) * t;
            let s = (side - tg * side.dot(tg)).normalize_or_zero();
            self.push_vert(pts[i] - s * w, nn, tg, Vec2::new(0.0, t)); self.push_vert(pts[i] + s * w, nn, tg, Vec2::new(1.0, t)); }
        let aux = if aux == 0 { ((seed * 131.0).abs() as u32 % 65000 + 1) as u16 } else { aux };
        for i in 0..n as u32 - 1 { let a = base + i * 2; self.push_tri(a, a + 1, a + 2, m, aux, true); self.push_tri(a + 1, a + 3, a + 2, m, aux, true); }
    }
    pub fn bounds(&self) -> (Vec3, Vec3) { let mut lo = Vec3::splat(1e9); let mut hi = Vec3::splat(-1e9); for p in &self.pos { lo = lo.min(*p); hi = hi.max(*p); } (lo, hi) }
}
