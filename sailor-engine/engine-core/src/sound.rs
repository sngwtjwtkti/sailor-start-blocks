//! The sound of a game, made from nothing: every effect, the wind, the sea, the birds and the music are synthesised here, so there is no file to load and no licence to check.
//! Sounds live in the world: they come from a side, get quieter and duller with distance, and arrive late (a cannon across the bay flashes first and booms after).
use crate::{ai::GameEvent, sim::Sim};
use glam::Vec3;
use std::{collections::VecDeque, f32::consts::{PI, TAU}, rc::Rc};
pub const RATE: u32 = 44_100;
const SR: f32 = RATE as f32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Music { #[default] None, /// Harp and warm strings.
    Calm, /// Low strings and a driving rhythm; drums join as soon as there is fighting.
    Adventure }
/// `sound` in a game file.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundSpec { #[serde(default)] pub music: Music, /// 0 = quiet world, 1 = normal, up to 2.
    #[serde(default = "one")] pub ambience: f32 }
fn one() -> f32 { 1.0 }

// ---------- building blocks
#[derive(Clone)] struct Rng(u32);
impl Rng { fn u(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; (self.0 >> 8) as f32 / 16_777_216.0 } fn n(&mut self) -> f32 { self.u() * 2.0 - 1.0 } fn r(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.u() } }
/// State-variable filter: low, band and high pass at once, safe to sweep.
#[derive(Clone, Copy, Default)] struct Svf { a: f32, b: f32 }
impl Svf { fn run(&mut self, x: f32, hz: f32, q: f32) -> (f32, f32, f32) { let g = (PI * hz.clamp(10.0, SR * 0.45) / SR).tan(); let k = 1.0 / q; let d = 1.0 / (1.0 + g * (g + k)); let v1 = (self.a + g * (x - self.b)) * d; let v2 = self.b + g * v1; self.a = 2.0 * v1 - self.a; self.b = 2.0 * v2 - self.b; (v2, v1, x - k * v1 - v2) } }
fn buf(secs: f32, mut f: impl FnMut(f32, f32) -> f32) -> Vec<f32> { let n = (secs * SR) as usize; (0..n).map(|i| { let t = i as f32 / SR; let end = ((secs - t) / 0.02).min(1.0); f(t, t / secs) * end }).collect() }
fn sweep(a: f32, b: f32, k: f32) -> f32 { a * (b / a).powf(k.clamp(0.0, 1.0)) }
/// Struck objects ring at their own pitches: (Hz, loudness, seconds to fade).
fn ring(t: f32, modes: &[(f32, f32, f32)]) -> f32 { modes.iter().map(|(f, a, d)| a * (TAU * f * t).sin() * (-t / d * 4.6).exp()).sum() }

// ---------- effects
/// Steel on steel: two blades, each with its own slightly different set of partials, over a hard click.
fn clash(r: &mut Rng, size: f32) -> Vec<f32> { let (a, b) = (r.r(1650.0, 2150.0), r.r(2300.0, 2900.0)); let mut h = Svf::default(); let m: Vec<(f32, f32, f32)> = [1.0, 1.51, 2.24, 2.97, 3.9].iter().enumerate().flat_map(|(i, k)| [(a * k, 0.30 / (1.0 + i as f32 * 0.5), 0.95 * size / (1.0 + i as f32 * 0.6)), (b * k * 1.007, 0.22 / (1.0 + i as f32 * 0.5), 0.7 * size / (1.0 + i as f32 * 0.6))]).filter(|m| m.0 < 15000.0).collect();
    buf(0.9 + 0.4 * size, |t, _| (h.run(r.n(), 4200.0, 0.8).2 * (-t * 110.0).exp() * 0.9 + ring(t, &m) * (1.0 - (-t * 1500.0).exp())) * 0.55) }
/// Thunder: a tearing crack when it is close, then a long uneven roll.
fn thunder(r: &mut Rng, near: f32) -> Vec<f32> { let (mut f, mut g, mut h) = (Svf::default(), Svf::default(), Svf::default()); let rolls: Vec<(f32, f32)> = (0..7).map(|i| (i as f32 * 0.55 + r.r(0.0, 0.5), r.r(0.3, 1.0))).collect();
    buf(6.0, |t, _| { let w = r.n(); let swell: f32 = rolls.iter().map(|(a, k)| if t > *a { k * (-(t - a) * 1.7).exp() * ((t - a) * 14.0).min(1.0) } else { 0.0 }).sum(); let crack = h.run(w, 2400.0, 0.7).1 * (-t * 16.0).exp() * near; (f.run(w, 62.0 + 40.0 * (-t).exp(), 0.9).0 * swell * 3.2 + g.run(w, 240.0, 0.7).0 * swell * (-t * 0.8).exp() * 0.9 + crack * 1.4) * 0.8 }) }
