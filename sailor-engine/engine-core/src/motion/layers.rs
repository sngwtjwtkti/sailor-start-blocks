//! Animation layering and editing: a non-linear layer stack (override / additive, masks,
//! weights) with procedural additive layers (breathing, fidgeting), a runtime state machine
//! with crossfaded transitions, and an editable Hermite curve model (insert / move / delete keys,
//! auto / linear / flat / step tangents) built from Phase 5 reduced curves. Contacts are re-solved
//! after layering, so additive motion never makes planted feet slide.
use super::rigmap::RigMap;
use super::synth::{solve_contacts, Motion};
use crate::canon::rig_program::ChannelRange;
use crate::rig::bake::Curve;
use crate::rig::eval::Pose;
use crate::rig::metarig::ControlRig;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Blend { Override, Additive }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Clip { fps: f32, values: Vec<Vec<f32>>, looped: bool },
    Breath { rate_hz: f32, depth: f32 },
    Fidget { seed: u32, amount: f32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer { pub name: String, pub blend: Blend, pub weight: f32, pub mask: Option<Vec<usize>>, pub source: Source }

fn wrap(d: f32) -> f32 { let mut d = d; while d > PI { d -= TAU; } while d < -PI { d += TAU; } d }

pub fn clip_at(fps: f32, values: &[Vec<f32>], looped: bool, t: f32) -> Vec<f32> {
    let n = values.len(); let f = t * fps;
    let f = if looped { f.rem_euclid(n as f32) } else { f.clamp(0.0, (n - 1) as f32) };
    let i = f.floor() as usize; let j = if looped { (i + 1) % n } else { (i + 1).min(n - 1) }; let u = f - i as f32;
    values[i.min(n - 1)].iter().zip(&values[j]).map(|(a, b)| a + (b - a) * u).collect()
}

/// Deterministic smooth noise: a sum of incommensurate sines with seed-chosen phases.
fn noise(seed: u32, ch: u32, t: f32) -> f32 {
    let h = |x: u32| { let mut z = x.wrapping_mul(0x9E3779B1) ^ seed.wrapping_mul(0x85EBCA77); z ^= z >> 15; z = z.wrapping_mul(0x2C1B3C6D); (z >> 8) as f32 / (1u32 << 24) as f32 };
    let fr = [0.23f32, 0.41, 0.67];
    fr.iter().enumerate().map(|(i, f)| (TAU * (f * t + h(ch * 7 + i as u32))).sin() / (i + 1) as f32).sum::<f32>() / 1.83
}

impl Layer {
    /// Additive delta (relative to rig defaults) or override values for this layer at time t.
    fn values(&self, rig: &ControlRig, map: &RigMap, t: f32) -> Vec<f32> {
        let mut v = rig.defaults.clone();
        match &self.source {
            Source::Clip { fps, values, looped } => v = clip_at(*fps, values, *looped, t),
            Source::Breath { rate_hz, depth } => {
                let s = (TAU * rate_hz * t).sin();
                for sp in &map.spines { v[sp.tip + 1] += depth * map.scale * 0.012 * s; v[sp.tip + 2] += depth * map.scale * 0.004 * s; }
                for a in &map.arms { v[a.swing] += a.sign * depth * 0.02 * s; }
            }
            Source::Fidget { seed, amount } => {
                if let Some(lk) = map.look { for c in 0..3 { v[lk + c] += amount * map.scale * 0.25 * noise(*seed, c as u32, t) * if c == 1 { 0.4 } else { 1.0 }; } }
                for (i, t2) in map.tails.iter().enumerate() { v[t2.tip] += amount * t2.reach * 0.05 * noise(*seed, 10 + i as u32, t); }
                for (i, a) in map.arms.iter().enumerate() { v[a.swing] += amount * 0.06 * noise(*seed, 20 + i as u32, t); }
            }
        }
        v
    }
}

pub struct LayerStack { pub layers: Vec<Layer> }

impl LayerStack {
    /// Applies layers on top of `base` control values at time t.
    pub fn apply(&self, rig: &ControlRig, map: &RigMap, base: &[f32], t: f32) -> Vec<f32> {
        let mut out = base.to_vec();
        for l in &self.layers { if l.weight <= 0.0 { continue; }
            let lv = l.values(rig, map, t);
            let chans: Vec<usize> = l.mask.clone().unwrap_or_else(|| (0..out.len()).collect());
            for c in chans { match l.blend {
                Blend::Additive => out[c] += l.weight * (lv[c] - rig.defaults[c]),
                Blend::Override => { let d = if rig.ranges[c] == ChannelRange::Angle { wrap(lv[c] - out[c]) } else { lv[c] - out[c] }; out[c] += l.weight * d; }
            } }
        }
        out
    }

    /// Layers a whole motion and re-solves its contacts, returning new values and poses.
    pub fn apply_motion(&self, rig: &ControlRig, map: &RigMap, m: &Motion) -> (Vec<Vec<f32>>, Vec<Pose>) {
        let mut vals = vec![]; let mut poses = vec![];
        for k in 0..m.values.len() {
            let mut v = self.apply(rig, map, &m.values[k], k as f32 / m.fps);
            let tk: Vec<_> = (0..map.legs.len()).map(|li| m.targets[li][k]).collect(); let yk: Vec<_> = (0..map.legs.len()).map(|li| m.foot_yaw[li][k]).collect();
            poses.push(solve_contacts(rig, map, &mut v, &tk, &yk, m.heading[k])); vals.push(v);
        }
        (vals, poses)
    }
}

/// Runtime state machine: named looping/one-shot clips, crossfaded transitions (angle-aware).
pub struct StateMachine { pub states: Vec<(String, f32, Vec<Vec<f32>>, bool)>, pub current: usize, pub time: f32, fade: Option<(usize, f32, f32, f32)> }

impl StateMachine {
    pub fn new(states: Vec<(String, f32, Vec<Vec<f32>>, bool)>) -> Self { Self { states, current: 0, time: 0.0, fade: None } }
    pub fn index(&self, name: &str) -> Option<usize> { self.states.iter().position(|s| s.0 == name) }
    pub fn go(&mut self, to: usize, fade: f32) { if to != self.current { self.fade = Some((to, 0.0, fade.max(1e-3), 0.0)); } }
    pub fn step(&mut self, rig: &ControlRig, dt: f32) -> Vec<f32> {
        self.time += dt;
        let (_, fps, vals, lp) = &self.states[self.current]; let a = clip_at(*fps, vals, *lp, self.time);
        let Some((to, el, dur, t2)) = self.fade.as_mut() else { return a };
        *el += dt; *t2 += dt;
        let (_, fps2, vals2, lp2) = &self.states[*to]; let b = clip_at(*fps2, vals2, *lp2, *t2);
        let w = super::physics::smoothstep(*el / *dur);
        let out: Vec<f32> = a.iter().zip(&b).enumerate().map(|(c, (x, y))| if rig.ranges[c] == ChannelRange::Angle { x + w * wrap(y - x) } else { x + (y - x) * w }).collect();
        if *el >= *dur { let (to, t2) = (*to, *t2); self.current = to; self.time = t2; self.fade = None; }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Tangent { Auto, Linear, Flat, Step, Free(f32, f32) }

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Key { pub frame: f32, pub value: f32, pub tangent: Tangent }

/// Animator-editable curve (cubic Hermite segments).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditCurve { pub channel: String, pub keys: Vec<Key> }

impl EditCurve {
    pub fn from_curve(c: &Curve, tangent: Tangent) -> Self { Self { channel: c.channel.clone(), keys: c.keys.iter().map(|&(f, v)| Key { frame: f as f32, value: v, tangent }).collect() } }
    fn slopes(&self, i: usize) -> (f32, f32) {
        let k = &self.keys; let n = k.len();
        let sec = |a: usize, b: usize| (k[b].value - k[a].value) / (k[b].frame - k[a].frame).max(1e-6);
        match k[i].tangent {
            Tangent::Free(a, b) => (a, b), Tangent::Flat | Tangent::Step => (0.0, 0.0),
            Tangent::Linear => (if i > 0 { sec(i - 1, i) } else { 0.0 }, if i + 1 < n { sec(i, i + 1) } else { 0.0 }),
            Tangent::Auto => {
                // Catmull-Rom style, clamped to zero at local extrema so curves never overshoot.
                // Fritsch–Butland weighted harmonic mean: monotone, never overshoots a key.
                let s = if i == 0 || i + 1 >= n { 0.0 } else {
                    let (a, b) = (sec(i - 1, i), sec(i, i + 1));
                    if a * b <= 0.0 { 0.0 } else { let (ha, hb) = (k[i].frame - k[i - 1].frame, k[i + 1].frame - k[i].frame); let (w1, w2) = (2.0 * hb + ha, hb + 2.0 * ha); (w1 + w2) / (w1 / a + w2 / b) } };
                (s, s)
            }
        }
    }
    pub fn at(&self, f: f32) -> f32 {
        let k = &self.keys; if k.is_empty() { return 0.0; }
        let i = k.partition_point(|x| x.frame <= f); if i == 0 { return k[0].value; } if i >= k.len() { return k[k.len() - 1].value; }
        let (a, b) = (i - 1, i); if k[a].tangent == Tangent::Step { return k[a].value; }
        if k[a].tangent == Tangent::Linear && k[b].tangent == Tangent::Linear { let t = (f - k[a].frame) / (k[b].frame - k[a].frame); return k[a].value + (k[b].value - k[a].value) * t; }
        let d = k[b].frame - k[a].frame; super::physics::hermite(k[a].value, self.slopes(a).1, k[b].value, self.slopes(b).0, d, f - k[a].frame).0
    }
    /// Inserts a key at `f` holding the curve's current value there.
    pub fn insert(&mut self, f: f32, tangent: Tangent) -> usize { let v = self.at(f); let i = self.keys.partition_point(|x| x.frame < f); if self.keys.get(i).map_or(false, |k| (k.frame - f).abs() < 1e-6) { return i; } self.keys.insert(i, Key { frame: f, value: v, tangent }); i }
    pub fn set(&mut self, i: usize, value: f32) { self.keys[i].value = value; }
    pub fn move_key(&mut self, i: usize, frame: f32) -> Result<(), String> {
        let lo = if i > 0 { self.keys[i - 1].frame } else { f32::MIN }; let hi = self.keys.get(i + 1).map_or(f32::MAX, |k| k.frame);
        if frame <= lo || frame >= hi { return Err("a key cannot pass its neighbours".into()); } self.keys[i].frame = frame; Ok(())
    }
    pub fn delete(&mut self, i: usize) { if self.keys.len() > 1 { self.keys.remove(i); } }
    pub fn set_tangent(&mut self, i: usize, t: Tangent) { self.keys[i].tangent = t; }
}
