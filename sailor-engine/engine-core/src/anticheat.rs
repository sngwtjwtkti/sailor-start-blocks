//! Server-side sanity checks on what a client claims. Catches impossible input, input flooding, jump spam and teleporting.
use glam::Vec3;
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct Limits { pub max_speed: f32, pub max_inputs_per_sec: usize, pub max_jumps_per_sec: usize, pub strikes_to_kick: u32 }
impl Default for Limits { fn default() -> Self { Self { max_speed: 8.0, max_inputs_per_sec: 90, max_jumps_per_sec: 8, strikes_to_kick: 5 } } }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Violation { BadAxis, InputFlood, JumpSpam, Speed }

pub struct Monitor { l: Limits, strikes: u32, last_strike: f64, window: VecDeque<(f64, bool)>, last_pos: Option<(Vec3, f64)> }
impl Monitor {
    pub fn new(l: Limits) -> Self { Self { l, strikes: 0, last_strike: 0.0, window: VecDeque::new(), last_pos: None } }
    fn strike(&mut self, t: f64, v: Violation) -> Option<Violation> { self.strikes += 1; self.last_strike = t; Some(v) }
    fn decay(&mut self, t: f64) { if self.strikes > 0 && t - self.last_strike > 10.0 { self.strikes -= 1; self.last_strike = t; } }
    pub fn input(&mut self, t: f64, mx: f32, my: f32, jump: bool) -> Option<Violation> {
        self.decay(t);
        if !(mx.is_finite() && my.is_finite()) || mx.abs() > 1.01 || my.abs() > 1.01 { return self.strike(t, Violation::BadAxis); }
        self.window.push_back((t, jump)); while self.window.front().is_some_and(|w| t - w.0 > 1.0) { self.window.pop_front(); }
        if self.window.len() > self.l.max_inputs_per_sec { return self.strike(t, Violation::InputFlood); }
        if self.window.iter().filter(|w| w.1).count() > self.l.max_jumps_per_sec { return self.strike(t, Violation::JumpSpam); }
        None
    }
    /// Horizontal speed between reported positions; 1.5x headroom covers lag spikes and knockback.
    pub fn position(&mut self, t: f64, p: Vec3) -> Option<Violation> {
        self.decay(t); let prev = self.last_pos.replace((p, t)); let (q, t0) = prev?; let dt = (t - t0).max(1e-3) as f32;
        if !p.is_finite() || Vec3::new(p.x - q.x, 0.0, p.z - q.z).length() / dt > self.l.max_speed * 1.5 { return self.strike(t, Violation::Speed); } None
    }
    pub fn kicked(&self) -> bool { self.strikes >= self.l.strikes_to_kick }
    pub fn strikes(&self) -> u32 { self.strikes }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn honest_play_is_never_flagged() {
        let mut m = Monitor::new(Limits::default()); let mut bad = 0;
        for i in 0..600 { let t = i as f64 / 60.0; if m.input(t, 1.0, 0.0, i % 90 == 0).is_some() { bad += 1; } if m.position(t, Vec3::new(6.0 * t as f32, 0.0, 0.0)).is_some() { bad += 1; } }
        assert_eq!((bad, m.kicked()), (0, false));
    }
    #[test] fn impossible_axes_and_nan_are_caught() { let mut m = Monitor::new(Limits::default()); assert_eq!(m.input(0.0, 5.0, 0.0, false), Some(Violation::BadAxis)); assert_eq!(m.input(0.1, f32::NAN, 0.0, false), Some(Violation::BadAxis)); }
    #[test] fn teleporting_and_speed_hacks_are_caught() {
        let mut m = Monitor::new(Limits::default()); m.position(0.0, Vec3::ZERO); assert_eq!(m.position(0.1, Vec3::new(50.0, 0.0, 0.0)), Some(Violation::Speed));
        assert!(m.position(0.2, Vec3::new(50.5, 0.0, 0.0)).is_none(), "normal movement after the jump is fine"); assert!(m.position(0.3, Vec3::new(50.5, 30.0, 0.0)).is_none(), "falling is not a speed hack");
    }
    #[test] fn floods_and_jump_spam_lead_to_a_kick_but_strikes_fade() {
        let mut m = Monitor::new(Limits::default()); let mut got = vec![];
        for i in 0..40 { if let Some(v) = m.input(i as f64 * 0.01, 0.0, 0.0, true) { got.push(v); } }
        assert!(got.contains(&Violation::JumpSpam)); assert!(m.kicked(), "{}", m.strikes());
        let mut calm = Monitor::new(Limits::default()); calm.input(0.0, 9.0, 0.0, false); assert_eq!(calm.strikes(), 1); calm.input(11.0, 0.0, 0.0, false); assert_eq!(calm.strikes(), 0);
    }
}
