//! Local lights, clearcoat, foliage rim and SSAO kernel math. Every function the GPU also evaluates is mirrored
//! 1:1 in shader.wgsl / ssao.wgsl and tested here on the CPU.
// CPU mirrors exist to test the shaders; the GPU is their only runtime caller.
#![cfg_attr(not(test), allow(dead_code))]
use glam::Vec3;

pub const MAX_LIGHTS: usize = 16;
/// Point light (cone_cos = POINT) or spot light (cone_cos = cosine of the outer cone angle).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct LocalLight { pub pos: Vec3, pub color: Vec3, pub intensity: f32, pub radius: f32, pub dir: Vec3, pub cone_cos: f32 }
pub const POINT: f32 = -2.0;
impl LocalLight {
    pub fn point(pos: Vec3, color: Vec3, intensity: f32, radius: f32) -> Self { Self { pos, color, intensity, radius, dir: Vec3::NEG_Y, cone_cos: POINT } }
    pub fn spot(pos: Vec3, dir: Vec3, cone_cos: f32, color: Vec3, intensity: f32, radius: f32) -> Self {
        Self { pos, color, intensity, radius, dir: dir.normalize_or(Vec3::NEG_Y), cone_cos }
    }
    /// Radiance scale this light delivers to a point (no BRDF, no N·L).
    pub fn reach(&self, p: Vec3) -> f32 {
        let d = self.pos - p; let dist = d.length();
        self.intensity * falloff(dist, self.radius) * spot_factor((-d / dist.max(1e-4)).dot(self.dir), self.cone_cos)
    }
}
/// Mirror of WGSL `light_falloff`: inverse-square, windowed so it is exactly zero at and beyond the radius.
pub fn falloff(dist: f32, radius: f32) -> f32 {
    if radius <= 0.0 { return 0.0; }
    let q = (dist / radius).powi(4); let window = (1.0 - q).clamp(0.0, 1.0);
    window * window / (dist * dist + 1.0)
}
/// Mirror of WGSL `spot_factor`: 1 for point lights, smooth 0..1 edge 0.1 wide inside a spot cone.
pub fn spot_factor(cos_angle: f32, cone_cos: f32) -> f32 {
    if cone_cos < -1.5 { return 1.0; }
    let t = ((cos_angle - cone_cos) / 0.1).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t)
}
/// Mirror of WGSL `clearcoat_fresnel`: the coat's Schlick reflectance (IOR 1.5, f0 = 0.04), scaled by coat strength.
pub fn clearcoat_fresnel(cos: f32, strength: f32) -> f32 {
    (0.04 + 0.96 * (1.0 - cos.clamp(0.0, 1.0)).powi(5)) * strength.clamp(0.0, 1.0)
}
/// Mirror of WGSL `foliage_rim`: backlit transmission (view looking toward the sun) plus a silhouette rim.
pub fn foliage_rim(v_dot_sun: f32, ndv: f32) -> f32 {
    v_dot_sun.clamp(0.0, 1.0).powi(4) * 0.55 + (1.0 - ndv.clamp(0.0, 1.0)).powi(3) * 0.25
}
pub const AO_SAMPLES: u32 = 12;
/// Mirror of ssao.wgsl `ao_kernel`: golden-spiral hemisphere (+Z) samples, denser near the centre.
pub fn ao_kernel(k: u32, n: u32) -> Vec3 {
    let z = 1.0 - (k as f32 + 0.5) / n as f32; let r = (1.0 - z * z).max(0.0).sqrt();
    let phi = k as f32 * 2.399963; let s = (k as f32 + 1.0) / n as f32; let scale = 0.1 + 0.9 * s * s;
    Vec3::new(r * phi.cos(), r * phi.sin(), z) * scale
}
/// Mirror of ssao.wgsl range check: occluders much further than the radius (silhouettes) contribute nothing.
pub fn ao_range(radius: f32, depth_gap: f32) -> f32 {
    let t = (radius / depth_gap.abs().max(1e-4)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t)
}

/// Lighting mood: sun direction/colour, ambient and sky scale. SAILOR_TIME_OF_DAY or --time-of-day picks it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum TimeOfDay { Day, Dusk, Night, /// Local solar hour 0-24 (summer, 35 degrees north): sun and sky come from the atmosphere model.
    Hour(f32) }
