//! Character-only optical math for the low-cost curvature LUT fallback.
//! Default screen-space diffusion lives in subsurface.rs; neither path is measured multilayer/path-traced skin.
use glam::Vec3;

/// Gaussian mixture fitted to a broad skin diffusion profile, distances in millimetres.
/// Channel weights sum to one; red travels further than green and blue.
const VARIANCE: [f32; 6] = [0.0064, 0.0484, 0.187, 0.567, 1.99, 7.41];
const WEIGHTS: [[f32; 3]; 6] = [
    [0.233, 0.455, 0.649], [0.100, 0.336, 0.344], [0.118, 0.198, 0.0],
    [0.113, 0.007, 0.007], [0.358, 0.004, 0.0], [0.078, 0.0, 0.0],
];

/// Convolve cosine irradiance around a curved surface with the radial diffusion profile.
/// Curvature is inverse millimetres; a flat surface converges exactly to Lambert.
pub fn diffusion(ndl: f32, curvature: f32) -> Vec3 {
    let theta = ndl.clamp(-1.0, 1.0).acos();
    let k = curvature.clamp(0.0, 1.0);
    let mut result = Vec3::ZERO;
    for (variance, weight) in VARIANCE.iter().zip(WEIGHTS) {
        let sigma = variance.sqrt();
        let mut sum = 0.0; let mut norm = 0.0;
        for sample in 0..32 {
            let u = -3.5 + (sample as f32 + 0.5) * 7.0 / 32.0;
            let w = (-0.5 * u * u).exp();
            sum += (theta + u * sigma * k).cos().max(0.0) * w; norm += w;
        }
        result += Vec3::from(weight) * (sum / norm);
    }
    result.clamp(Vec3::ZERO, Vec3::ONE)
}

/// Generated colour-array layer, encoded sRGB because the renderer decodes that array.
pub fn diffusion_map(size: u32) -> Vec<u8> {
    // Compute a compact table once, then bilinearly expand to the existing texture dimensions.
    let n = 64usize;
    let table: Vec<Vec3> = (0..n*n).map(|i| diffusion((i % n) as f32 / (n-1) as f32 * 2.0 - 1.0, (i / n) as f32 / (n-1) as f32)).collect();
    let mut bytes = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size { for x in 0..size {
        let fx = x as f32 / (size-1) as f32 * (n-1) as f32;
        let fy = y as f32 / (size-1) as f32 * (n-1) as f32;
        let (a,b) = ((fx as usize).min(n-2), (fy as usize).min(n-2));
        let c = table[b*n+a].lerp(table[b*n+a+1], fx-a as f32)
            .lerp(table[(b+1)*n+a].lerp(table[(b+1)*n+a+1], fx-a as f32), fy-b as f32);
        bytes.extend(c.to_array().map(|v| (v.clamp(0.0,1.0).powf(1.0/2.2)*255.0).round() as u8)); bytes.push(255);
    } }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn flat_skin_preserves_lambert_energy() {
        for d in [-1.0, -0.5, 0.0, 0.5, 1.0] { assert!((diffusion(d, 0.0)-Vec3::splat(d.max(0.0))).length() < 1e-5); }
    }
    #[test] fn skin_diffuses_red_further_at_the_shadow_terminator() {
        let c = diffusion(-0.2, 0.4); assert!(c.x > c.y && c.y > c.z && c.x > 0.01);
        assert_eq!(diffusion(-1.0, 0.0), Vec3::ZERO);
    }
    #[test] fn diffusion_is_bounded_and_repeatable() {
        for k in 0..20 { for d in 0..40 { let c = diffusion(d as f32/20.0-1.0,k as f32/20.0); assert!(c.is_finite() && c.min_element() >= 0.0 && c.max_element() <= 1.0); } }
        let a = diffusion_map(64); assert_eq!(a.len(),64*64*4); assert_eq!(a,diffusion_map(64));
    }
}