/// A weapon bites: a low body blow, a tearing middle and a short bright edge.
fn struck(r: &mut Rng, size: f32) -> Vec<f32> { let (mut f, mut g) = (Svf::default(), Svf::default()); let mut ph = 0.0f32; buf(0.42, |t, _| { let w = r.n(); ph += TAU * sweep(150.0, 48.0, t / 0.14) / SR; (ph.sin() * (-t * 20.0).exp() * 1.1 * size.min(1.5) + f.run(w, sweep(2600.0, 500.0, t / 0.12), 1.3).1 * (-t * 26.0).exp() * 1.3 + g.run(w, 5200.0, 0.7).2 * (-t * 70.0).exp() * 0.5) * 0.7 }) }
fn cannon(r: &mut Rng, size: f32) -> Vec<f32> { let (mut f, mut g, mut h) = (Svf::default(), Svf::default(), Svf::default()); let mut ph = 0.0; let s = size.clamp(0.5, 3.0);
    buf(1.9 + 0.5 * s, |t, _| { let w = r.n(); let crack = h.run(w, 2600.0, 0.8).2 * (-t * 90.0).exp(); let body = f.run(w, sweep(1500.0, 70.0, t / 0.5), 0.9).0 * (-t * 5.0 / s).exp(); let tail = g.run(w, 190.0, 0.7).0 * (-t * 1.7 / s).exp() * (t * 30.0).min(1.0); ph += TAU * sweep(125.0, 32.0, t / 0.35) / SR; ((crack * 0.9 + body * 3.0 + tail * 1.5 + ph.sin() * 1.5 * (-t * 5.5 / s).exp()) * 1.3).tanh() * 0.95 }) }
fn explosion(r: &mut Rng, size: f32) -> Vec<f32> { let (mut f, mut g, mut c) = (Svf::default(), Svf::default(), Svf::default()); let mut ph = 0.0; let s = (size / 4.0).clamp(0.4, 2.2); let mut spark = 0.0f32;
    buf(1.4 + 1.4 * s, |t, _| { let w = r.n(); let body = f.run(w, sweep(2400.0, 55.0, t / (0.9 * s)), 0.8).0 * (-t * 3.2 / s).exp(); let rumble = g.run(w, 95.0, 1.2).0 * (-t * 1.4 / s).exp() * (t * 12.0).min(1.0); if r.u() < 0.0012 * (-t * 2.0).exp() && t > 0.06 { spark = r.r(0.4, 1.0); } spark *= 0.9965; let debris = c.run(w * spark, 1700.0, 1.6).1; ph += TAU * sweep(95.0, 26.0, t / 0.5) / SR; ((body * 2.8 + rumble * 2.6 + debris * 0.9 + ph.sin() * 1.4 * (-t * 3.6 / s).exp()) * 1.3).tanh() * 0.95 }) }
fn splash(r: &mut Rng, size: f32) -> Vec<f32> { let (mut f, mut g) = (Svf::default(), Svf::default()); let s = size.clamp(0.3, 4.0).sqrt(); let mut drop = 0.0f32; let mut dh = 900.0f32; let mut ph = 0.0f32;
    buf(0.7 + 0.7 * s, |t, _| { let w = r.n(); let up = f.run(w, sweep(350.0, 2600.0, t / 0.25) / s, 0.7).1 * (t * 40.0).min(1.0) * (-t * 4.5 / s).exp(); let fall = g.run(w, 3200.0, 0.6).1 * smooth(0.12, 0.4, t) * (-(t - 0.3).max(0.0) * 4.0 / s).exp() * 0.5; if t > 0.25 && r.u() < 0.0009 { drop = r.r(0.15, 0.4); dh = r.r(700.0, 2100.0); } drop *= 0.9985; dh *= 1.0001; ph += TAU * dh / SR; (up * 1.9 + fall + ph.sin() * drop * 0.25) * 0.8 }) }
fn smooth(a: f32, b: f32, x: f32) -> f32 { let k = ((x - a) / (b - a)).clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) }
/// Wood, metal or stone being hit: a click and the object's own ringing.
fn knock(r: &mut Rng, hard: f32, kind: u8) -> Vec<f32> { let (base, modes, d): (f32, &[(f32, f32)], f32) = match kind { 0 => (r.r(150.0, 240.0), &[(1.0, 1.0), (2.1, 0.55), (3.4, 0.3), (5.2, 0.14)], 0.14), 1 => (r.r(320.0, 520.0), &[(1.0, 0.8), (1.48, 0.7), (2.56, 0.5), (3.9, 0.4), (5.4, 0.25)], 0.55), _ => (r.r(90.0, 140.0), &[(1.0, 1.0), (2.7, 0.3)], 0.07) };
    let m: Vec<_> = modes.iter().map(|(f, a)| (base * f * r.r(0.97, 1.03), *a, d / f.sqrt())).collect(); let mut f = Svf::default(); let g = (0.25 + hard * 0.5).min(1.0); buf(d * 2.2 + 0.08, |t, _| { let click = f.run(r.n(), 1800.0 + 2500.0 * hard, 0.7).1 * (-t * 160.0).exp(); ((ring(t, &m) * 0.45 + click * 1.3) * g).tanh() }) }
