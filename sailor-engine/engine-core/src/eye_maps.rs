//! Eye texture set baked in the eyeball's spherical layout (u = azimuth/2π + 0.5, v = angle from the gaze axis / π):
//! RGB albedo with a fibrous iris (radial stroma fibres, crypts, collarette, darker limbal ring, pupil), veined sclera that
//! warms and greys towards the back; alpha carries iris relief. Deterministic from (iris colour, seed).
use glam::{Vec2, Vec3};

fn h(x: i32, y: i32, s: u32) -> f32 { let mut v = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ s.wrapping_mul(0x9e3779b9); v ^= v >> 13; v = v.wrapping_mul(0x5bd1e995); v ^= v >> 15; (v & 0xffffff) as f32 / 16777216.0 }
fn vn(p: Vec2, s: u32) -> f32 { let b = p.floor(); let f = p - b; let w = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let g = |x: i32, y: i32| h(b.x as i32 + x, b.y as i32 + y, s); let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(g(0, 0), g(1, 0), w.x), l(g(0, 1), g(1, 1), w.x), w.y) }
fn fbm(p: Vec2, s: u32) -> f32 { let mut a = 0.0; let mut m = 0.5; let mut q = p; for o in 0..5 { a += vn(q, s + o) * m; q *= 2.1; m *= 0.5; } a }
fn sm(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

pub const PUPIL: f32 = 0.19; pub const IRIS: f32 = 0.56;

/// `iris_lin`: linear base iris colour (e.g. hazel brown).
pub fn bake(iris_lin: Vec3, seed: u32, w: u32) -> image::RgbaImage {
    let hgt = w / 2; let mut img = image::RgbaImage::new(w, hgt);
    let enc = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
    for y in 0..hgt { for x in 0..w {
        let az = (x as f32 + 0.5) / w as f32 * std::f32::consts::TAU; let th = (y as f32 + 0.5) / hgt as f32 * std::f32::consts::PI;
        let (c, relief) = if th < IRIS + 0.03 {
            let t = ((th - PUPIL) / (IRIS - PUPIL)).clamp(0.0, 1.0);
            // stroma fibres: thin radial streaks modulated along the radius, wavy
            let fib = vn(Vec2::new(az * 60.0 + 3.0 * fbm(Vec2::new(t * 4.0, az * 3.0), seed), t * 2.0), seed + 1);
            let fib2 = vn(Vec2::new(az * 140.0, t * 6.0), seed + 2);
            let crypt = sm(0.62, 0.8, fbm(Vec2::new(az * 9.0, t * 7.0), seed + 3)) * sm(0.2, 0.4, t) * (1.0 - sm(0.7, 0.9, t));
            let collarette = (-((t - 0.32) / 0.06).powi(2)).exp();
            let inner = iris_lin * Vec3::new(1.25, 1.05, 0.7) * 1.4; // warm ring near the pupil (hazel)
            let mut c = iris_lin.lerp(inner, (1.0 - sm(0.15, 0.45, t)) * 0.7);
            c *= 0.55 + 0.6 * fib * (0.7 + 0.3 * fib2);
            c *= 1.0 - 0.45 * crypt; c = c.lerp(inner * 1.1, collarette * 0.35);
            c *= 1.0 - 0.7 * sm(0.78, 1.0, t); // limbal ring
            if th < PUPIL { c = Vec3::new(0.003, 0.003, 0.004); }
            let limbus = sm(IRIS - 0.01, IRIS + 0.03, th);
            let sclera = Vec3::new(0.56, 0.52, 0.49);
            (c.lerp(sclera * 0.8, limbus), (0.4 + 0.4 * fib - 0.3 * crypt).clamp(0.0, 1.0))
        } else {
            // sclera: slightly blue-grey near the limbus, warmer and redder towards the canthi, branching veins
            let r = (th - IRIS) / (std::f32::consts::PI - IRIS);
            let mut c = Vec3::new(0.60, 0.57, 0.55).lerp(Vec3::new(0.62, 0.50, 0.46), sm(0.15, 0.6, r));
            let lat = (az.cos()).abs(); // canthi lie along the horizontal axis
            let vein_field = fbm(Vec2::new(az * 10.0, th * 6.0), seed + 4);
            let v1 = 1.0 - sm(0.0, 0.03, (vein_field - 0.5).abs());
            let v2 = 1.0 - sm(0.0, 0.02, (fbm(Vec2::new(az * 25.0, th * 14.0), seed + 5) - 0.5).abs());
            let veins = (v1 * 0.8 + v2 * 0.5) * sm(0.05, 0.35, r) * (0.35 + 0.65 * lat);
            c = c.lerp(Vec3::new(0.55, 0.12, 0.10), veins * 0.55);
            c *= 1.0 - 0.06 * (fbm(Vec2::new(az * 30.0, th * 30.0), seed + 6) - 0.5);
            (c, 0.0)
        };
        img.put_pixel(x, y, image::Rgba([enc(c.x), enc(c.y), enc(c.z), (relief * 255.0) as u8]));
    } }
    img
}
