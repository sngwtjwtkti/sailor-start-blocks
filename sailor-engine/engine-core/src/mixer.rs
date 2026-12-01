//! Audio mixing logic: buses, voice-over ducking, distance attenuation, panning, adaptive music layers, hard limiter.
use glam::Vec3;
use std::collections::BTreeMap;

pub fn db_to_gain(db: f32) -> f32 { 10f32.powf(db / 20.0) }
fn smoothstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bus { Master, Music, Sfx, Voice }

#[derive(Clone, Debug)]
pub struct Mixer { gains: BTreeMap<Bus, f32>, duck: f32, pub duck_db: f32, pub attack: f32, pub release: f32 }
impl Default for Mixer {
    fn default() -> Self { Self { gains: [(Bus::Master, 1.0), (Bus::Music, 0.8), (Bus::Sfx, 1.0), (Bus::Voice, 1.0)].into(), duck: 1.0, duck_db: -9.0, attack: 0.08, release: 0.6 } }
}
impl Mixer {
    pub fn set_bus(&mut self, b: Bus, g: f32) { self.gains.insert(b, g.clamp(0.0, 1.0)); }
    pub fn bus_gain(&self, b: Bus) -> f32 { self.gains[&Bus::Master] * if b == Bus::Master { 1.0 } else { self.gains[&b] } * if b == Bus::Music { self.duck } else { 1.0 } }
    /// Smooth the music duck toward its target; call once per frame.
    pub fn update(&mut self, dt: f32, voice_active: bool) {
        let target = if voice_active { db_to_gain(self.duck_db) } else { 1.0 };
        let tau = if target < self.duck { self.attack } else { self.release };
        self.duck += (target - self.duck) * (1.0 - (-dt / tau.max(1e-4)).exp());
    }
    /// Final gain for one voice, hard limited at 1.0.
    pub fn voice_gain(&self, b: Bus, source: f32, spatial: f32) -> f32 { (self.bus_gain(b) * source * spatial).clamp(0.0, 1.0) }
}

/// Inverse-distance attenuation with a smooth fade to silence at `max`.
pub fn attenuation(dist: f32, min: f32, max: f32, rolloff: f32) -> f32 {
    if dist <= min { return 1.0; }
    let inv = min / (min + rolloff * (dist - min));
    inv * (1.0 - smoothstep(0.8 * max, max, dist))
}
/// -1 (left) to 1 (right) for a listener facing `yaw` (yaw 0 looks down -Z, like the sim).
pub fn pan(listener: Vec3, yaw: f32, src: Vec3) -> f32 {
    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin()); let rel = Vec3::new(src.x - listener.x, 0.0, src.z - listener.z);
    if rel.length() < 1e-4 { 0.0 } else { rel.normalize().dot(right) }
}

/// Stems that fade in as intensity rises past each layer's threshold.
#[derive(Clone, Debug)]
pub struct MusicLayers { thresholds: Vec<f32>, pub volumes: Vec<f32>, pub fade_secs: f32 }
impl MusicLayers {
    pub fn new(thresholds: &[f32], fade_secs: f32) -> Self { Self { thresholds: thresholds.to_vec(), volumes: vec![0.0; thresholds.len()], fade_secs } }
    pub fn update(&mut self, dt: f32, intensity: f32) {
        for (v, t) in self.volumes.iter_mut().zip(&self.thresholds) {
            let target = smoothstep(t - 0.1, t + 0.1, intensity); let step = dt / self.fade_secs.max(1e-3);
            *v += (target - *v).clamp(-step, step);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn db_conversion_and_bus_chain() {
        assert!((db_to_gain(-6.0) - 0.501).abs() < 0.01 && (db_to_gain(0.0) - 1.0).abs() < 1e-6);
        let mut m = Mixer::default(); m.set_bus(Bus::Master, 0.5); assert!((m.bus_gain(Bus::Music) - 0.4).abs() < 1e-6);
    }
    #[test]
    fn voice_over_ducks_music_fast_and_recovers_slowly() {
        let mut m = Mixer::default();
        for _ in 0..30 { m.update(1.0 / 60.0, true); } let ducked = m.bus_gain(Bus::Music);
        assert!((ducked / 0.8 - db_to_gain(-9.0)).abs() < 0.03, "{ducked}");
        for _ in 0..12 { m.update(1.0 / 60.0, false); } let mid = m.bus_gain(Bus::Music);
        assert!(mid > ducked && mid < 0.7, "release is slower than attack: {mid}");
        for _ in 0..300 { m.update(1.0 / 60.0, false); } assert!((m.bus_gain(Bus::Music) - 0.8).abs() < 0.01);
        assert_eq!(m.bus_gain(Bus::Sfx), 1.0, "sfx never ducked");
    }
    #[test]
    fn attenuation_is_monotonic_and_silent_beyond_max() {
        let g: Vec<f32> = (0..=40).map(|d| attenuation(d as f32, 2.0, 30.0, 1.0)).collect();
        assert_eq!(g[0], 1.0); assert!(g.windows(2).all(|w| w[1] <= w[0] + 1e-6)); assert!(g[30] < 1e-6 && g[40] == 0.0);
    }
    #[test]
    fn panning_follows_the_listener_facing() {
        let l = Vec3::ZERO;
        assert!(pan(l, 0.0, Vec3::new(5.0, 0.0, 0.0)) > 0.99 && pan(l, 0.0, Vec3::new(-5.0, 0.0, 0.0)) < -0.99 && pan(l, 0.0, Vec3::new(0.0, 0.0, -5.0)).abs() < 1e-5);
        assert!(pan(l, std::f32::consts::PI, Vec3::new(5.0, 0.0, 0.0)) < -0.99, "facing backwards flips sides");
    }
    #[test]
    fn music_layers_fade_in_with_intensity_and_never_jump() {
        let mut ml = MusicLayers::new(&[0.0, 0.5, 0.9], 1.0);
        for _ in 0..120 { ml.update(1.0 / 60.0, 0.6); }
        assert!(ml.volumes[0] > 0.99 && ml.volumes[1] > 0.9 && ml.volumes[2] < 0.01);
        let before = ml.volumes[2]; ml.update(1.0 / 60.0, 1.0); assert!(ml.volumes[2] - before <= 1.0 / 60.0 + 1e-6);
    }
    #[test]
    fn limiter_caps_loud_voices() {
        let m = Mixer::default(); assert_eq!(m.voice_gain(Bus::Sfx, 5.0, 1.0), 1.0);
    }
}