fn shatter(r: &mut Rng) -> Vec<f32> { let mut out = vec![0.0f32; (1.1 * SR) as usize]; for k in 0..26 { let p = knock(r, 0.5, if k % 3 == 0 { 2 } else { 0 }); let at = ((k as f32 / 26.0).powf(1.7) * 0.7 * SR) as usize; let g = 0.6 * (1.0 - k as f32 / 30.0); for (i, s) in p.iter().enumerate() { if let Some(o) = out.get_mut(at + i) { *o += s * g; } } } for o in &mut out { *o = (*o * 0.9).tanh(); } out }
/// One step: heel then toe. 0 = pavement, 1 = grass, 2 = sand or shallow water.
fn step(r: &mut Rng, on: u8) -> Vec<f32> { let mut f = Svf::default(); let (hz, q, thump, dur) = match on { 0 => (r.r(1500.0, 2300.0), 0.9, 0.55, 0.16), 1 => (r.r(2600.0, 3800.0), 0.6, 0.22, 0.22), _ => (r.r(1100.0, 1700.0), 0.6, 0.3, 0.24) }; let toe = r.r(0.05, 0.08); let low = r.r(75.0, 105.0);
    buf(dur, |t, _| { let e = (-t * if on == 0 { 70.0 } else { 34.0 }).exp() * (t * 400.0).min(1.0) + 0.6 * (-(t - toe).max(0.0) * if on == 0 { 90.0 } else { 40.0 }).exp() * smooth(toe - 0.006, toe, t); (f.run(r.n(), hz, q).1 * e * 0.6 + (TAU * low * t).sin() * thump * (-t * 42.0).exp()) * 0.55 }) }
fn bells(notes: &[(f32, f32)], decay: f32) -> Vec<f32> { let end = notes.iter().map(|n| n.1).fold(0.0, f32::max) + decay; buf(end, |t, _| notes.iter().filter(|n| t >= n.1).map(|(f, at)| { let u = t - at; ring(u, &[(*f, 0.5, decay), (f * 2.0, 0.22, decay * 0.6), (f * 3.01, 0.12, decay * 0.35), (f * 4.2, 0.05, decay * 0.2)]) * (u * 900.0).min(1.0) }).sum::<f32>() * 0.55) }
fn whoosh(r: &mut Rng, up: bool) -> Vec<f32> { let mut f = Svf::default(); buf(0.32, |_, k| f.run(r.n(), if up { sweep(500.0, 1900.0, k) } else { sweep(1700.0, 420.0, k) }, 1.4).1 * (k * PI).sin().powi(2) * 0.5) }
fn thud(r: &mut Rng) -> Vec<f32> { let mut f = Svf::default(); let mut ph = 0.0; buf(0.3, |t, _| { ph += TAU * sweep(140.0, 50.0, t / 0.12) / SR; ((ph.sin() * (-t * 16.0).exp() * 1.2 + f.run(r.n(), 900.0, 0.8).0 * (-t * 45.0).exp() * 1.4) * 1.2).tanh() * 0.8 }) }
fn creak(r: &mut Rng) -> Vec<f32> { let (mut a, mut b) = (Svf::default(), Svf::default()); let (f0, f1) = (r.r(38.0, 70.0), r.r(38.0, 70.0)); let mut ph = 0.0f32; let res = r.r(420.0, 760.0); buf(r.r(0.7, 1.5), |_, k| { ph += (f0 + (f1 - f0) * k) / SR; let stick = if ph.fract() < 0.06 { 1.0 } else { 0.0 } * (1.0 + 0.0); let x = stick * (k * PI).sin(); (a.run(x, res, 9.0).1 + b.run(x, res * 2.3, 11.0).1 * 0.5) * 0.9 }) }
fn bird(r: &mut Rng) -> Vec<f32> { let n = 2 + (r.u() * 5.0) as usize; let f = r.r(2500.0, 4600.0); let gap = r.r(0.09, 0.20); let (bend, wob) = (r.r(-0.35, 0.5), r.r(18.0, 60.0)); let mut ph = 0.0; buf(n as f32 * gap + 0.1, |t, _| { let i = (t / gap) as usize; if i >= n { return 0.0; } let u = (t - i as f32 * gap) / (gap * 0.7); if u >= 1.0 { return 0.0; } let hz = f * (1.0 + bend * u * if i % 2 == 0 { 1.0 } else { -0.6 }) * (1.0 + 0.03 * (t * TAU * wob).sin()); ph += TAU * hz / SR; (ph.sin() + 0.15 * (2.0 * ph).sin()) * (u * PI).sin().powi(2) * 0.3 }) }
/// A plucked string (Karplus and Strong): noise going round a loop as long as the note.
fn pluck(r: &mut Rng, hz: f32, secs: f32, soft: f32) -> Vec<f32> { let n = (SR / hz) as usize; let mut f = Svf::default(); let mut l: VecDeque<f32> = (0..n.max(2)).map(|_| f.run(r.n(), 900.0 + 3500.0 * soft, 0.7).0).collect(); let keep = (0.001f32).powf(1.0 / (secs * hz)); buf(secs, |_, _| { let a = l.pop_front().unwrap(); let b = l[0]; l.push_back((a + b) * 0.5 * keep); a * 0.8 }) }
fn drum(r: &mut Rng, low: bool) -> Vec<f32> { let mut f = Svf::default(); let mut ph = 0.0; let (a, b, d) = if low { (118.0, 46.0, 5.0) } else { (230.0, 120.0, 12.0) }; buf(if low { 1.0 } else { 0.4 }, |t, _| { ph += TAU * sweep(a, b, t / 0.09) / SR; ((ph.sin() * (-t * d).exp() * 1.5 + f.run(r.n(), if low { 600.0 } else { 1800.0 }, 0.8).0 * (-t * 38.0).exp()) * 1.2).tanh() * 0.8 }) }
/// Bowed strings: several slightly mistuned saws through a soft filter.
fn strings(r: &mut Rng, hz: f32, secs: f32, bright: f32, attack: f32) -> Vec<f32> { let mut ph: Vec<(f32, f32)> = (0..5).map(|i| (r.u(), hz * (1.0 + (i as f32 - 2.0) * 0.0031 + r.n() * 0.0006))).collect(); let mut f = Svf::default(); let rel = (secs * 0.35).min(1.2); buf(secs, |t, _| { let vib = 1.0 + 0.0032 * (TAU * 5.2 * t).sin() * smooth(0.3, 0.9, t); let x: f32 = ph.iter_mut().map(|(p, h)| { *p = (*p + *h * vib / SR).fract(); *p * 2.0 - 1.0 }).sum::<f32>() / 5.0; let e = smooth(0.0, attack, t) * smooth(0.0, rel, secs - t); f.run(x, (hz * 2.0 + 900.0 * bright) * (0.6 + 0.4 * e), 0.8).0 * e * 0.6 }) }

