//! Living faces: blinking, eyes that dart and settle, heads that turn to whoever is near, lips that follow the words, a mood.
//! Everything is a small turn or shift of the actor's face bones (baked from MakeHuman's expression shapes by `tools/actors/bake_actor.py`).
use crate::actor::Actor;
use glam::{Quat, Vec3};
use std::f32::consts::PI;

/// Face bones of an actor, in `l, r` order. Actors without them (older files) simply keep a still face.
#[derive(Clone, Copy, Debug)]
pub struct Bones { pub head: usize, pub lid_up: [usize; 2], pub lid_low: [usize; 2], pub eye: [usize; 2], pub jaw: usize, pub mouth: [usize; 2], pub brow: [usize; 2] }
impl Bones {
    pub fn find(at: &dyn Fn(&str) -> Option<usize>) -> Option<Self> {
        let p = |n: &str| Some([at(&format!("{n}_l"))?, at(&format!("{n}_r"))?]); Some(Self { head: at("head")?, lid_up: p("lid_up")?, lid_low: p("lid_low")?, eye: p("eye")?, jaw: at("jaw")?, mouth: p("mouth")?, brow: p("brow")? })
    }
}

/// Something being said out loud.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub text: String, pub t: f32, pub secs: f32 }
const LETTERS: f32 = 15.0; // letters a second, unhurried speech

