//! Clip baking: poses → backward-solved control values per frame → angle unwrapping → greedy
//! key reduction within a tolerance → linear resampling. Curves stay editable controls.
use super::eval::{BakeMode, Pose};
use super::metarig::ControlRig;
use crate::canon::rig_program::ChannelRange;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Curve { pub channel: String, pub keys: Vec<(u32, f32)> }

impl Curve {
    pub fn at(&self, f: f32) -> f32 {
        let k = &self.keys; if k.is_empty() { return 0.0; }
        let i = k.partition_point(|x| (x.0 as f32) <= f);
        if i == 0 { return k[0].1; } if i >= k.len() { return k[k.len() - 1].1; }
        let (a, b) = (k[i - 1], k[i]); let t = (f - a.0 as f32) / (b.0 - a.0) as f32; a.1 + (b.1 - a.1) * t
    }
}

pub fn bake(rig: &ControlRig, frames: &[Pose], mode: BakeMode) -> Vec<Vec<f32>> {
    let mut vals: Vec<Vec<f32>> = frames.iter().map(|p| rig.backward(p, mode)).collect();
    // Unwrap angle channels so curves stay continuous (same rotation, no 2π jumps).
    for c in 0..rig.channels.len() { if rig.ranges[c] != ChannelRange::Angle { continue; }
        for f in 1..vals.len() { let mut d = vals[f][c] - vals[f - 1][c]; while d > std::f32::consts::PI { vals[f][c] -= std::f32::consts::TAU; d -= std::f32::consts::TAU; } while d < -std::f32::consts::PI { vals[f][c] += std::f32::consts::TAU; d += std::f32::consts::TAU; } }
    }
    vals
}

/// Keeps a key only where linear interpolation between kept keys would miss by more than `tol`.
pub fn reduce(rig: &ControlRig, vals: &[Vec<f32>], tol: f32) -> Vec<Curve> {
    (0..rig.channels.len()).map(|c| {
        let n = vals.len(); let mut keys = vec![(0u32, vals[0][c])]; let mut a = 0usize;
        let mut i = 2;
        while i <= n {
            // Can we skip from `a` to `i-1`? Check frames between them.
            let ok = |e: usize| (a + 1..e).all(|k| { let t = (k - a) as f32 / (e - a) as f32; (vals[a][c] + (vals[e][c] - vals[a][c]) * t - vals[k][c]).abs() <= tol });
            if i < n && ok(i) { i += 1; continue; }
            let e = i - 1; if e > a { keys.push((e as u32, vals[e][c])); a = e; } i = a + 2;
        }
        if keys.last().map(|k| k.0 as usize) != Some(n - 1) { keys.push(((n - 1) as u32, vals[n - 1][c])); }
        Curve { channel: rig.channels[c].clone(), keys }
    }).collect()
}

pub fn sample(curves: &[Curve], f: f32) -> Vec<f32> { curves.iter().map(|c| c.at(f)).collect() }
