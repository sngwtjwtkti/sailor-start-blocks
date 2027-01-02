//! Per-game environment: biome, time of day, density and focal point. Data in the game file (`environment`), never engine code:
//! Horizon picks values, `scenedir` composes the landscape, `art_director` scores it, `lighting::TimeOfDay` lights it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Biome { #[default] Forest, Meadow, Rocky, Grove }

/// Named lighting moods; each maps to one existing `TimeOfDay` so the sky, sun and ambient stay on the physical atmosphere model.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mood { Dawn, Morning, Noon, GoldenHour, Dusk, Night }

/// Mix of tree / bush / rock and instances per 100 m² in the near, mid and far bands.
#[derive(Clone, Copy, Debug)]
pub struct Profile { pub mix: [f32; 3], pub density: [f32; 3], pub min_kinds: usize, /// Share of bush slots that become ferns (kind 3) and logs (kind 4).
    pub under: [f32; 2] }

impl Biome {
    /// How strongly the ground reads as forest floor (moss, leaf litter, dappled light).
    pub fn floor(self) -> f32 { match self { Biome::Forest => 1.0, Biome::Grove => 0.7, Biome::Meadow => 0.0, Biome::Rocky => 0.15 } }
    pub fn profile(self) -> Profile {
        match self {
            Biome::Forest => Profile { mix: [0.62, 0.28, 0.10], density: [1.4, 2.8, 4.0], min_kinds: 3, under: [0.45, 0.14] },
            Biome::Meadow => Profile { mix: [0.14, 0.56, 0.30], density: [0.25, 0.4, 0.6], min_kinds: 3, under: [0.18, 0.04] },
            Biome::Rocky => Profile { mix: [0.10, 0.14, 0.76], density: [0.35, 0.6, 0.8], min_kinds: 3, under: [0.05, 0.03] },
            Biome::Grove => Profile { mix: [0.80, 0.14, 0.06], density: [0.12, 0.4, 1.0], min_kinds: 2, under: [0.30, 0.10] },
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EnvSpec {
    #[serde(default)] pub biome: Biome,
    /// A named mood, or `hour` for an exact solar hour (0..24); `hour` wins.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mood: Option<Mood>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub hour: Option<f32>,
    /// 0.2..2.0 times the biome's natural density (1 = as authored).
    #[serde(default = "d_density")] pub density: f32,
    /// Thickness of the air: haze, fog and mist, 0..4 (1 = today's clear look, 2-3 = misty morning, 0 = crystal clear).
    #[serde(default = "d_air")] pub air: f32,
    /// Rain, 0 to 1: falling drops, soaked and darker surfaces, puddles that mirror the scene, and a closed grey sky.
    #[serde(default)] pub rain: f32,
    /// Cloud cover, 0 to 1 (rain brings its own). 1 = a soft grey day without shadows.
    #[serde(default)] pub clouds: f32,
    #[serde(default = "d_seed")] pub seed: u32,
    /// Replace the natural plant scatter: `false` gives a bare world (cities, ice fields, deserts) that the game fills with its own models.
    #[serde(default = "d_true")] pub plants: bool,
    /// The ground itself (snow, asphalt, sand, lava rock...). Absent = natural grass, dirt and rock by height.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ground: Option<Ground>,
    /// Ground position `[x, z]` the scene is composed toward (default: straight ahead of the player start, down -Z).
    #[serde(default, skip_serializing_if = "Option::is_none")] pub focal: Option<[f32; 2]>,
}
fn d_true() -> bool { true }
/// Two ground tones that mix in soft patches, plus how shiny the surface is (0.05 = wet glass, 1 = dry dust).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Ground { pub color: [f32; 3], pub patch: [f32; 3], #[serde(default = "d_ground_rough")] pub rough: f32,
    /// Photo scan the ground is made of (asphalt, paving, gravel, concrete, brick, stone...). Default asphalt.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub scan: Option<crate::game::Surface> }
fn d_ground_rough() -> f32 { 0.8 }
impl Ground { pub fn issues(&self) -> Vec<String> { let mut v = vec![]; if self.color.iter().chain(self.patch.iter()).any(|c| !(0.0..=1.0).contains(c)) { v.push("ground colours are 0..1 per channel".into()); } if !(0.04..=1.0).contains(&self.rough) { v.push("ground rough must be 0.04..1".into()); } v } }
fn d_density() -> f32 { 1.0 }
fn d_air() -> f32 { 1.0 }
fn d_seed() -> u32 { 1 }
static WEATHER: std::sync::Mutex<(f32, f32, f32, f32)> = std::sync::Mutex::new((0.0, 0.0, 0.0, 0.0));
/// (rain, wetness, clouds, night) of the game being drawn.
pub fn weather() -> (f32, f32, f32, f32) { *WEATHER.lock().unwrap_or_else(|e| e.into_inner()) }
/// 0 by day, about half at dusk, 1 at night.
pub fn nightness(e: &EnvSpec) -> f32 { match e.time_arg().as_deref() { Some("night") => 1.0, Some("dusk") => 0.55, Some(h) => h.parse::<f32>().map_or(0.0, |h| if !(5.0..19.6).contains(&h) { 1.0 } else { 0.0 }), None => 0.0 } }
pub fn set_weather(e: Option<&EnvSpec>) {
    let w = e.map_or((0.0, 0.0, 0.0, 0.0), |e| { let r = e.rain.clamp(0.0, 1.0); let night = nightness(e);
        (r, if r > 0.0 { 0.55 + 0.45 * r } else { 0.0 }, e.clouds.clamp(0.0, 1.0).max(if r > 0.0 { 0.85 + 0.15 * r } else { 0.0 }), night) }); *WEATHER.lock().unwrap_or_else(|e| e.into_inner()) = w;
}
static INDOORS: std::sync::Mutex<Vec<(glam::Vec3, glam::Vec3)>> = std::sync::Mutex::new(Vec::new());
/// Roofed boxes of the game being drawn (building.rs).
pub fn set_indoors(v: Vec<(glam::Vec3, glam::Vec3)>) { *INDOORS.lock().unwrap_or_else(|e| e.into_inner()) = v; }
fn indoors_text() -> String { let v = INDOORS.lock().unwrap_or_else(|e| e.into_inner()).clone(); if v.is_empty() { return "return 0.0;".into(); } v.iter().map(|(a, b)| format!("if (all(p > vec3<f32>({:?}, {:?}, {:?})) && all(p < vec3<f32>({:?}, {:?}, {:?}))) {{ return 1.0; }} ", a.x, a.y, a.z, b.x, b.y, b.z)).collect::<String>() + "return 0.0;" }
/// Writes the weather into a shader's constants. Constants cost nothing in a game without weather: the compiler drops the code.
pub fn weathered(src: &str) -> String { let (r, w, c, n) = weather(); src.replacen("fn indoors(p: vec3<f32>) -> f32 { return 0.0; }", &format!("fn indoors(p: vec3<f32>) -> f32 {{ {} }}", indoors_text()), 1).replacen("const RAIN: f32 = 0.0; const WET: f32 = 0.0; const CLOUDY: f32 = 0.0; const NIGHT: f32 = 0.0;", &format!("const RAIN: f32 = {r:?}; const WET: f32 = {w:?}; const CLOUDY: f32 = {c:?}; const NIGHT: f32 = {n:?};"), 1) }
impl Default for EnvSpec { fn default() -> Self { Self { biome: Biome::Forest, mood: None, hour: None, density: 1.0, air: 1.0, rain: 0.0, clouds: 0.0, seed: 1, plants: true, ground: None, focal: None } } }

impl EnvSpec {
    /// The `SAILOR_TIME_OF_DAY` value for this environment (`day`, `dusk`, `night` or an hour), if it sets one.
    pub fn time_arg(&self) -> Option<String> {
        if let Some(h) = self.hour { return Some(format!("{h}")); }
        self.mood.map(|m| match m { Mood::Dawn => "5.8".into(), Mood::Morning => "9".into(), Mood::Noon => "day".into(), Mood::GoldenHour => "18.6".into(), Mood::Dusk => "dusk".into(), Mood::Night => "night".into() })
    }
    /// Path/message pairs for the project validator.
    pub fn issues(&self) -> Vec<(&'static str, &'static str)> {
        let mut v = vec![];
        if !(0.2..=2.0).contains(&self.density) { v.push(("environment.density", "density must be 0.2 to 2.0")); }
        if !(0.0..=4.0).contains(&self.air) { v.push(("environment.air", "air must be 0 to 4 (1 = clear day, 2-3 = mist)")); }
        for (n, x) in [("environment.rain", self.rain), ("environment.clouds", self.clouds)] { if !(0.0..=1.0).contains(&x) { v.push((n, "must be 0 to 1")); } }
        if let Some(h) = self.hour { if !(0.0..24.0).contains(&h) { v.push(("environment.hour", "hour must be 0 to 24")); } }
        if let Some(f) = self.focal { if !f.iter().all(|x| x.is_finite() && x.abs() <= crate::terrain::EXTENT * 0.9) { v.push(("environment.focal", "focal point must lie inside the landscape (within 81 m of the centre)")); } }
        if let Some(g) = &self.ground { if g.color.iter().chain(g.patch.iter()).any(|c| !(0.0..=1.0).contains(c)) { v.push(("environment.ground", "ground colours are 0..1 per channel")); } if !(0.04..=1.0).contains(&g.rough) { v.push(("environment.ground.rough", "rough must be 0.04 to 1")); } }
        v
    }
}

/// Make the renderer light the scene the way the game asks, unless the operator already chose a time with SAILOR_TIME_OF_DAY / --time-of-day.
pub fn apply_time_of_day(env: &EnvSpec) {
    if crate::envx::var("SAILOR_TIME_OF_DAY").is_err() { if let Some(t) = env.time_arg() { crate::envx::set("SAILOR_TIME_OF_DAY", &t.to_string()); } }
}

#[cfg(test)]
mod weather_tests {
    use super::*;
    fn rainy() -> EnvSpec { EnvSpec { mood: Some(Mood::Night), rain: 0.8, ..Default::default() } }
    #[test] fn both_shaders_agree_where_the_puddles_are() { let cut = |s: &str| { let a = s.find("// --- Rain on the ground").unwrap(); let e = "// --- end of rain on the ground ---"; s[a..s.find(e).unwrap()].to_string() }; assert_eq!(cut(include_str!("shader.wgsl")), cut(include_str!("tonemap.wgsl"))); }
    #[test] fn weather_reaches_both_shaders_and_they_stay_valid() {
        // Written out by hand: the weather itself is one setting for the whole process, and other tests are drawing.
        for s in [include_str!("shader.wgsl"), include_str!("tonemap.wgsl")] { let k = "const RAIN: f32 = 0.0; const WET: f32 = 0.0; const CLOUDY: f32 = 0.0; const NIGHT: f32 = 0.0;"; assert!(s.contains(k)); let t = s.replacen(k, "const RAIN: f32 = 0.8; const WET: f32 = 0.9; const CLOUDY: f32 = 1.0; const NIGHT: f32 = 1.0;", 1);
            let m = naga::front::wgsl::parse_str(&t).expect("parses"); naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&m).expect("valid"); } }
    #[test] fn rain_brings_wet_ground_and_clouds_and_only_real_numbers_are_accepted() { let e = rainy(); assert!(e.issues().is_empty()); assert_eq!(EnvSpec { rain: 1.5, clouds: -0.1, ..Default::default() }.issues().len(), 2); assert!(EnvSpec { rain: f32::NAN, ..Default::default() }.issues().len() == 1); }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn air_defaults_to_clear_and_is_validated() {
        assert_eq!(EnvSpec::default().air, 1.0);
        let e: EnvSpec = serde_json::from_str(r#"{"air":2.5}"#).unwrap(); assert!(e.issues().is_empty());
        let e: EnvSpec = serde_json::from_str(r#"{"air":9}"#).unwrap(); assert!(e.issues().iter().any(|(p, _)| *p == "environment.air"));
    }
    #[test]
    fn parses_defaults_and_rejects_unknown_fields() {
        let e: EnvSpec = serde_json::from_str("{}").unwrap(); assert_eq!(e, EnvSpec::default());
        let e: EnvSpec = serde_json::from_str(r#"{"biome":"grove","mood":"golden_hour","density":1.4,"seed":9,"focal":[0,-50]}"#).unwrap();
        assert_eq!((e.biome, e.mood, e.seed), (Biome::Grove, Some(Mood::GoldenHour), 9));
        assert!(serde_json::from_str::<EnvSpec>(r#"{"biome":"lava"}"#).is_err() && serde_json::from_str::<EnvSpec>(r#"{"fog":1}"#).is_err());
    }
    #[test]
    fn every_mood_maps_to_a_time_the_lighting_model_accepts_and_hour_wins() {
        for m in [Mood::Dawn, Mood::Morning, Mood::Noon, Mood::GoldenHour, Mood::Dusk, Mood::Night] {
            let a = EnvSpec { mood: Some(m), ..Default::default() }.time_arg().unwrap(); assert!(crate::lighting::TimeOfDay::parse(&a).is_some(), "{m:?} -> {a}");
        }
        assert_eq!(EnvSpec { mood: Some(Mood::Night), hour: Some(7.5), ..Default::default() }.time_arg().as_deref(), Some("7.5"));
        assert!(EnvSpec::default().time_arg().is_none());
    }
    #[test]
    fn validation_catches_out_of_range_values() {
        assert!(EnvSpec::default().issues().is_empty());
        assert_eq!(EnvSpec { density: 5.0, hour: Some(30.0), focal: Some([500.0, 0.0]), ..Default::default() }.issues().len(), 3);
    }
    #[test]
    fn biome_profiles_are_normalised_mixes_with_density_growing_outward() {
        for b in [Biome::Forest, Biome::Meadow, Biome::Rocky, Biome::Grove] { let p = b.profile(); assert!((p.mix.iter().sum::<f32>() - 1.0).abs() < 1e-5, "{b:?}"); assert!(p.density[0] <= p.density[2] && p.min_kinds >= 2); }
    }
}