#[derive(Copy, Clone, Debug)]
pub struct Mood { pub sun_dir: Vec3, pub sun_color: [f32; 3], pub ambient: f32, pub sky: f32 }
impl TimeOfDay {
    pub fn parse(s: &str) -> Option<Self> { match s { "day" => Some(Self::Day), "dusk" => Some(Self::Dusk), "night" => Some(Self::Night), h => h.parse::<f32>().ok().filter(|v| (0.0..24.0).contains(v)).map(Self::Hour) } }
    pub fn from_env() -> Self { crate::envx::var("SAILOR_TIME_OF_DAY").ok().and_then(|s| Self::parse(&s)).unwrap_or(Self::Day) }
    /// The same hour under this game's clouds: the sun fades to a grey glow and shadows all but vanish, but the sky still lights everything.
    pub fn mood(self) -> Mood { let mut m = self.clear_mood(); let c = crate::environment::weather().2; if c > 0.0 { let l = m.sun_color[0] * 0.2126 + m.sun_color[1] * 0.7152 + m.sun_color[2] * 0.0722; for (x, t) in m.sun_color.iter_mut().zip([0.95, 1.0, 1.05]) { *x = (*x * (1.0 - c) + l * t * c) * (1.0 - 0.88 * c); } m.ambient *= 1.0 - 0.12 * c; } m }
    fn clear_mood(self) -> Mood {
        match self {
            Self::Day => Mood { sun_dir: Vec3::new(-0.4, -1.0, -0.3), sun_color: [3.8, 3.5, 3.0], ambient: 1.0, sky: 1.0 },
            Self::Dusk => Mood { sun_dir: Vec3::new(-0.8, -0.22, -0.5), sun_color: [2.5, 1.42, 0.78], ambient: 0.54, sky: 0.45 },
            Self::Hour(h) => {
                use crate::atmosphere as atmo; let to_sun = atmo::sun_direction(h, 172.0, 35.0); let t = atmo::sun_transmittance(to_sun);
                let lum = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
                let noon_sky = lum(atmo::radiance(Vec3::Y, atmo::sun_direction(12.0, 172.0, 35.0))).max(1e-4);
                let s = (lum(atmo::radiance(Vec3::Y, to_sun)) / noon_sky).clamp(0.0, 1.0).powf(0.35); // eyes adapt: dusk is dimmer, not black
                let boost = 1.0 / (0.45 + 0.55 * to_sun.y.max(0.0));
                // A camera white-balances for the scene: near the horizon keep the sun warm, but not so orange that soil turns blood red.
                let wb = 0.8 * (1.0 - to_sun.y.clamp(0.0, 0.6) / 0.6); let t = t.lerp(Vec3::new(1.25, 1.0, 0.68) * lum(t), wb);
                Mood { sun_dir: -to_sun, sun_color: [t.x * 4.2 * boost, t.y * 4.2 * boost, t.z * 4.2 * boost], ambient: s.max(0.06), sky: 1.0 }
            }
            Self::Night => Mood { sun_dir: Vec3::new(0.3, -1.0, 0.4), sun_color: [0.11, 0.15, 0.199], ambient: 0.34, sky: 0.06 },
        }
    }
}
/// Gold coin base colour (linear-ish sRGB tint) shared by the pickup spawn and texture tests.
pub const COIN_GOLD: [f32; 4] = [1.0, 0.76, 0.18, 1.0];
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn point_light_falloff_is_inverse_square_finite_and_zero_outside_radius() {
        assert!(falloff(0.0, 5.0).is_finite() && (falloff(0.0, 5.0) - 1.0).abs() < 1e-6);
        let mut last = f32::MAX;
        for i in 0..=100 { let f = falloff(i as f32 * 0.05, 5.0); assert!(f.is_finite() && f >= 0.0 && f <= last); last = f; }
        for d in [5.0, 5.01, 9.0, 1e6] { assert_eq!(falloff(d, 5.0), 0.0); }
        assert_eq!(falloff(1.0, 0.0), 0.0);
        // Far inside the window the curve follows 1/d^2.
        let r = falloff(2.0, 1000.0) / falloff(4.0, 1000.0); assert!((r - 17.0 / 5.0).abs() < 1e-3, "{r}");
    }
    #[test] fn spot_lights_light_inside_cone_only_and_points_everywhere() {
        let s = LocalLight::spot(Vec3::ZERO, Vec3::Z, 0.85, Vec3::ONE, 5.0, 10.0);
        assert!(s.reach(Vec3::new(0.0, 0.0, 3.0)) > 0.0);
        assert_eq!(s.reach(Vec3::new(0.0, 0.0, -3.0)), 0.0);
        assert_eq!(s.reach(Vec3::new(3.0, 0.0, 0.5)), 0.0);
        let p = LocalLight::point(Vec3::ZERO, Vec3::ONE, 5.0, 10.0);
        assert!(p.reach(Vec3::new(0.0, 0.0, -3.0)) > 0.0 && p.reach(Vec3::new(0.0, 0.0, 0.0)).is_finite());
        assert_eq!(p.reach(Vec3::new(10.5, 0.0, 0.0)), 0.0);
    }
    #[test] fn clearcoat_conserves_energy_and_rises_at_grazing() {
        for i in 0..=20 { for s in [0.0, 0.5, 1.0] {
            let f = clearcoat_fresnel(i as f32 / 20.0, s);
            assert!((0.0..=1.0).contains(&f) && (1.0 - f) + f <= 1.0 + 1e-6 && 1.0 - f >= 0.0);
        } }
        assert!((clearcoat_fresnel(1.0, 1.0) - 0.04).abs() < 1e-6 && (clearcoat_fresnel(0.0, 1.0) - 1.0).abs() < 1e-6);
        assert_eq!(clearcoat_fresnel(0.3, 0.0), 0.0);
        assert!(clearcoat_fresnel(0.1, 1.0) > clearcoat_fresnel(0.9, 1.0));
    }
    #[test] fn foliage_rim_is_bounded_and_strongest_backlit() {
        for a in -10..=10 { for b in 0..=10 { let r = foliage_rim(a as f32 / 10.0, b as f32 / 10.0); assert!((0.0..=0.8).contains(&r)); } }
        assert!(foliage_rim(1.0, 1.0) > foliage_rim(-1.0, 1.0));
    }
    #[test] fn ssao_kernel_stays_in_unit_hemisphere_and_range_check_rejects_silhouettes() {
        for k in 0..AO_SAMPLES { let s = ao_kernel(k, AO_SAMPLES); assert!(s.z > 0.0 && s.length() <= 1.0 + 1e-5 && s.length() >= 0.09, "{s}"); }
        assert!(ao_kernel(0, AO_SAMPLES).length() < ao_kernel(AO_SAMPLES - 1, AO_SAMPLES).length());
        assert_eq!(ao_range(0.6, 0.3), 1.0);
        assert!(ao_range(0.6, 20.0) < 0.01);
    }
    #[test] fn wgsl_mirrors_lighting_math() {
        let s = include_str!("shader.wgsl");
        for k in ["fn light_falloff", "pow(dist / radius, 4.0)", "fn spot_factor", "/ 0.1", "fn clearcoat_fresnel", "0.04 + 0.96", "fn foliage_rim", "* 0.55", "* 0.25"] { assert!(s.contains(k), "{k}"); }
        let a = include_str!("ssao.wgsl");
        for k in ["fn ao_kernel", "2.399963", "0.1 + 0.9 * s * s", "fn ao_range"] { assert!(a.contains(k), "{k}"); }
    }
    #[test] fn numeric_hours_follow_the_atmosphere() {
        assert_eq!(TimeOfDay::parse("17.5"), Some(TimeOfDay::Hour(17.5))); assert_eq!(TimeOfDay::parse("25"), None);
        let (noon, eve, night) = (TimeOfDay::Hour(12.0).mood(), TimeOfDay::Hour(18.9).mood(), TimeOfDay::Hour(1.0).mood());
        assert!(noon.sun_dir.y < -0.8 && noon.sun_color[0] > 2.5, "{noon:?}"); assert!(eve.sun_color[0] > eve.sun_color[2] * 2.0, "sunset sun is orange");
        assert!(noon.ambient > eve.ambient && eve.ambient >= night.ambient); assert!(night.sun_color[0] < 0.01);
    }
    #[test] fn time_of_day_moods_dim_toward_night() {
        let (d, k, n) = (TimeOfDay::Day.mood(), TimeOfDay::Dusk.mood(), TimeOfDay::Night.mood());
        assert!(d.ambient > k.ambient && k.ambient > n.ambient && d.sky > k.sky && k.sky > n.sky);
        assert!(k.sun_dir.normalize().y > -0.4, "dusk sun is low");
        assert!(k.sun_color[0] > 2.0 * k.sun_color[2], "dusk sun is warm");
        assert!(n.sun_color.iter().all(|c| *c < 0.2), "night sun is dim");
        assert_eq!(TimeOfDay::parse("dusk"), Some(TimeOfDay::Dusk)); assert_eq!(TimeOfDay::parse("noon"), None);
    }
    #[test] fn coins_are_saturated_gold() {
        let [r, g, b, _] = COIN_GOLD; assert!(r > 0.9 && g > 0.6 && g < 0.85 && b < 0.3);
    }
}
