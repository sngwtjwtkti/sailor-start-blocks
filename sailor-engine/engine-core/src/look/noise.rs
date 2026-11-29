//! Deterministic procedural noise (CPU reference for the future WGSL mirror).
use glam::Vec3;

#[inline] pub fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ (z as u32).wrapping_mul(0xcb1ab31f);
    h ^= h >> 13; h = h.wrapping_mul(0x85ebca6b); h ^= h >> 16; h = h.wrapping_mul(0xc2b2ae35); h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}
#[inline] fn fade(t: f32) -> f32 { t * t * t * (t * (t * 6.0 - 15.0) + 10.0) }
pub fn vnoise(p: Vec3) -> f32 {
    let (ix, iy, iz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let (fx, fy, fz) = (fade(p.x - ix as f32), fade(p.y - iy as f32), fade(p.z - iz as f32));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c = |dx, dy, dz| hash3(ix + dx, iy + dy, iz + dz);
    l(l(l(c(0, 0, 0), c(1, 0, 0), fx), l(c(0, 1, 0), c(1, 1, 0), fx), fy), l(l(c(0, 0, 1), c(1, 0, 1), fx), l(c(0, 1, 1), c(1, 1, 1), fx), fy), fz)
}
pub fn fbm(p: Vec3, oct: u32) -> f32 {
    let (mut a, mut s, mut f) = (0.5, 0.0, 1.0);
    for _ in 0..oct { s += a * vnoise(p * f); a *= 0.5; f *= 2.03; }
    s
}
/// Worley noise: (distance to nearest feature, distance to second nearest, cell id hash).
pub fn cellular(p: Vec3) -> (f32, f32, f32) {
    let (ix, iy, iz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0f32);
    for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
        let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
        let o = Vec3::new(hash3(cx, cy, cz), hash3(cx + 17, cy - 5, cz + 3), hash3(cx - 9, cy + 11, cz + 29));
        let q = Vec3::new(cx as f32, cy as f32, cz as f32) + o;
        let d = (q - p).length();
        if d < d1 { d2 = d1; d1 = d; id = hash3(cx + 101, cy + 7, cz - 13); } else if d < d2 { d2 = d; }
    }}}
    (d1, d2, id)
}
pub fn hash_u(mut x: u64) -> f32 { x ^= x >> 33; x = x.wrapping_mul(0xff51afd7ed558ccd); x ^= x >> 33; x = x.wrapping_mul(0xc4ceb9fe1a85ec53); x ^= x >> 33; (x & 0xff_ffff) as f32 / 16_777_216.0 }
pub fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
