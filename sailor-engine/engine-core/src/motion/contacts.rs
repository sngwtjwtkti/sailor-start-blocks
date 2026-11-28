//! Sprint 005 §16–17 — contact intelligence: detect when an end effector (foot, hand, paw) is
//! planted, measure foot skate, and produce the world-space plant targets an IK pass should hold.
//!
//! Works on plain world-space trajectories so it applies to authored, generated or captured motion.
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ContactParams {
    /// Effector must be below this height above the ground to count as planted (metres).
    pub height: f32,
    /// ...and slower than this (m/s).
    pub speed: f32,
    /// Hysteresis: once planted, stay planted until height/speed exceed these multiples.
    pub release: f32,
    /// Ignore planted spans shorter than this many frames (jitter).
    pub min_frames: usize,
}

impl Default for ContactParams { fn default() -> Self { Self { height: 0.06, speed: 0.35, release: 1.6, min_frames: 3 } } }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContactPhase { pub start: usize, pub end: usize, /// inclusive
    pub plant: Vec3 }

/// Detect planted spans of one effector. `ground` is the ground height under the effector.
pub fn detect(path: &[Vec3], fps: f32, ground: f32, p: &ContactParams) -> Vec<ContactPhase> {
    let n = path.len();
    let speed = |i: usize| -> f32 {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
        if a == b { 0.0 } else { (path[b] - path[a]).length() * fps / (b - a) as f32 }
    };
    let mut planted = vec![false; n];
    let mut on = false;
    for i in 0..n {
        let (h, v) = (path[i].y - ground, speed(i));
        on = if on { h < p.height * p.release && v < p.speed * p.release } else { h < p.height && v < p.speed };
        planted[i] = on;
    }
    let mut phases = Vec::new();
    let mut i = 0;
    while i < n {
        if !planted[i] { i += 1; continue }
        let s = i; while i < n && planted[i] { i += 1 }
        let e = i - 1;
        if e + 1 - s >= p.min_frames {
            let mid = (s + e) / 2;
            phases.push(ContactPhase { start: s, end: e, plant: Vec3::new(path[mid].x, ground, path[mid].z) });
        }
    }
    phases
}

/// Mean horizontal drift (metres per frame) of the effector while planted; this is foot skate.
pub fn skate(path: &[Vec3], phases: &[ContactPhase]) -> f32 {
    let (mut sum, mut n) = (0.0f32, 0usize);
    for ph in phases { for i in ph.start + 1..=ph.end { sum += Vec3::new(path[i].x - path[i - 1].x, 0.0, path[i].z - path[i - 1].z).length(); n += 1; } }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

/// Worst horizontal slide away from the plant point inside each contact, ignoring `margin`
/// frames at both ends where the foot is legitimately landing or lifting. This is the number an
/// animator sees as the foot sliding on the floor.
pub fn slide(path: &[Vec3], phases: &[ContactPhase], margin: usize) -> f32 {
    let mut worst = 0.0f32;
    for ph in phases {
        if ph.end < ph.start + 2 * margin { continue }
        for i in ph.start + margin..=ph.end - margin { worst = worst.max(Vec3::new(path[i].x - ph.plant.x, 0.0, path[i].z - ph.plant.z).length()) }
    }
    worst
}

/// Per-frame IK targets: the planted position inside a contact phase (blended in/out over
/// `blend` frames so the correction itself cannot pop), the original path elsewhere.
pub fn plant_targets(path: &[Vec3], phases: &[ContactPhase], blend: usize) -> Vec<Vec3> {
    let mut out = path.to_vec();
    for ph in phases {
        for i in ph.start..=ph.end {
            let into = (i - ph.start) as f32 / blend.max(1) as f32;
            let outof = (ph.end - i) as f32 / blend.max(1) as f32;
            let w = into.min(outof).clamp(0.0, 1.0);
            let w = w * w * (3.0 - 2.0 * w);
            out[i] = path[i].lerp(ph.plant, w);
        }
    }
    out
}

/// Contact timing consistency between two effectors, e.g. a biped's feet must not both be airborne
/// for long during a walk and must overlap when standing. Returns the fraction of frames with at
/// least one effector planted.
pub fn support_fraction(frames: usize, all: &[Vec<ContactPhase>]) -> f32 {
    if frames == 0 { return 0.0 }
    let mut any = vec![false; frames];
    for ph in all.iter().flatten() { for i in ph.start..=ph.end.min(frames - 1) { any[i] = true } }
    any.iter().filter(|&&b| b).count() as f32 / frames as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A foot that steps forward in a swing and plants, with deliberate skate in the stance.
    fn step_path(fps: f32, skate_per_frame: f32) -> Vec<Vec3> {
        let mut v = Vec::new(); let mut x = 0.0f32;
        for i in 0..120 {
            let phase = (i % 60) as f32 / 60.0;
            if phase < 0.5 { x += skate_per_frame; v.push(Vec3::new(x, 0.0, 0.0)); }
            else { let t = (phase - 0.5) * 2.0; x += 0.012; v.push(Vec3::new(x, (t * std::f32::consts::PI).sin() * 0.15, 0.0)); }
        }
        let _ = fps; v
    }

    #[test]
    fn detects_stance_phases_and_ignores_swing() {
        let path = step_path(60.0, 0.0);
        let ph = detect(&path, 60.0, 0.0, &ContactParams::default());
        assert_eq!(ph.len(), 2, "{ph:?}");
        for p in &ph { assert!(p.end - p.start >= 20); }
        assert!(ph[0].end < 45, "swing frames are not contact");
    }

    #[test]
    fn measures_and_removes_skate() {
        let path = step_path(60.0, 0.0006);
        let ph = detect(&path, 60.0, 0.0, &ContactParams { speed: 0.5, ..Default::default() });
        assert!(!ph.is_empty());
        let before = slide(&path, &ph, 4);
        assert!(before > 4e-3, "slide present: {before}");
        assert!(skate(&path, &ph) > 4e-4);
        let fixed = plant_targets(&path, &ph, 4);
        let after = slide(&fixed, &ph, 4);
        assert!(after < 1e-4, "planted feet no longer slide: {before} → {after}");
        // blended edges: no frame jumps more than the original motion does
        let max_jump = |p: &[Vec3]| p.windows(2).map(|w| (w[1] - w[0]).length()).fold(0.0, f32::max);
        assert!(max_jump(&fixed) <= max_jump(&path) + 0.02);
    }

    #[test]
    fn min_frames_rejects_jitter() {
        let mut path = vec![Vec3::new(0.0, 0.5, 0.0); 30];
        path[10] = Vec3::new(0.0, 0.0, 0.0);
        assert!(detect(&path, 60.0, 0.0, &ContactParams::default()).is_empty());
    }

    #[test]
    fn support_fraction_counts_union() {
        let a = vec![ContactPhase { start: 0, end: 4, plant: Vec3::ZERO }];
        let b = vec![ContactPhase { start: 3, end: 9, plant: Vec3::ZERO }];
        assert!((support_fraction(10, &[a, b]) - 1.0).abs() < 1e-6);
    }
}