// ---------- the room
/// Small stereo reverb (four combs and two all-passes a side), just enough air around things.
struct Room { comb: [[(Vec<f32>, usize, f32); 4]; 2], pass: [[(Vec<f32>, usize); 2]; 2] }
impl Room {
    fn new() -> Self { let c = [1557usize, 1617, 1491, 1422]; let a = [225usize, 556]; Self { comb: [0, 23].map(|s| c.map(|n| (vec![0.0; n + s], 0, 0.0))), pass: [0, 23].map(|s| a.map(|n| (vec![0.0; n + s], 0))) } }
    fn run(&mut self, x: f32) -> [f32; 2] { let mut o = [0.0; 2]; for s in 0..2 { let mut y = 0.0; for (b, i, lp) in &mut self.comb[s] { let v = b[*i]; *lp = v * 0.72 + *lp * 0.28; b[*i] = x + *lp * 0.80; *i = (*i + 1) % b.len(); y += v; } for (b, i) in &mut self.pass[s] { let v = b[*i]; let z = y * 0.25; b[*i] = z + v * 0.5; y = (v - z * 0.5) * 4.0 * 0.9; *i = (*i + 1) % b.len(); } o[s] = y * 0.05; } o }
}
struct Voice { pcm: Rc<Vec<f32>>, at: f64, speed: f64, l: f32, r: f32, wait: usize, dull: f32, lp: [f32; 2], air: f32 }

