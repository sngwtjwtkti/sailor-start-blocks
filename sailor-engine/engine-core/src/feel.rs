//! Game-feel primitives: small, frame-based, deterministic and individually testable.
//! Every value here is a tuning default taken from common game-feel practice, not a law; games override them via `Tuning`.
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tuning {
    /// Frames after leaving a ledge during which a jump still works.
    pub coyote_frames: u32,
    /// Frames a jump press is remembered while airborne (about 0.1 s at 60 Hz).
    pub buffer_frames: u32,
    /// Freeze frames on a heavy hit.
    pub hitstop_frames: u32,
    pub trauma_decay_per_s: f32,
    pub max_trauma: f32,
    /// Maximum camera offset in metres at full trauma.
    pub max_shake: f32,
    pub caught_trauma: f32,
}
impl Default for Tuning {
    fn default() -> Self {
        Self { coyote_frames: 6, buffer_frames: 6, hitstop_frames: 5, trauma_decay_per_s: 1.5, max_trauma: 1.0, max_shake: 0.35, caught_trauma: 0.7 }
    }
}

/// Coyote time plus input buffering for jumps.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct JumpAssist { since_grounded: u32, since_pressed: u32, used: bool }
impl Default for JumpAssist { fn default() -> Self { Self { since_grounded: 1000, since_pressed: 1000, used: false } } }
impl JumpAssist {
    /// Call once per fixed step. Returns true when a jump should fire this step.
    pub fn update(&mut self, grounded: bool, vy: f32, pressed: bool, t: &Tuning) -> bool {
        self.since_pressed = if pressed { 0 } else { self.since_pressed.saturating_add(1) };
        if grounded { self.since_grounded = 0; if vy <= 0.5 { self.used = false; } }
        else { self.since_grounded = self.since_grounded.saturating_add(1); }
        let fire = !self.used && self.since_pressed <= t.buffer_frames && self.since_grounded <= t.coyote_frames;
        if fire { self.used = true; self.since_pressed = 1000; }
        fire
    }
}

/// Freeze frames: the simulation skips steps while this is non-zero.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Hitstop { frames_left: u32 }
impl Hitstop {
    pub fn trigger(&mut self, frames: u32) { self.frames_left = self.frames_left.max(frames); }
    /// True when this step must be skipped.
    pub fn freeze(&mut self) -> bool { if self.frames_left > 0 { self.frames_left -= 1; true } else { false } }
    pub fn active(&self) -> bool { self.frames_left > 0 }
}

/// Trauma-based camera shake: offset grows with trauma squared, decays over time, and is capped.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Trauma { value: f32 }
impl Trauma {
    pub fn add(&mut self, amount: f32, t: &Tuning) { if amount.is_finite() { self.value = (self.value + amount.max(0.0)).min(t.max_trauma); } }
    pub fn tick(&mut self, dt: f32, t: &Tuning) { self.value = (self.value - t.trauma_decay_per_s * dt).max(0.0); }
    pub fn value(&self) -> f32 { self.value }
    /// Deterministic camera offset for this tick (x, y only).
    pub fn offset(&self, tick: u64, t: &Tuning) -> Vec3 {
        let amp = self.value * self.value * t.max_shake;
        Vec3::new(noise(tick, 1), noise(tick, 2), 0.0) * amp
    }
}

fn noise(tick: u64, lane: u64) -> f32 {
    let mut z = tick.wrapping_mul(0x9E3779B97F4A7C15).wrapping_add(lane.wrapping_mul(0xBF58476D1CE4E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^= z >> 31;
    ((z >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
}

/// Volume-preserving squash and stretch after an impact; decays back to exactly 1.
pub fn squash_scale(frames_since_impact: u32, impact: f32) -> Vec3 {
    let t = frames_since_impact as f32;
    let k = impact.clamp(0.0, 1.0) * 0.3 * (-t / 6.0).exp() * (t * 0.9).cos();
    let sy = (1.0 - k).max(0.2);
    let sxz = 1.0 / sy.sqrt();
    Vec3::new(sxz, sy, sxz)
}

/// Picks one of `n` samples, never the same one twice in a row.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct SampleVariation { last: Option<u32> }
impl SampleVariation {
    pub fn pick(&mut self, n: u32, tick: u64) -> u32 {
        if n <= 1 { return 0; }
        let mut i = (noise(tick, 7).abs() * n as f32) as u32 % n;
        if Some(i) == self.last { i = (i + 1) % n; }
        self.last = Some(i);
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: Tuning = Tuning { coyote_frames: 6, buffer_frames: 6, hitstop_frames: 3, trauma_decay_per_s: 1.5, max_trauma: 1.0, max_shake: 0.35, caught_trauma: 0.5 };

    #[test]
    fn grounded_jump_fires_once() {
        let mut j = JumpAssist::default();
        assert!(j.update(true, 0.0, true, &T));
        assert!(!j.update(true, 8.0, true, &T), "held button must not re-fire while rising");
    }
    #[test]
    fn coyote_window_inside_and_outside() {
        for late in 0..=12u32 {
            let mut j = JumpAssist::default();
            j.update(true, 0.0, false, &T);
            for _ in 0..late { j.update(false, -1.0, false, &T); }
            let fired = j.update(false, -1.0, true, &T);
            assert_eq!(fired, late < T.coyote_frames, "late={late}");
        }
    }
    #[test]
    fn buffered_press_fires_on_landing_only_inside_window() {
        for early in 0..=12u32 {
            let mut j = JumpAssist::default();
            j.update(false, -5.0, false, &T);
            for _ in 0..20 { j.update(false, -5.0, false, &T); } // well past coyote
            j.update(false, -5.0, true, &T); // press in the air
            for _ in 0..early { j.update(false, -5.0, false, &T); }
            let fired = j.update(true, 0.0, false, &T);
            assert_eq!(fired, early < T.buffer_frames, "early={early}");
        }
    }
    #[test]
    fn hitstop_freezes_exactly_n_steps() {
        let mut h = Hitstop::default();
        h.trigger(3);
        let frozen: Vec<bool> = (0..5).map(|_| h.freeze()).collect();
        assert_eq!(frozen, [true, true, true, false, false]);
    }
    #[test]
    fn shake_is_capped_decays_and_is_deterministic() {
        let mut tr = Trauma::default();
        tr.add(5.0, &T);
        assert_eq!(tr.value(), 1.0);
        for tick in 0..600 { assert!(tr.offset(tick, &T).abs().max_element() <= T.max_shake + 1e-6); }
        assert_eq!(tr.offset(10, &T), tr.offset(10, &T));
        for _ in 0..120 { tr.tick(1.0 / 60.0, &T); }
        assert_eq!(tr.value(), 0.0);
        assert_eq!(tr.offset(10, &T), Vec3::ZERO);
    }
    #[test]
    fn squash_preserves_volume_and_settles() {
        for f in 0..40 { let s = squash_scale(f, 1.0); assert!((s.x * s.y * s.z - 1.0).abs() < 1e-4, "f={f}"); }
        assert!((squash_scale(60, 1.0) - Vec3::ONE).abs().max_element() < 0.01);
        assert!(squash_scale(0, 1.0).y < 0.8, "visible squash on impact");
    }
    #[test]
    fn samples_never_repeat_back_to_back() {
        let mut s = SampleVariation::default();
        let mut last = u32::MAX;
        for tick in 0..1000 { let i = s.pick(4, tick); assert_ne!(i, last); assert!(i < 4); last = i; }
    }
}
