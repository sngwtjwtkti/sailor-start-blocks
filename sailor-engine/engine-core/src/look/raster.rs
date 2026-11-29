//! Deterministic CPU triangle rasteriser with perspective-correct barycentrics (used for the G-buffer, shadow map and outline hull).
use super::scene::Scene;
use glam::{Mat4, Vec3, Vec4};

#[derive(Clone)]
pub struct Cam { pub vp: Mat4, pub eye: Vec3, pub w: usize, pub h: usize, pub near: f32, pub far: f32, pub view: Mat4 }

impl Cam {
    pub fn persp(eye: Vec3, target: Vec3, fov_deg: f32, w: usize, h: usize) -> Cam {
        let near = 0.05; let far = 80.0;
        let view = Mat4::look_at_rh(eye, target, Vec3::Y); let proj = Mat4::perspective_rh(fov_deg.to_radians(), w as f32 / h as f32, near, far);
        Cam { vp: proj * view, eye, w, h, near, far, view }
    }
    pub fn ortho(eye: Vec3, target: Vec3, half: f32, depth: f32, w: usize, h: usize) -> Cam {
        let view = Mat4::look_at_rh(eye, target, if (target - eye).normalize().y.abs() > 0.99 { Vec3::Z } else { Vec3::Y });
        let proj = Mat4::orthographic_rh(-half, half, -half, half, 0.0, depth);
        Cam { vp: proj * view, eye, w, h, near: 0.0, far: depth, view }
    }
    pub fn project(&self, p: Vec3) -> (f32, f32, f32, f32) {
        let c: Vec4 = self.vp * p.extend(1.0); let iw = 1.0 / c.w;
        ((c.x * iw * 0.5 + 0.5) * self.w as f32, (1.0 - (c.y * iw * 0.5 + 0.5)) * self.h as f32, c.z * iw, c.w)
    }
    pub fn view_dir(&self, p: Vec3) -> Vec3 { (self.eye - p).normalize() }
    /// Linear eye-space depth from NDC z (perspective).
    pub fn linear(&self, z: f32) -> f32 { self.near * self.far / (self.far - z * (self.far - self.near)) }
}

pub struct GBuf { pub w: usize, pub h: usize, pub depth: Vec<f32>, pub tri: Vec<u32>, pub b1: Vec<f32>, pub b2: Vec<f32> }
pub const NONE: u32 = u32::MAX;

pub fn raster(sc: &Scene, cam: &Cam, cull_back: bool, flip: bool, filter: &(dyn Fn(usize) -> bool + Sync)) -> GBuf {
    let (w, h) = (cam.w, cam.h);
    let proj: Vec<(f32, f32, f32, f32)> = sc.pos.iter().map(|p| cam.project(*p)).collect();
    let nthreads = 2usize; let rows = (h + nthreads - 1) / nthreads;
    let mut bands: Vec<GBuf> = Vec::new();
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..nthreads).map(|ti| { let proj = &proj; s.spawn(move || {
            let (y0, y1) = (ti * rows, ((ti + 1) * rows).min(h)); let bh = y1.saturating_sub(y0);
            let mut g = GBuf { w, h: bh, depth: vec![f32::INFINITY; w * bh], tri: vec![NONE; w * bh], b1: vec![0.0; w * bh], b2: vec![0.0; w * bh] };
            for (ti2, t) in sc.idx.iter().enumerate() {
                if !filter(ti2) { continue; }
                let (p0, p1, p2) = (proj[t[0] as usize], proj[t[1] as usize], proj[t[2] as usize]);
                if p0.3 <= cam.near * 0.5 && cam.near > 0.01 || p1.3 <= cam.near * 0.5 && cam.near > 0.01 || p2.3 <= cam.near * 0.5 && cam.near > 0.01 { continue; }
                let area = (p1.0 - p0.0) * (p2.1 - p0.1) - (p2.0 - p0.0) * (p1.1 - p0.1);
                if area.abs() < 1e-12 { continue; }
                let front = if flip { area > 0.0 } else { area < 0.0 };
                if cull_back && !sc.two_sided[ti2] && !front { continue; }
                let minx = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as i32; let maxx = p0.0.max(p1.0).max(p2.0).ceil().min(w as f32 - 1.0) as i32;
                let miny = (p0.1.min(p1.1).min(p2.1).floor().max(y0 as f32)) as i32; let maxy = (p0.1.max(p1.1).max(p2.1).ceil().min(y1 as f32 - 1.0)) as i32;
                if minx > maxx || miny > maxy { continue; }
                let inv = 1.0 / area; let (iw0, iw1, iw2) = (1.0 / p0.3, 1.0 / p1.3, 1.0 / p2.3);
                for y in miny..=maxy { for x in minx..=maxx {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let l1 = ((px - p0.0) * (p2.1 - p0.1) - (p2.0 - p0.0) * (py - p0.1)) * inv;
                    let l2 = ((p1.0 - p0.0) * (py - p0.1) - (px - p0.0) * (p1.1 - p0.1)) * inv;
                    let l0 = 1.0 - l1 - l2;
                    if l0 < -1e-5 || l1 < -1e-5 || l2 < -1e-5 { continue; }
                    let z = l0 * p0.2 + l1 * p1.2 + l2 * p2.2;
                    let i = (y as usize - y0) * w + x as usize;
                    if z < g.depth[i] && z >= 0.0 {
                        g.depth[i] = z; g.tri[i] = ti2 as u32;
                        let (a, b, c) = (l0 * iw0, l1 * iw1, l2 * iw2); let s = 1.0 / (a + b + c); g.b1[i] = b * s; g.b2[i] = c * s;
                    }
                } }
            }
            g }) }).collect();
        for hh in hs { bands.push(hh.join().unwrap()); }
    });
    let mut out = GBuf { w, h, depth: vec![], tri: vec![], b1: vec![], b2: vec![] };
    for b in bands { out.depth.extend(b.depth); out.tri.extend(b.tri); out.b1.extend(b.b1); out.b2.extend(b.b2); }
    out
}
