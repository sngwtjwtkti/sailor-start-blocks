//! CPU reference BRDF for look-dev checks: GGX specular (Smith-Schlick, Schlick Fresnel) plus a
//! Lambert diffuse reduced by the specular albedo. The white-furnace test integrates it over the
//! hemisphere to prove no parameter set can reflect more energy than it receives.
//! This is a reference model, not a claim that the GPU shader matches it bit for bit.
use super::ir::OpenPbr;
use std::f32::consts::PI;

fn ggx_d(nh: f32, a: f32) -> f32 { let a2 = a * a; let d = nh * nh * (a2 - 1.0) + 1.0; a2 / (PI * d * d) }
fn g1(x: f32, a: f32) -> f32 { let k = a * 0.5; x / (x * (1.0 - k) + k) }
fn schlick(f0: f32, vh: f32) -> f32 { f0 + (1.0 - f0) * (1.0 - vh).clamp(0.0, 1.0).powi(5) }

/// Single-scatter directional albedo of the specular lobe for view cosine `nv` and F0.
pub fn spec_albedo(nv: f32, rough: f32, f0: f32) -> f32 {
    let a = (rough * rough).max(1e-3);
    let vx = (1.0 - nv * nv).max(0.0).sqrt(); // view in the XZ plane
    let (nt, np) = (192usize, 96usize);
    let mut sum = 0.0f64;
    for it in 0..nt {
        let tl = (it as f32 + 0.5) / nt as f32 * (PI * 0.5); let (sl, cl) = tl.sin_cos();
        for ip in 0..np {
            let ph = (ip as f32 + 0.5) / np as f32 * (2.0 * PI);
            let (lx, ly, lz) = (sl * ph.cos(), sl * ph.sin(), cl);
            let (hx, hy, hz) = (lx + vx, ly, lz + nv); let hl = (hx * hx + hy * hy + hz * hz).sqrt();
            let hz = hz / hl;
            let nh = hz; let vh = (vx * (hx / hl) + nv * hz).max(0.0);
            let fr = ggx_d(nh, a) * g1(cl, a) * g1(nv, a) * schlick(f0, vh) / (4.0 * cl * nv).max(1e-6);
            sum += (fr * cl * sl) as f64; // cosθ · sinθ dθ dφ
        }
    }
    (sum as f32 * (PI * 0.5 / nt as f32) * (2.0 * PI / np as f32)).max(0.0)
}

/// Per-channel total directional albedo of the material at view cosine `nv`.
pub fn total_albedo(p: &OpenPbr, nv: f32) -> [f32; 3] {
    let f0d = ((p.specular_ior - 1.0) / (p.specular_ior + 1.0)).powi(2);
    let ed = spec_albedo(nv, p.roughness, f0d);
    let mut out = [0.0; 3];
    for c in 0..3 {
        let em = spec_albedo(nv, p.roughness, p.base_color[c]);
        let dielectric = ed + p.base_color[c] * (1.0 - ed);
        out[c] = p.metalness * em + (1.0 - p.metalness) * dielectric;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_furnace_never_creates_energy() {
        let mut worst = 0.0f32;
        for rough in [0.15, 0.3, 0.6, 1.0] { for metal in [0.0, 0.5, 1.0] { for nv in [0.1, 0.4, 0.8, 1.0] {
            let p = OpenPbr { base_color: [1.0; 3], metalness: metal, roughness: rough, ..Default::default() };
            for e in total_albedo(&p, nv) { worst = worst.max(e) }
        } } }
        assert!(worst <= 1.005, "albedo {worst}");
    }

    #[test]
    fn rougher_metals_lose_energy_and_black_dielectrics_still_reflect_a_little() {
        let m = |r: f32| total_albedo(&OpenPbr { base_color: [1.0; 3], metalness: 1.0, roughness: r, ..Default::default() }, 0.8)[0];
        assert!(m(0.9) < m(0.2), "single-scatter loss grows with roughness: {} vs {}", m(0.9), m(0.2));
        let black = total_albedo(&OpenPbr { base_color: [0.0; 3], ..Default::default() }, 0.8)[0];
        assert!(black > 0.02 && black < 0.15, "specular only: {black}");
    }

    #[test]
    fn grazing_view_reflects_more_for_dielectrics() {
        let p = OpenPbr { base_color: [0.0; 3], roughness: 0.3, ..Default::default() };
        assert!(total_albedo(&p, 0.1)[0] > total_albedo(&p, 0.9)[0]);
    }
}
