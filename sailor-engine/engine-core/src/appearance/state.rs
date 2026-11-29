//! Surface state: wetness, dirt and wear evolve over time and modify material parameters while
//! keeping them physically valid. State 0 is the identity.
use super::ir::OpenPbr;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceState { pub wetness: f32, pub dirt: f32, pub wear: f32 }
impl SurfaceState { pub const CLEAN: SurfaceState = SurfaceState { wetness: 0.0, dirt: 0.0, wear: 0.0 }; }

#[derive(Debug, Clone, Copy)]
pub struct Environment { pub rain: f32, pub dust: f32, pub abrasion: f32 }

/// Advance the state by `dt` seconds. Wear only ever increases; rain wets and washes; dry air dries.
pub fn step(s: SurfaceState, env: Environment, dt: f32) -> SurfaceState {
    let rain = env.rain.clamp(0.0, 1.0);
    let wetness = (s.wetness + rain * 0.8 * dt - s.wetness * 0.1 * (1.0 - rain) * dt).clamp(0.0, 1.0);
    let dirt = (s.dirt + env.dust.clamp(0.0, 1.0) * 0.05 * dt - rain * 0.1 * dt * s.dirt).clamp(0.0, 1.0);
    let wear = (s.wear + env.abrasion.clamp(0.0, 1.0) * 0.02 * dt).clamp(s.wear, 1.0);
    SurfaceState { wetness, dirt, wear }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

pub fn apply(p: &OpenPbr, s: &SurfaceState, dirt_color: [f32; 3]) -> OpenPbr {
    let mut o = p.clone();
    let (w, d, x) = (s.wetness.clamp(0.0, 1.0), s.dirt.clamp(0.0, 1.0), s.wear.clamp(0.0, 1.0));
    // wear: coating chips away, surface roughens
    o.coat_weight *= 1.0 - x;
    o.roughness = lerp(o.roughness, (o.roughness + 0.3).min(1.0), x);
    // dirt: covers colour and hides metal, matte
    for i in 0..3 { o.base_color[i] = lerp(o.base_color[i], dirt_color[i], d * 0.7) }
    o.roughness = lerp(o.roughness, 0.9, d * 0.6);
    o.metalness *= 1.0 - d * 0.8;
    // wetness: darker diffuse, smoother, thin water coat
    for c in o.base_color.iter_mut() { *c *= 1.0 - 0.35 * w * (1.0 - o.metalness) }
    o.roughness = lerp(o.roughness, 0.08, w * 0.8);
    o.coat_weight = o.coat_weight.max(w * 0.9);
    if w > 0.0 { o.coat_roughness = lerp(o.coat_roughness, 0.03, w) }
    o.clamp();
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> OpenPbr { OpenPbr { base_color: [0.4, 0.3, 0.2], roughness: 0.6, coat_weight: 0.3, ..Default::default() } }

    #[test]
    fn clean_state_is_the_identity() { assert_eq!(apply(&base(), &SurfaceState::CLEAN, [0.2, 0.15, 0.1]), base()) }

    #[test]
    fn every_state_yields_valid_parameters() {
        for w in [0.0, 0.5, 1.0] { for d in [0.0, 0.5, 1.0] { for x in [0.0, 0.5, 1.0] {
            let mut m = base(); m.metalness = 1.0; m.subsurface_weight = 0.0;
            for p in [base(), m] { let o = apply(&p, &SurfaceState { wetness: w, dirt: d, wear: x }, [0.2, 0.15, 0.1]); assert!(o.validate().is_empty(), "{:?}", o.validate()) }
        } } }
    }

    #[test]
    fn wetter_is_smoother_and_darker_dirtier_is_closer_to_dirt() {
        let mut prev_r = 2.0; let mut prev_l = 2.0;
        for k in 0..=10 { let w = k as f32 / 10.0; let o = apply(&base(), &SurfaceState { wetness: w, dirt: 0.0, wear: 0.0 }, [0.2; 3]);
            assert!(o.roughness <= prev_r + 1e-6); assert!(o.base_color[0] <= prev_l + 1e-6); prev_r = o.roughness; prev_l = o.base_color[0] }
        let dc = [0.2, 0.15, 0.1]; let mut prev = f32::MAX;
        for k in 0..=10 { let o = apply(&base(), &SurfaceState { wetness: 0.0, dirt: k as f32 / 10.0, wear: 0.0 }, dc);
            let dist = (0..3).map(|i| (o.base_color[i] - dc[i]).abs()).sum::<f32>(); assert!(dist <= prev + 1e-6); prev = dist }
    }

    #[test]
    fn time_evolution_wear_is_monotone_rain_wets_and_dry_air_dries() {
        let mut s = SurfaceState::CLEAN; let mut last_wear = 0.0;
        for _ in 0..200 { s = step(s, Environment { rain: 0.0, dust: 0.5, abrasion: 1.0 }, 0.5); assert!(s.wear >= last_wear); last_wear = s.wear }
        assert!(s.dirt > 0.2 && s.wear > 0.5);
        let mut wet = s; for _ in 0..40 { wet = step(wet, Environment { rain: 1.0, dust: 0.0, abrasion: 0.0 }, 0.5) }
        assert!(wet.wetness > 0.95 && wet.dirt < s.dirt, "rain wets and washes");
        let mut dry = wet; for _ in 0..400 { dry = step(dry, Environment { rain: 0.0, dust: 0.0, abrasion: 0.0 }, 0.5) }
        assert!(dry.wetness < 0.05, "dries: {}", dry.wetness);
    }
}