#[derive(Clone, Debug)]
pub struct Face {
    rng: u32, blink: f32, next_blink: f32, dart: [f32; 2], dart_to: [f32; 2], next_dart: f32,
    /// Where the head has turned to, and where the eyes look beyond that (yaw, pitch; radians, in the body's frame).
    pub turn: [f32; 2], eyes: [f32; 2], jaw: f32, wide: f32, smile: f32, brow: f32,
    /// Wanted mood: smile -1 (grim) to 1 (beaming), brows -1 (frown) to 1 (surprise).
    pub mood: [f32; 2], pub line: Option<Line>,
}
fn ease(rate: f32, dt: f32) -> f32 { 1.0 - (-rate * dt).exp() }
fn wrap(a: f32) -> f32 { (a + PI).rem_euclid(2.0 * PI) - PI }
/// How far the mouth opens and how wide it is for a letter: open vowels drop the jaw, "oo" narrows, "ee" widens, m/b/p close.
fn mouth(c: char) -> (f32, f32) {
    match c.to_ascii_lowercase() { 'a' => (0.62, 0.05), 'h' | 'r' => (0.34, -0.1), 'o' => (0.48, -0.5), 'u' | 'w' | 'q' => (0.22, -0.7), 'e' => (0.34, 0.35), 'i' | 'y' => (0.24, 0.45), 'm' | 'b' | 'p' => (0.0, 0.0), 'f' | 'v' => (0.07, 0.1), 'l' | 't' | 'd' | 'n' | 'k' | 'g' | 'c' | 'x' => (0.20, 0.12), 's' | 'z' | 'j' => (0.10, 0.3), x if x.is_ascii_digit() => (0.35, 0.1), _ => (0.02, 0.0) }
}
impl Face {
    pub fn new(seed: u32) -> Self { let mut f = Self { rng: seed.wrapping_mul(2654435761) | 1, blink: 9.0, next_blink: 1.0, dart: [0.0; 2], dart_to: [0.0; 2], next_dart: 0.3, turn: [0.0; 2], eyes: [0.0; 2], jaw: 0.0, wide: 0.0, smile: 0.0, brow: 0.0, mood: [0.0; 2], line: None }; f.next_blink = 0.4 + f.rand() * 3.0; f }
    fn rand(&mut self) -> f32 { let mut x = self.rng; x ^= x << 13; x ^= x >> 17; x ^= x << 5; self.rng = x; (x >> 8) as f32 / (1u32 << 24) as f32 }
    pub fn say(&mut self, text: &str, secs: Option<f32>) { let n = text.chars().count() as f32; self.line = Some(Line { text: text.into(), t: 0.0, secs: secs.unwrap_or(n / LETTERS + 1.4).clamp(0.5, 30.0) }); }
    /// One tick. `target` is the point of interest in the body's own frame measured from the head (None = nothing worth looking at).
    pub fn step(&mut self, dt: f32, target: Option<Vec3>) {
        // head: turns only for things it can comfortably face; the eyes cover what is left and get there first
        let want = target.map(|d| [(-d.x).atan2(-d.z), d.y.atan2(Vec3::new(d.x, 0.0, d.z).length())]).filter(|a| wrap(a[0]).abs() < 1.9);
        let (h, e) = match want { Some(a) => ([(a[0] * 0.82).clamp(-1.15, 1.15), (a[1] * 0.6).clamp(-0.45, 0.4)], [a[0], a[1]]), None => ([0.0; 2], self.turn) };
        for k in 0..2 { self.turn[k] += (h[k] - self.turn[k]) * ease(4.5, dt); }
        self.next_dart -= dt; if self.next_dart <= 0.0 { let calm = if want.is_some() { 0.05 } else { 0.22 }; self.dart_to = [(self.rand() - 0.5) * 2.0 * calm, (self.rand() - 0.5) * calm]; self.next_dart = 0.35 + self.rand() * self.rand() * 3.0; if want.is_none() && self.rand() < 0.35 { self.next_blink = self.next_blink.min(0.05); } }
        for k in 0..2 { self.dart[k] += (self.dart_to[k] - self.dart[k]) * ease(45.0, dt); let lim = [0.42, 0.30][k]; let rest = (e[k] - self.turn[k] + self.dart[k]).clamp(-lim, lim); self.eyes[k] += (rest - self.eyes[k]) * ease(35.0, dt); }
        self.blink += dt; self.next_blink -= dt; if self.next_blink <= 0.0 { self.blink = 0.0; self.next_blink = 1.6 + self.rand() * 4.2; if self.rand() < 0.12 { self.next_blink = 0.28; } }
        // speech
        let (mut j, mut w) = (0.0, 0.0);
        if let Some(l) = &mut self.line { l.t += dt; let letters = l.text.chars().count(); let speak = (letters as f32 / LETTERS).min(l.secs); let i = (l.t / speak.max(0.01) * letters as f32) as usize; if let Some(c) = l.text.chars().nth(i) { (j, w) = mouth(c); } if l.t >= l.secs { self.line = None; } }
        self.jaw += (j - self.jaw) * ease(19.0, dt); self.wide += (w - self.wide) * ease(16.0, dt); self.smile += (self.mood[0] - self.smile) * ease(5.0, dt); self.brow += (self.mood[1] - self.brow) * ease(7.0, dt);
    }
    /// 0 open, 1 shut: closes in 70 ms, opens in 140.
    fn shut(&self) -> f32 { let t = self.blink; if t < 0.07 { t / 0.07 } else if t < 0.10 { 1.0 } else if t < 0.24 { 1.0 - (t - 0.10) / 0.14 } else { 0.0 } }
    /// How much every face bone moves now (share of its baked move) and how the eyes are turned.
    pub fn pose(&self, a: &Actor, rot: &mut [Quat], at: &mut [Vec3]) {
        let Some(b) = a.face else { return }; let (r, _) = (rot[b.head], ()); let s = self.shut(); let squint = self.smile.max(0.0) * 0.14;
        let mut set = |i: usize, k: f32| { let (turn, shift) = a.face_move(i); rot[i] = r * Quat::from_rotation_x(turn * k); at[i] += r * (shift * k); };
        let down = (-self.eyes[1]).max(-0.25) * 0.8; let open = self.brow.max(0.0) * 0.12; // the upper lid rides on the eyeball
        for k in 0..2 { set(b.lid_up[k], (s + (1.0 - s) * (squint * 0.6 + down - open)).clamp(-0.2, 1.0)); set(b.lid_low[k], (s + (1.0 - s) * squint * 2.0).clamp(0.0, 1.0)); set(b.mouth[k], (self.smile * 0.85 + self.wide * 0.5).clamp(-0.5, 1.0)); set(b.brow[k], self.brow + self.jaw * 0.25); }
        set(b.jaw, self.jaw * 0.62);
        for k in b.eye { rot[k] = r * Quat::from_rotation_y(self.eyes[0]) * Quat::from_rotation_x(self.eyes[1]); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn people_blink_like_people() { let mut f = Face::new(7); let (mut n, mut was, mut shut) = (0, false, 0); for _ in 0..60 * 60 { f.step(1.0 / 60.0, None); let on = f.shut() > 0.5; n += (on && !was) as u32; shut += on as u32; was = on; } assert!((10..=32).contains(&n), "{n} blinks a minute"); assert!(shut < 400, "eyes shut for {shut} of 3600 ticks"); }
    #[test] fn eyes_and_head_find_the_target_together() { for (x, z) in [(1.0f32, -2.0f32), (-2.0, -1.0), (0.0, -3.0)] { let mut f = Face::new(3); f.next_dart = 99.0; f.next_blink = 99.0; for _ in 0..120 { f.step(1.0 / 60.0, Some(Vec3::new(x, 0.1, z))); } let want = (-x).atan2(-z); let got = f.turn[0] + f.eyes[0]; assert!((got - want).abs() < 0.03, "looks at {got}, wanted {want}"); } }
    #[test] fn the_mouth_moves_while_speaking_and_rests_after() { let mut f = Face::new(1); f.say("Hello there, have you seen my boxes?", None); let (mut lo, mut hi) = (9.0f32, 0.0f32); for i in 0..120 { f.step(1.0 / 60.0, None); if i > 10 { lo = lo.min(f.jaw); hi = hi.max(f.jaw); } } assert!(hi > 0.35 && lo < 0.1, "{lo}..{hi}"); for _ in 0..400 { f.step(1.0 / 60.0, None); } assert!(f.jaw < 0.01 && f.line.is_none()); }
    #[test] fn a_blink_covers_the_eye() {
        for n in crate::actor::BUILT_IN { let a = crate::actor::load(n).unwrap(); let b = a.face.unwrap_or_else(|| panic!("{n} has no face bones"));
            let moved = |v: &crate::mesh::Vertex| -> Vec3 { let p = Vec3::from(v.pos); (0..4).map(|i| { let bone = v.joints[i] as usize; let c = a.head(bone); let t = if b.lid_up.contains(&bone) || b.lid_low.contains(&bone) { a.face_move(bone).0 } else { 0.0 }; (c + Quat::from_rotation_x(t) * (p - c)) * v.weights[i] }).sum() };
            for k in 0..2 { let of = |bone: usize| -> Vec<Vec3> { a.vertices.iter().filter(|v| v.uv[1] == crate::actor::TEXTURED + 1.0 && (0..4).any(|i| v.joints[i] as usize == bone && v.weights[i] > 0.5)).map(|v| moved(v)).collect() };
                let (up, low) = (of(b.lid_up[k]), of(b.lid_low[k])); assert!(!up.is_empty() && !low.is_empty(), "{n}: eyelids have no skin"); let edge = up.iter().map(|p| p.y).fold(9.0, f32::min); let meet = low.iter().map(|p| p.y).fold(-9.0, f32::max);
                println!("{n} eye {k}: gap {:.1} mm", (edge - meet) * 1000.0); assert!(edge - meet < 0.0015, "{n}: a {:.1} mm gap stays open", (edge - meet) * 1000.0);}
            let (j, _) = a.face_move(b.jaw); assert!(j.abs() > 0.15 && j.abs() < 0.6, "{n}: jaw turns {j}"); }
    }
}
