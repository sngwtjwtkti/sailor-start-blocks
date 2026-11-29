//! Sprint 005 §19–20 — runtime motion matching. A database of feature vectors built from baked
//! clips is searched every few frames for the pose + trajectory that best continues the current
//! motion toward the requested one; an inertializer removes the pop when the search jumps.
//!
//! Features are plain f32 vectors so any rig can feed them (root velocity, future trajectory,
//! effector positions/velocities in the root frame).
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionDb {
    pub dim: usize,
    pub features: Vec<Vec<f32>>,
    /// (clip id, frame) for every feature row.
    pub refs: Vec<(usize, usize)>,
    pub mean: Vec<f32>,
    pub scale: Vec<f32>,
    pub weights: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match { pub index: usize, pub clip: usize, pub frame: usize, pub cost: f32 }

impl MotionDb {
    /// Builds the database, normalising each feature dimension by its standard deviation so no
    /// single unit (metres vs m/s) dominates, then applying per-dimension `weights`.
    pub fn build(rows: Vec<(usize, usize, Vec<f32>)>, weights: Vec<f32>) -> Result<MotionDb, String> {
        let dim = rows.first().ok_or("empty database")?.2.len();
        if weights.len() != dim { return Err(format!("{} weights for {dim} dimensions", weights.len())) }
        if rows.iter().any(|r| r.2.len() != dim || r.2.iter().any(|v| !v.is_finite())) { return Err("ragged or non-finite feature".into()) }
        let n = rows.len() as f32;
        let mut mean = vec![0.0; dim];
        for r in &rows { for d in 0..dim { mean[d] += r.2[d] / n } }
        let mut var = vec![0.0; dim];
        for r in &rows { for d in 0..dim { var[d] += (r.2[d] - mean[d]).powi(2) / n } }
        let scale: Vec<f32> = var.iter().map(|v| v.sqrt().max(1e-4)).collect();
        let refs = rows.iter().map(|r| (r.0, r.1)).collect();
        let features = rows.into_iter().map(|r| r.2.iter().enumerate().map(|(d, v)| (v - mean[d]) / scale[d]).collect()).collect();
        Ok(MotionDb { dim, features, refs, mean, scale, weights })
    }

    fn norm(&self, q: &[f32]) -> Vec<f32> { q.iter().enumerate().map(|(d, v)| (v - self.mean[d]) / self.scale[d]).collect() }

    fn cost(&self, row: usize, q: &[f32]) -> f32 {
        self.features[row].iter().zip(q).zip(&self.weights).map(|((a, b), w)| w * (a - b) * (a - b)).sum::<f32>().sqrt()
    }

    /// Best match for `query`. `current` is the (clip, frame) now playing: frames that simply
    /// continue it get `continuity` subtracted from their cost so the search does not jitter
    /// between near-equivalent poses. Frames within `exclude` of the end of a clip are skipped
    /// by passing `usable` (a predicate on (clip, frame)).
    pub fn search(&self, query: &[f32], current: Option<(usize, usize)>, continuity: f32, usable: &dyn Fn(usize, usize) -> bool) -> Option<Match> {
        if query.len() != self.dim { return None }
        let q = self.norm(query);
        let mut best: Option<Match> = None;
        for (i, &(clip, frame)) in self.refs.iter().enumerate() {
            if !usable(clip, frame) { continue }
            let mut c = self.cost(i, &q);
            if let Some((cc, cf)) = current { if cc == clip && frame >= cf && frame <= cf + 4 { c -= continuity } }
            if best.map_or(true, |b| c < b.cost) { best = Some(Match { index: i, clip, frame, cost: c }) }
        }
        best
    }
}

/// Inertialization: when playback jumps to a different pose, carry the previous offset and decay
/// it with a critically damped spring so there is no visible pop and no cross-fade ghosting.
#[derive(Debug, Clone, Copy)]
pub struct Inertializer { pub offset: Vec3, pub velocity: Vec3, pub half_life: f32 }

impl Inertializer {
    pub fn new(half_life: f32) -> Self { Self { offset: Vec3::ZERO, velocity: Vec3::ZERO, half_life } }
    /// Call at the instant of a jump with the old pose/velocity and the new pose/velocity.
    pub fn jump(&mut self, old_pos: Vec3, old_vel: Vec3, new_pos: Vec3, new_vel: Vec3) {
        self.offset = old_pos - new_pos; self.velocity = old_vel - new_vel;
    }
    /// Advance by dt; returns the offset to add to the new animation this frame.
    pub fn step(&mut self, dt: f32) -> Vec3 {
        let y = 2.0 * std::f32::consts::LN_2 / self.half_life.max(1e-4);
        let j1 = self.velocity + self.offset * y;
        let eydt = (-y * dt).exp();
        self.offset = (self.offset + j1 * dt) * eydt;
        self.velocity = (self.velocity - j1 * y * dt) * eydt;
        self.offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two synthetic clips: walking at 1.4 m/s and running at 4 m/s, 60 frames each.
    fn db() -> MotionDb {
        let mut rows = Vec::new();
        for (clip, speed) in [(0usize, 1.4f32), (1, 4.0)] {
            for f in 0..60 {
                let phase = f as f32 / 60.0 * std::f32::consts::TAU;
                let stride = speed * 0.25;
                // features: root speed, future position at 0.5 s, left/right foot forward offset
                rows.push((clip, f, vec![speed, speed * 0.5, stride * phase.sin(), -stride * phase.sin()]));
            }
        }
        MotionDb::build(rows, vec![2.0, 1.0, 1.0, 1.0]).unwrap()
    }

    #[test]
    fn query_for_a_speed_selects_the_matching_gait() {
        let db = db();
        let all = |_: usize, _: usize| true;
        let walk = db.search(&[1.4, 0.7, 0.0, 0.0], None, 0.0, &all).unwrap();
        let run = db.search(&[4.0, 2.0, 0.0, 0.0], None, 0.0, &all).unwrap();
        assert_eq!(walk.clip, 0); assert_eq!(run.clip, 1);
        // an in-between request lands on the nearer gait
        let jog = db.search(&[3.2, 1.6, 0.0, 0.0], None, 0.0, &all).unwrap();
        assert_eq!(jog.clip, 1);
    }

    #[test]
    fn continuity_bias_prevents_pointless_jumps() {
        let db = db();
        let all = |_: usize, _: usize| true;
        // a query equally close to frames 10 and 40 of the same clip
        let q = [1.4, 0.7, 0.35 * (10.0f32 / 60.0 * std::f32::consts::TAU).sin(), -0.35 * (10.0f32 / 60.0 * std::f32::consts::TAU).sin()];
        let plain = db.search(&q, None, 0.0, &all).unwrap();
        let sticky = db.search(&q, Some((0, plain.frame.saturating_sub(1))), 0.5, &all).unwrap();
        assert_eq!((sticky.clip, sticky.frame), (plain.clip, plain.frame));
    }

    #[test]
    fn usable_predicate_excludes_clip_ends() {
        let db = db();
        let m = db.search(&[1.4, 0.7, 0.0, 0.0], None, 0.0, &|_, f| f < 50).unwrap();
        assert!(m.frame < 50);
    }

    #[test]
    fn build_rejects_bad_input() {
        assert!(MotionDb::build(vec![], vec![]).is_err());
        assert!(MotionDb::build(vec![(0, 0, vec![1.0, f32::NAN])], vec![1.0, 1.0]).is_err());
        assert!(MotionDb::build(vec![(0, 0, vec![1.0])], vec![1.0, 1.0]).is_err());
    }

    #[test]
    fn inertialization_removes_the_pop_smoothly() {
        let mut i = Inertializer::new(0.1);
        i.jump(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
        let first = i.step(1.0 / 60.0).x;
        assert!(first < 1.0 && first > 0.7, "starts near the old pose: {first}");
        let mut prev = first;
        for _ in 0..120 { let x = i.step(1.0 / 60.0).x; assert!(x <= prev + 1e-6 && x >= -1e-3, "monotone decay, no overshoot"); prev = x; }
        assert!(prev < 0.01, "offset vanishes: {prev}");
    }
}