/// Everything heard: call [`Audio::tick`] once per simulation tick and [`Audio::render`] for the samples.
pub struct Audio {
    spec: SoundSpec, rng: Rng, voices: Vec<Voice>, room: Room, ear: Vec3, right: Vec3, clock: f64,
    rumbled: bool, rain: f32, patter: [Svf; 4], drip: f32, sea: bool, wild: f32, night: bool, wind: [Svf; 2], surf: [Svf; 3], wash: Svf, ship: f32, next_bird: f32, next_creak: f32, pub heat: f32, beat: f64, bar: i64, steps: [Vec<Rc<Vec<f32>>>; 3], walked: f32, last: Vec3, outcome: u8, peak: f32,
}
impl Audio {
    pub fn new(p: &crate::game::Project) -> Self {
        let mut rng = Rng(p.seed as u32 | 1 | 0x5A17_0000); let steps = [0u8, 1, 2].map(|k| (0..6).map(|_| Rc::new(step(&mut rng, k))).collect()); let e = p.environment.as_ref(); let hour = e.and_then(|e| e.time_arg()).and_then(|t| t.parse::<f32>().ok());
        Self { spec: p.sound.unwrap_or(SoundSpec { music: Music::None, ambience: 1.0 }), rng, voices: vec![], room: Room::new(), ear: Vec3::ZERO, right: Vec3::X, clock: 0.0, rumbled: false, rain: e.map_or(0.0, |e| e.rain), patter: [Svf::default(); 4], drip: 0.0, sea: p.world.sea.is_some(), wild: if e.is_some() { 1.0 } else { 0.0 }, night: hour.is_some_and(|h| !(5.5..20.5).contains(&h)) || e.and_then(|e| e.time_arg()).as_deref() == Some("night"),
            wind: Default::default(), surf: Default::default(), wash: Svf::default(), ship: 0.0, next_bird: 1.5, next_creak: 2.0, heat: 0.0, beat: 0.0, bar: -1, steps, walked: 0.0, last: Vec3::NAN, outcome: 0, peak: 1.0 }
    }
    /// A sound from a place in the world. `loud` is how far it carries: metres at which it is still at half volume.
    fn play(&mut self, pcm: Vec<f32>, at: Option<Vec3>, gain: f32, loud: f32) { self.play_rc(Rc::new(pcm), at, gain, loud, 0.0) }
    fn play_rc(&mut self, pcm: Rc<Vec<f32>>, at: Option<Vec3>, gain: f32, loud: f32, delay: f32) {
        let (d, pan) = at.map_or((0.0, 0.0), |p| { let v = p - self.ear; let d = v.length(); (d, (v.dot(self.right) / d.max(1.0)).clamp(-1.0, 1.0) * (d / 3.0).min(1.0)) }); let g = gain / (1.0 + (d / loud).powf(1.4)); if g < 0.004 { return; }
        if self.voices.len() >= 40 { let i = self.voices.iter().enumerate().max_by_key(|(_, v)| v.at as usize).map_or(0, |x| x.0); self.voices.swap_remove(i); }
        let a = (pan + 1.0) * PI * 0.25; let speed = self.rng.r(0.95, 1.05) as f64; self.voices.push(Voice { pcm, at: 0.0, speed: if at.is_some() { speed } else { 1.0 }, l: a.cos() * 1.3 * g, r: a.sin() * 1.3 * g, wait: ((d / 343.0 + delay) * SR) as usize, dull: (1.0 / (1.0 + d / 70.0)).clamp(0.05, 1.0), lp: [0.0; 2], air: 0.25 + (d / 120.0).min(0.6) });
    }
    /// A sound by name, as scripts and rules ask for it.
    pub fn cue(&mut self, name: &str) {
        let r = &mut self.rng; let has = |w: &[&str]| w.iter().any(|x| name.contains(x));
        let (p, g) = if has(&["explo", "boom", "blast"]) { (explosion(r, 5.0), 0.7) } else if has(&["cannon", "shot", "gun"]) { (cannon(r, 1.2), 0.7) } else if has(&["coin", "pickup", "collect", "gem"]) { (bells(&[(1318.5, 0.0), (1975.5, 0.07)], 0.55), 0.45) } else if has(&["win", "zone", "chime", "level"]) { (bells(&[(523.3, 0.0), (659.3, 0.12), (784.0, 0.24), (1046.5, 0.38)], 1.6), 0.6) }
            else if has(&["lose", "fail", "over"]) { (bells(&[(392.0, 0.0), (349.2, 0.22), (311.1, 0.44), (261.6, 0.7)], 1.6), 0.5) } else if has(&["splash", "water"]) { (splash(r, 1.0), 0.6) } else if has(&["hit", "hurt", "punch"]) { (thud(r), 0.7) } else if has(&["jump", "dash", "swing", "whoosh"]) { (whoosh(r, true), 0.5) } else if has(&["alert", "alarm"]) { (bells(&[(880.0, 0.0), (932.3, 0.10), (880.0, 0.20)], 0.4), 0.5) } else if has(&["door", "wood", "crate"]) { (knock(r, 0.8, 0), 0.7) } else if has(&["metal", "clang"]) { (knock(r, 0.8, 1), 0.6) } else { (bells(&[(784.0, 0.0)], 0.35), 0.35) };
        self.play(p, None, g, 1.0);
    }
    /// Listens to one tick of the game from the camera.
    pub fn tick(&mut self, s: &Sim, eye: Vec3, target: Vec3, dt: f32) {
        self.ear = eye; self.right = (target - eye).cross(Vec3::Y).normalize_or(Vec3::X); self.heat = (self.heat - dt * 0.07).max(0.0); let me = s.player_pos(); let person = s.helm.is_none() && s.car.is_none();
        for e in s.new_events().to_vec() { let r = &mut self.rng; match e {
            GameEvent::Shot { at, size, .. } => { let p = cannon(r, size); self.heat = (self.heat + 0.18).min(1.0); let late = self.rng.r(0.0, 0.09); self.play_rc(Rc::new(p), Some(at.into()), 0.85, 45.0, late); }
            GameEvent::Blast { at, radius, fire: true } => { let p = explosion(r, radius); self.heat = (self.heat + 0.15).min(1.0); self.play(p, Some(at.into()), 1.0, 30.0 + radius * 4.0); }
            GameEvent::Clash { at, size, .. } => { let p = clash(r, size); self.heat = (self.heat + 0.12).min(1.0); self.play(p, Some(at.into()), 0.55, 9.0); } GameEvent::Struck { at, size, .. } => { let p = struck(r, size); self.heat = (self.heat + 0.12).min(1.0); self.play(p, Some(at.into()), 0.8, 8.0); }
            GameEvent::Blast { at, .. } => { let p = shatter(r); self.play(p, Some(at.into()), 0.7, 14.0); } GameEvent::Splash { at, size } => { let p = splash(r, size); self.play(p, Some(at.into()), 0.75, 16.0 + 8.0 * size); }
            GameEvent::Impact { at, speed } => { let h = (speed / 14.0).min(1.0); let k = if r.u() < 0.6 { 0 } else { 1 }; let p = knock(r, h, k); self.play(p, Some(at.into()), 0.25 + 0.6 * h, 8.0); }
            GameEvent::Jumped | GameEvent::Dashed if person => { let p = whoosh(r, true); self.play(p, Some(me), 0.35, 6.0); } GameEvent::PickedUp { .. } => self.cue("coin"), GameEvent::ZoneEntered => self.cue("zone"), GameEvent::Caught => self.cue("hurt"), GameEvent::GuardAlert => { self.heat = (self.heat + 0.5).min(1.0); self.cue("alert"); } _ => {} } }
        if let Some((t, k)) = s.lightning { if t < 0.5 && !self.rumbled { self.rumbled = true; let p = thunder(&mut self.rng, k); self.play_rc(Rc::new(p), None, (0.45 + 0.5 * k).min(1.0), 1.0, 0.25 + 2.4 * (1.0 - k).max(0.0)); } } else { self.rumbled = false; }
        for n in &s.sound_cues { self.cue(&n.clone()); }
        // Steps follow the feet: every 0.75 m walking, longer strides running.
        if person { let d = if self.last.is_finite() { let v = me - self.last; Vec3::new(v.x, 0.0, v.z).length() } else { 0.0 }; self.last = me; let speed = d / dt.max(1e-4); let ground = s.player.and_then(|p| s.ecs.bodies.get(p)).is_some_and(|b| b.grounded()); if ground && speed > 0.5 && speed < 20.0 { self.walked += d; if self.walked > 0.62 + speed * 0.14 { self.walked = 0.0; let on = if crate::terrain::is_open() && crate::terrain::height(me.x, me.z) < crate::terrain::WATER_LEVEL + 0.5 { 2 } else if crate::renderer::on_pavement(me) || !crate::terrain::is_open() { 0 } else { 1 }; let k = (self.rng.u() * 6.0) as usize % 6; let p = self.steps[on][k].clone(); self.play_rc(p, Some(me), 0.20 + 0.03 * speed.min(7.0), 7.0, 0.0); } } }
        let o = match s.game.as_ref().map(|g| g.status) { Some(crate::gamerules::Status::Won) => 1, Some(crate::gamerules::Status::Lost) => 2, _ => 0 }; if o != self.outcome { self.outcome = o; match o { 1 => self.cue("win"), 2 => self.cue("lose"), _ => {} } }
        self.ship = if s.helm.is_some() { s.car.map_or(0.0, |c| (c.speed.abs() / 12.0).min(1.3)) } else { 0.0 };
        let amb = self.spec.ambience; if self.wild > 0.0 && amb > 0.0 && self.rain < 0.15 { self.next_bird -= dt; if self.next_bird <= 0.0 { self.next_bird = self.rng.r(0.7, 5.0) * if self.sea { 2.5 } else { 1.0 }; if !self.night { let a = self.rng.r(0.0, TAU); let d = self.rng.r(12.0, 45.0); let p = bird(&mut self.rng); self.play(p, Some(eye + Vec3::new(a.cos() * d, 5.0, a.sin() * d)), 0.35 * amb * if self.sea { 0.5 } else { 1.0 }, 12.0); } } }
        if s.helm.is_some() { self.next_creak -= dt; if self.next_creak <= 0.0 { self.next_creak = self.rng.r(1.2, 4.5); let p = creak(&mut self.rng); self.play(p, Some(me), 0.5 * amb, 40.0); } }
    }
    fn music(&mut self, n: usize) {
        if self.spec.music == Music::None || self.outcome != 0 { return; } let bpm = if self.spec.music == Music::Calm { 72.0 } else { 104.0 }; let before = self.beat; self.beat += n as f64 / SR as f64 * bpm / 60.0 * 2.0; // in eighths
        let (a, b) = (before.floor() as i64, self.beat.floor() as i64); if a == b && self.bar >= 0 { return; } let e = b; self.bar = e; let (i, bar) = (e.rem_euclid(8), e.div_euclid(8)); let hz = |semi: i32| 146.83 * 2f32.powf(semi as f32 / 12.0); // from D
        let roots = if self.spec.music == Music::Calm { [0, 8, 3, 10] } else { [0, 0, 8, 10] }; let root = roots[bar.rem_euclid(4) as usize]; let third = if root == 0 { 3 } else { 4 }; let len = 60.0 / bpm as f32 * 4.3;
        if i == 0 { for (s, g) in [(root - 12, 0.20), (root, 0.12), (root + third, 0.09), (root + 7, 0.10)] { let p = strings(&mut self.rng, hz(s), len, 0.5 + self.heat, 0.7); self.play(p, None, g, 1.0); } }
        if self.spec.music == Music::Calm { if i % 2 == 0 || self.rng.u() < 0.35 { let c = [0, 7, 12, 12 + third, 19, 12 + third, 24, 19][i as usize]; let p = pluck(&mut self.rng, hz(root + c), 2.6, 0.5); let g = self.rng.r(0.16, 0.26); self.play(p, None, g, 1.0); } return; }
        // Adventure: a restless low figure; war drums and high strings rise with the heat of the fight.
        let fig = [0, 0, 7, 0, third, 0, 7, 12][i as usize]; let p = strings(&mut self.rng, hz(root - 12 + fig), 0.28, 1.0 + self.heat * 2.0, 0.015); let g = 0.14 + 0.16 * self.heat; self.play(p, None, g, 1.0);
        if self.heat > 0.12 { let h = self.heat; if matches!(i, 0 | 3 | 6) { let p = drum(&mut self.rng, true); self.play(p, None, 0.35 + 0.4 * h, 1.0); } if h > 0.45 && matches!(i, 2 | 5 | 7) { let p = drum(&mut self.rng, false); self.play(p, None, 0.3 * h, 1.0); } if h > 0.35 && i % 4 == 0 { let m = [12, 14, 15, 19, 20, 19, 15, 14][(e.div_euclid(4)).rem_euclid(8) as usize]; let p = strings(&mut self.rng, hz(m), len * 0.5, 2.0, 0.08); self.play(p, None, 0.16 * h, 1.0); } }
        else if i == 4 && self.rng.u() < 0.7 { let m = [12, 15, 19, 22][(self.rng.u() * 4.0) as usize % 4]; let p = pluck(&mut self.rng, hz(root + m), 2.4, 0.6); self.play(p, None, 0.2, 1.0); }
    }
    /// The next `n` stereo samples, interleaved left and right.
    pub fn render(&mut self, n: usize) -> Vec<f32> {
        self.music(n); let mut out = vec![0.0f32; n * 2]; let mut send = vec![0.0f32; n];
        for v in &mut self.voices { for i in 0..n { if v.wait > 0 { v.wait -= 1; continue; } let k = v.at as usize; if k + 1 >= v.pcm.len() { break; } let f = (v.at - k as f64) as f32; let x = v.pcm[k] * (1.0 - f) + v.pcm[k + 1] * f; v.at += v.speed; v.lp[0] += (x - v.lp[0]) * v.dull; v.lp[1] += (v.lp[0] - v.lp[1]) * v.dull.sqrt(); let y = v.lp[1]; out[i * 2] += y * v.l; out[i * 2 + 1] += y * v.r; send[i] += y * (v.l + v.r) * 0.5 * v.air; } }
        self.voices.retain(|v| (v.at as usize) + 1 < v.pcm.len()); let amb = self.spec.ambience * self.wild;
        for i in 0..n { let t = self.clock as f32; self.clock += 1.0 / SR as f64; let (w1, w2) = (self.rng.n(), self.rng.n()); let (mut l, mut r) = (0.0, 0.0);
            if amb > 0.0 { let gust = 0.5 + 0.28 * (t * 0.23).sin() + 0.22 * (t * 0.61 + 1.7).sin(); let a = self.wind[0].run(w1, 190.0 + 330.0 * gust, 0.9).1; let b = self.wind[1].run(w2, 210.0 + 290.0 * gust, 0.9).1; let g = 0.05 * (0.3 + gust) * if self.sea { 1.3 } else { 1.0 }; l += (a * 0.8 + b * 0.2) * g; r += (b * 0.8 + a * 0.2) * g;
                if self.sea { for (k, (per, ph)) in [(7.3f32, 0.0f32), (9.9, 2.1), (13.7, 4.0)].iter().enumerate() { let s = (0.5 + 0.5 * (TAU * t / per + ph).sin()).powi(3); let x = self.surf[k].run(if k == 1 { w2 } else { w1 }, 260.0 + 1500.0 * s, 0.6).0 * (0.25 + s) * 0.10; let p = [0.25, 0.75, 0.5][k]; l += x * (1.0 - p); r += x * p; } let x = self.wash.run(w1 * 0.5 + w2 * 0.5, 900.0 + 900.0 * self.ship, 0.5).1 * self.ship * 0.07; l += x; r += x; } l *= amb; r *= amb; }
            // Rain: a wide soft hiss of thousands of drops, a lower roar when it pours, and single drops close by.
            if self.rain > 0.0 { let k = self.rain * self.spec.ambience; let swell = 0.85 + 0.15 * (t * 0.31).sin(); let a = self.patter[0].run(w1, 5200.0, 0.6).1; let b = self.patter[1].run(w2, 4700.0, 0.6).1; let low = self.patter[2].run(w1 + w2, 620.0, 0.6).1; if self.rng.u() < 0.00045 * (0.3 + k) { self.drip = self.rng.r(0.3, 1.0); } self.drip *= 0.9965; let d = self.patter[3].run(w1 * self.drip, 2100.0, 3.0).1; l += (a * 0.050 + low * 0.016 + d * 0.06) * k * swell; r += (b * 0.050 + low * 0.016 + d * 0.045) * k * swell; }
            let wet = self.room.run(send[i]); for (k, x) in [(0, l + wet[0]), (1, r + wet[1])] { let o = &mut out[i * 2 + k]; *o += x; } let hi = out[i * 2].abs().max(out[i * 2 + 1].abs()); // limiter: loud moments duck instead of crackling
            self.peak = if hi > self.peak { hi } else { self.peak + (1.0f32.max(hi) - self.peak) * 0.00004 }; for k in 0..2 { out[i * 2 + k] = (out[i * 2 + k] / self.peak.max(1.0) * 0.94).clamp(-1.0, 1.0); } }
        out
    }
}
/// 16-bit stereo WAV.
pub fn wav(samples: &[f32]) -> Vec<u8> { let d = samples.len() as u32 * 2; let mut b = vec![]; b.extend(b"RIFF"); b.extend((36 + d).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(2u16.to_le_bytes()); b.extend(RATE.to_le_bytes()); b.extend((RATE * 4).to_le_bytes()); b.extend(4u16.to_le_bytes()); b.extend(16u16.to_le_bytes()); b.extend(b"data"); b.extend(d.to_le_bytes()); for s in samples { b.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); } b }

