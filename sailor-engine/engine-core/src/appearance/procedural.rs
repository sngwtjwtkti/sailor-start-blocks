//! Deterministic procedural noise: integer-hash value noise, fBm, Voronoi. No RNG state, no clocks.
use glam::Vec3;

fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16; x = x.wrapping_mul(0x7feb352d); x ^= x >> 15; x = x.wrapping_mul(0x846ca68b); x ^ (x >> 16)
}
/// Hash of an integer lattice point → [0,1).
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let h = mix32((x as u32).wrapping_mul(0x9e3779b1) ^ mix32((y as u32).wrapping_add(0x85ebca6b).wrapping_mul(0xc2b2ae35) ^ mix32((z as u32).wrapping_mul(0x27d4eb2f) ^ seed)));
    (h >> 8) as f32 / 16_777_216.0
}

fn smooth(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }

pub fn value_noise(p: Vec3, seed: u32) -> f32 {
    let f = p.floor(); let (ix, iy, iz) = (f.x as i32, f.y as i32, f.z as i32);
    let (tx, ty, tz) = (smooth(p.x - f.x), smooth(p.y - f.y), smooth(p.z - f.z));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c = |dx, dy, dz| hash3(ix + dx, iy + dy, iz + dz, seed);
    l(l(l(c(0, 0, 0), c(1, 0, 0), tx), l(c(0, 1, 0), c(1, 1, 0), tx), ty), l(l(c(0, 0, 1), c(1, 0, 1), tx), l(c(0, 1, 1), c(1, 1, 1), tx), ty), tz)
}

/// Fractal noise normalised into [0,1].
pub fn fbm(p: Vec3, octaves: u32, seed: u32) -> f32 {
    let (mut a, mut f, mut sum, mut norm) = (0.5f32, 1.0f32, 0.0f32, 0.0f32);
    for o in 0..octaves.max(1) { sum += a * value_noise(p * f, seed.wrapping_add(o * 101)); norm += a; a *= 0.5; f *= 2.0 }
    sum / norm
}

/// Voronoi: (distance to nearest feature point, hash id of that cell). Scale-like patterns.
pub fn voronoi(p: Vec3, seed: u32) -> (f32, f32) {
    let f = p.floor(); let (ix, iy, iz) = (f.x as i32, f.y as i32, f.z as i32);
    let (mut best, mut id) = (f32::MAX, 0.0);
    for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 {
        let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
        let o = Vec3::new(hash3(cx, cy, cz, seed), hash3(cx, cy, cz, seed ^ 0xa5a5), hash3(cx, cy, cz, seed ^ 0x5a5a));
        let d = (Vec3::new(cx as f32, cy as f32, cz as f32) + o - p).length();
        if d < best { best = d; id = hash3(cx, cy, cz, seed ^ 0x1234) }
    } } }
    (best, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_deterministic_bounded_and_continuous() {
        let mut max_step = 0.0f32; let (mut lo, mut hi) = (1.0f32, 0.0f32);
        for i in 0..2000 {
            let p = Vec3::new(i as f32 * 0.013, (i as f32 * 0.007).sin() * 3.0, 0.4);
            let a = fbm(p, 5, 3); assert_eq!(a, fbm(p, 5, 3));
            let b = fbm(p + Vec3::X * 0.001, 5, 3);
            max_step = max_step.max((a - b).abs()); lo = lo.min(a); hi = hi.max(a);
        }
        assert!(lo >= 0.0 && hi <= 1.0 && hi - lo > 0.3, "{lo} {hi}");
        assert!(max_step < 0.03, "continuous: {max_step}");
        assert_ne!(fbm(Vec3::splat(0.3), 4, 1), fbm(Vec3::splat(0.3), 4, 2), "seed changes the pattern");
    }

    #[test]
    fn noise_statistics_are_centred() {
        let n = 20_000; let mean: f32 = (0..n).map(|i| fbm(Vec3::new(i as f32 * 0.37, i as f32 * 0.11, 0.0), 4, 9)).sum::<f32>() / n as f32;
        assert!((mean - 0.5).abs() < 0.05, "mean {mean}");
    }

    #[test]
    fn voronoi_distance_is_bounded_with_stable_ids() {
        for i in 0..500 {
            let p = Vec3::new(i as f32 * 0.31, i as f32 * 0.17, 0.2);
            let (d, id) = voronoi(p, 4);
            assert!((0.0..1.8).contains(&d) && (0.0..1.0).contains(&id));
            assert_eq!((d, id), voronoi(p, 4));
        }
    }
}