#[cfg(test)]
mod tests {
    use super::*;
    fn rms(v: &[f32]) -> f32 { (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt() }
    #[test] fn every_effect_is_clean_and_audible() { let mut r = Rng(9); let all: Vec<(&str, Vec<f32>)> = vec![("cannon", cannon(&mut r, 1.5)), ("explosion", explosion(&mut r, 6.0)), ("splash", splash(&mut r, 1.5)), ("wood", knock(&mut r, 1.0, 0)), ("metal", knock(&mut r, 1.0, 1)), ("shatter", shatter(&mut r)), ("stone step", step(&mut r, 0)), ("grass step", step(&mut r, 1)), ("coin", bells(&[(1318.5, 0.0)], 0.5)), ("thud", thud(&mut r)), ("creak", creak(&mut r)), ("bird", bird(&mut r)), ("harp", pluck(&mut r, 220.0, 2.0, 0.5)), ("drum", drum(&mut r, true)), ("strings", strings(&mut r, 146.8, 2.0, 1.0, 0.3))];
        for (n, v) in all { assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.6), "{n} clips"); assert!(rms(&v) > 0.01, "{n} is silent: {}", rms(&v)); assert!(v.last().unwrap().abs() < 0.02, "{n} ends with a click"); let dc = v.iter().sum::<f32>() / v.len() as f32; assert!(dc.abs() < 0.05, "{n} leans {dc}"); } }
    fn audio() -> Audio { let (p, _) = crate::game::Project::from_json(include_str!("../games/coin_dash.json")).unwrap(); Audio::new(&p) }
    #[test] fn a_far_cannon_is_later_quieter_and_duller() { let hear = |d: f32| { let mut a = audio(); a.wild = 0.0; let p = cannon(&mut Rng(5), 1.5); a.play(p, Some(Vec3::new(0.0, 0.0, -d)), 0.8, 45.0); let v = a.render(RATE as usize * 2); let first = v.iter().position(|x| x.abs() > 0.01).unwrap_or(usize::MAX) / 2; let hiss: f32 = rms(&v.windows(3).map(|w| w[2] - w[0]).collect::<Vec<_>>()) / rms(&v); (first as f32 / SR, rms(&v), hiss) }; let (near, far) = (hear(5.0), hear(200.0)); assert!((far.0 - near.0 - 195.0 / 343.0).abs() < 0.08, "arrives {} s later", far.0 - near.0); assert!(far.1 < near.1 * 0.4); assert!(far.2 < near.2); }
    #[test] fn things_on_the_left_are_heard_on_the_left() { let mut a = audio(); a.wild = 0.0; let p = thud(&mut Rng(5)); a.play(p, Some(Vec3::new(-8.0, 0.0, 0.0)), 0.8, 20.0); let v = a.render(8000); let side = |k: usize| rms(&v.iter().skip(k).step_by(2).copied().collect::<Vec<_>>()); assert!(side(0) > side(1) * 3.0, "{} {}", side(0), side(1)); }
    #[test] fn a_hundred_explosions_at_once_never_clip() { let mut a = audio(); for k in 0..100 { let p = explosion(&mut Rng(k + 1), 8.0); a.play(p, None, 1.0, 50.0); } let v = a.render(RATE as usize); assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.0)); assert!(a.voices.len() <= 40); }
}
