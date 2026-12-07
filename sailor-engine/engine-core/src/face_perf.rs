//! Facial performance layer on top of the 52 ARKit controls in `facial_channels`:
//! text -> visemes -> co-articulated mouth curves, an emotion layer that yields the mouth to speech,
//! and procedural blinks + saccades. Fully deterministic (seeded). Output is one `Controls` per frame.
//! Limits (honest): grapheme rules are English-only and approximate; real audio alignment (forced aligner)
//! and video face-capture feed the same `Viseme`/`Controls` types and are NOT implemented here.
use crate::facial_channels::{Controls, NAMES};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Viseme { Sil, PP, FF, TH, DD, KK, CH, SS, NN, RR, AA, E, I, O, U }

fn set(c: &mut Controls, name: &str, w: f32) { if let Some(i) = NAMES.iter().position(|n| *n == name) { c.0[i] = w.clamp(0.0, 1.0); } }
fn set2(c: &mut Controls, base: &str, w: f32) { set(c, &format!("{base}Left"), w); set(c, &format!("{base}Right"), w); }

pub fn viseme_controls(v: Viseme) -> Controls {
    let mut c = Controls::default();
    match v {
        Viseme::Sil => {}
        Viseme::PP => { set(&mut c, "mouthClose", 0.9); set(&mut c, "jawOpen", 0.12); set2(&mut c, "mouthPress", 0.7); }
        Viseme::FF => { set(&mut c, "mouthRollLower", 0.6); set2(&mut c, "mouthUpperUp", 0.3); set(&mut c, "jawOpen", 0.1); }
        Viseme::TH => { set(&mut c, "tongueOut", 0.4); set(&mut c, "jawOpen", 0.15); }
        Viseme::DD => { set(&mut c, "jawOpen", 0.2); set(&mut c, "tongueOut", 0.1); set2(&mut c, "mouthStretch", 0.1); }
        Viseme::KK => { set(&mut c, "jawOpen", 0.25); }
        Viseme::CH => { set(&mut c, "mouthFunnel", 0.6); set(&mut c, "mouthPucker", 0.3); set(&mut c, "jawOpen", 0.15); }
        Viseme::SS => { set2(&mut c, "mouthStretch", 0.35); set(&mut c, "jawOpen", 0.08); set2(&mut c, "mouthSmile", 0.15); }
        Viseme::NN => { set(&mut c, "jawOpen", 0.15); }
        Viseme::RR => { set(&mut c, "mouthPucker", 0.4); set(&mut c, "mouthFunnel", 0.2); set(&mut c, "jawOpen", 0.2); }
        Viseme::AA => { set(&mut c, "jawOpen", 0.7); set2(&mut c, "mouthLowerDown", 0.3); }
        Viseme::E => { set(&mut c, "jawOpen", 0.38); set2(&mut c, "mouthSmile", 0.4); set2(&mut c, "mouthStretch", 0.3); }
        Viseme::I => { set(&mut c, "jawOpen", 0.3); set2(&mut c, "mouthSmile", 0.5); set2(&mut c, "mouthStretch", 0.4); }
        Viseme::O => { set(&mut c, "jawOpen", 0.45); set(&mut c, "mouthFunnel", 0.7); set(&mut c, "mouthPucker", 0.2); }
        Viseme::U => { set(&mut c, "jawOpen", 0.15); set(&mut c, "mouthPucker", 0.8); set(&mut c, "mouthFunnel", 0.3); }
    }
    c
}

#[derive(Clone, Debug, Serialize)]
pub struct Key { pub t: f32, pub dur: f32, pub v: Viseme }

fn is_vowel(v: Viseme) -> bool { matches!(v, Viseme::AA | Viseme::E | Viseme::I | Viseme::O | Viseme::U) }

/// Rule-based English grapheme -> viseme timeline. `rate` 1.0 = conversational.
pub fn text_to_keys(text: &str, rate: f32) -> Vec<Key> {
    let s: Vec<char> = text.to_lowercase().chars().collect();
    let r = rate.clamp(0.4, 3.0);
    let (mut t, mut out, mut i) = (0.0f32, Vec::new(), 0usize);
    let mut push = |v: Viseme, d: f32, t: &mut f32, out: &mut Vec<Key>| { let d = d / r; out.push(Key { t: *t, dur: d, v }); *t += d; };
    while i < s.len() {
        let c = s[i]; let n = s.get(i + 1).copied().unwrap_or(' ');
        let (v, adv) = match (c, n) {
            ('t', 'h') => (Viseme::TH, 2), ('s', 'h') | ('c', 'h') => (Viseme::CH, 2), ('p', 'h') => (Viseme::FF, 2),
            ('n', 'g') => (Viseme::NN, 2), ('c', 'k') => (Viseme::KK, 2), ('w', 'h') => (Viseme::U, 2),
            ('o', 'o') => (Viseme::U, 2), ('e', 'e') | ('e', 'a') => (Viseme::I, 2), ('o', 'u') | ('o', 'w') => (Viseme::O, 2),
            ('a', _) => (Viseme::AA, 1), ('e', _) => (Viseme::E, 1), ('i', _) | ('y', _) => (Viseme::I, 1),
            ('o', _) => (Viseme::O, 1), ('u', _) => (Viseme::U, 1),
            ('p', _) | ('b', _) | ('m', _) => (Viseme::PP, 1), ('f', _) | ('v', _) => (Viseme::FF, 1),
            ('t', _) | ('d', _) | ('n', _) | ('l', _) => (Viseme::DD, 1),
            ('k', _) | ('g', _) | ('c', _) | ('q', _) | ('x', _) => (Viseme::KK, 1),
            ('s', _) | ('z', _) => (Viseme::SS, 1), ('j', _) => (Viseme::CH, 1), ('r', _) => (Viseme::RR, 1), ('w', _) => (Viseme::U, 1),
            ('.', _) | ('!', _) | ('?', _) => (Viseme::Sil, 1), (',', _) | (';', _) | (':', _) => (Viseme::Sil, 1),
            (' ', _) => (Viseme::Sil, 1), _ => { i += 1; continue; }
        };
        let d = match c { '.' | '!' | '?' => 0.28, ',' | ';' | ':' => 0.16, ' ' => 0.05, _ if is_vowel(v) => 0.12, _ if v == Viseme::PP => 0.10, _ => 0.07 };
        push(v, d, &mut t, &mut out);
        i += adv;
    }
    out
}

pub fn total_time(keys: &[Key]) -> f32 { keys.last().map_or(0.0, |k| k.t + k.dur) }

/// Cohen-Massaro style dominance blend: every segment pulls the mouth toward its target with an
/// exponentially decaying dominance; labials (PP/FF) are strong; PP then enforces a real lip closure.
pub fn mouth_at(keys: &[Key], t: f32) -> Controls {
    let mut acc = [0.0f32; 52]; let mut wsum = 0.0f32; let mut closure = 0.0f32;
    for k in keys {
        let c = k.t + k.dur * 0.5;
        let tau = (k.dur * if is_vowel(k.v) { 1.3 } else { 0.9 }).max(0.03);
        let strength = match k.v { Viseme::PP => 3.0, Viseme::FF => 2.2, Viseme::Sil => 0.35, _ if is_vowel(k.v) => 1.5, _ => 1.4 };
        let d = strength * (-((t - c).abs() / tau)).exp();
        if d < 1e-4 { continue; }
        let tgt = viseme_controls(k.v);
        for j in 0..52 { acc[j] += d * tgt.0[j]; }
        wsum += d;
        if k.v == Viseme::PP { { let a = (t - c).abs(); let ramp = (1.0 - (a - 0.02).max(0.0) / 0.045).clamp(0.0, 1.0); closure = closure.max(ramp * 0.95); } }
    }
    let mut out = Controls::default();
    if wsum > 0.0 { for j in 0..52 { out.0[j] = (acc[j] / wsum).clamp(0.0, 1.0); } }
    let i = NAMES.iter().position(|n| *n == "mouthClose").unwrap();
    out.0[i] = out.0[i].max(closure);
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Emotion { Neutral, Happy, Sad, Angry, Surprise, Fear, Disgust, Contempt }
impl Emotion {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_lowercase().as_str() { "neutral" => Self::Neutral, "happy" => Self::Happy, "sad" => Self::Sad, "angry" => Self::Angry,
            "surprise" | "surprised" => Self::Surprise, "fear" | "afraid" => Self::Fear, "disgust" => Self::Disgust, "contempt" => Self::Contempt, _ => return None })
    }
}
pub fn emotion_controls(e: Emotion) -> Controls {
    let mut c = Controls::default();
    match e {
        Emotion::Neutral => {}
        Emotion::Happy => { set2(&mut c, "mouthSmile", 0.8); set2(&mut c, "cheekSquint", 0.6); set2(&mut c, "eyeSquint", 0.3); }
        Emotion::Sad => { set(&mut c, "browInnerUp", 0.8); set2(&mut c, "mouthFrown", 0.6); set2(&mut c, "browDown", 0.15); set(&mut c, "mouthShrugLower", 0.3); }
        Emotion::Angry => { set2(&mut c, "browDown", 0.9); set2(&mut c, "eyeSquint", 0.4); set2(&mut c, "noseSneer", 0.4); set2(&mut c, "mouthPress", 0.5); set2(&mut c, "mouthFrown", 0.3); }
        Emotion::Surprise => { set(&mut c, "browInnerUp", 0.9); set2(&mut c, "browOuterUp", 0.9); set2(&mut c, "eyeWide", 0.8); set(&mut c, "jawOpen", 0.35); }
        Emotion::Fear => { set(&mut c, "browInnerUp", 0.9); set2(&mut c, "eyeWide", 0.7); set2(&mut c, "mouthStretch", 0.5); set2(&mut c, "browDown", 0.2); }
        Emotion::Disgust => { set2(&mut c, "noseSneer", 0.8); set(&mut c, "mouthShrugUpper", 0.5); set2(&mut c, "browDown", 0.5); set2(&mut c, "mouthUpperUp", 0.4); }
        Emotion::Contempt => { set(&mut c, "mouthSmileLeft", 0.5); set(&mut c, "mouthDimpleLeft", 0.5); set(&mut c, "browDownRight", 0.3); }
    }
    c
}
fn is_mouth(name: &str) -> bool { name.starts_with("mouth") || name.starts_with("jaw") || name == "tongueOut" || name == "cheekPuff" }

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; ((self.0 >> 40) as f32) / 16_777_216.0 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}

/// Blink weight at t: fast close, short hold, slower open.
fn blink_shape(dt: f32) -> f32 {
    if dt < 0.0 { 0.0 } else if dt < 0.07 { dt / 0.07 } else if dt < 0.10 { 1.0 } else if dt < 0.23 { 1.0 - (dt - 0.10) / 0.13 } else { 0.0 }
}

#[derive(Clone, Debug)]
pub struct Performance {
    pub keys: Vec<Key>,
    /// (time, emotion, intensity): linearly ramped from the previous key over 0.4 s.
    pub emotions: Vec<(f32, Emotion, f32)>,
    pub seed: u64,
    blinks: Vec<f32>,
    sacc: Vec<(f32, f32, f32)>, // time, yaw, pitch (radians)
}
impl Performance {
    pub fn new(keys: Vec<Key>, emotions: Vec<(f32, Emotion, f32)>, seed: u64, secs: f32) -> Self {
        let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15).wrapping_add(0xD1B54A32D192ED03) | 1); let (mut blinks, mut sacc) = (Vec::new(), vec![(0.0, 0.0, 0.0)]);
        let mut t = r.range(0.6, 1.4); while t < secs + 1.0 { blinks.push(t); t += r.range(2.0, 5.5); }
        let mut t = r.range(0.2, 0.8);
        while t < secs + 1.0 { sacc.push((t, r.range(-0.12, 0.12) + r.range(-0.12, 0.12), r.range(-0.08, 0.08))); t += r.range(0.3, 1.4); }
        Self { keys, emotions, seed, blinks, sacc }
    }
    pub fn speak(text: &str, emotion: Emotion, intensity: f32, seed: u64) -> Self {
        let keys = text_to_keys(text, 1.0); let secs = total_time(&keys);
        Self::new(keys, vec![(0.0, emotion, intensity)], seed, secs)
    }
    fn emotion_at(&self, t: f32) -> Controls {
        let mut cur = Controls::default(); let mut prev: Option<(Emotion, f32)> = None;
        for &(kt, e, w) in &self.emotions {
            if t >= kt {
                let a = ((t - kt) / 0.4).clamp(0.0, 1.0);
                let tgt = emotion_controls(e); let pc = prev.map(|(pe, pw)| (emotion_controls(pe), pw));
                for j in 0..52 { let from = pc.as_ref().map_or(0.0, |(c, pw)| c.0[j] * pw); cur.0[j] = from + (tgt.0[j] * w - from) * a; }
                prev = Some((e, w));
            }
        }
        cur
    }
    pub fn sample(&self, t: f32) -> Controls {
        let speech = mouth_at(&self.keys, t); let emo = self.emotion_at(t);
        let talking = (speech.get("jawOpen") + speech.get("mouthFunnel") + speech.get("mouthPucker") + speech.get("mouthClose")).clamp(0.0, 1.0);
        let mut out = Controls::default();
        for (j, n) in NAMES.iter().enumerate() {
            let e = if is_mouth(n) { emo.0[j] * (1.0 - 0.7 * talking) } else { emo.0[j] };
            out.0[j] = (speech.0[j] + e).clamp(0.0, 1.0);
        }
        // blinks (an emotion that already squints keeps its squint under the lid)
        let b = self.blinks.iter().map(|&bt| blink_shape(t - bt)).fold(0.0f32, f32::max);
        for n in ["eyeBlinkLeft", "eyeBlinkRight"] { let i = NAMES.iter().position(|x| *x == n).unwrap(); out.0[i] = out.0[i].max(b); }
        // saccades: hold the latest target, ease over 0.04 s
        let idx = self.sacc.iter().rposition(|s| s.0 <= t).unwrap_or(0);
        let (st, yaw1, pitch1) = self.sacc[idx]; let (yaw0, pitch0) = if idx > 0 { (self.sacc[idx - 1].1, self.sacc[idx - 1].2) } else { (0.0, 0.0) };
        let a = ((t - st) / 0.04).clamp(0.0, 1.0); let (yaw, pitch) = (yaw0 + (yaw1 - yaw0) * a, pitch0 + (pitch1 - pitch0) * a);
        let k = 1.0 / 0.44; // 25 degrees = full weight
        let mut put = |n: &str, w: f32| { let i = NAMES.iter().position(|x| *x == n).unwrap(); out.0[i] = out.0[i].max(w.clamp(0.0, 1.0)); };
        // yaw > 0: gaze toward the character's right -> left eye In, right eye Out
        put("eyeLookInLeft", yaw * k); put("eyeLookOutRight", yaw * k); put("eyeLookOutLeft", -yaw * k); put("eyeLookInRight", -yaw * k);
        put("eyeLookUpLeft", pitch * k); put("eyeLookUpRight", pitch * k); put("eyeLookDownLeft", -pitch * k); put("eyeLookDownRight", -pitch * k);
        out
    }
    pub fn bake(&self, fps: f32, secs: f32) -> Vec<Controls> { (0..((secs * fps).ceil() as usize + 1)).map(|f| self.sample(f as f32 / fps)).collect() }
}

#[derive(Serialize)]
pub struct Baked<'a> { pub fps: f32, pub channels: &'a [&'a str], pub frames: Vec<Vec<f32>>, pub visemes: &'a [Key] }
pub fn bake_json(p: &Performance, fps: f32) -> String {
    let secs = total_time(&p.keys) + 0.3; let frames = p.bake(fps, secs).into_iter().map(|c| c.0.to_vec()).collect();
    serde_json::to_string(&Baked { fps, channels: &NAMES, frames, visemes: &p.keys }).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ch(c: &Controls, n: &str) -> f32 { c.get(n) }
    #[test] fn labial_closes_lips_while_vowel_opens_jaw() {
        let k = text_to_keys("ma", 1.0);
        assert_eq!(k[0].v, Viseme::PP); assert_eq!(k[1].v, Viseme::AA);
        assert!(ch(&mouth_at(&k, k[0].t + k[0].dur * 0.5), "mouthClose") >= 0.8);
        let a = mouth_at(&k, k[1].t + k[1].dur * 0.5); assert!(ch(&a, "jawOpen") > 0.35 && ch(&a, "mouthClose") < 0.4);
    }
    #[test] fn digraphs_and_punctuation() {
        let k = text_to_keys("the ship.", 1.0);
        assert_eq!(k[0].v, Viseme::TH); assert!(k.iter().any(|x| x.v == Viseme::CH)); assert_eq!(k.last().unwrap().v, Viseme::Sil);
        assert!(k.windows(2).all(|w| (w[0].t + w[0].dur - w[1].t).abs() < 1e-5), "timeline must be gapless");
    }
    #[test] fn emotion_yields_mouth_to_speech_but_keeps_brows() {
        let p = Performance::speak("ah", Emotion::Happy, 1.0, 7);
        let t = p.keys[0].t + p.keys[0].dur * 0.5;
        let talk = p.sample(t); let still = Performance::new(vec![], vec![(0.0, Emotion::Happy, 1.0)], 7, 3.0).sample(2.0);
        assert!(ch(&talk, "mouthSmileLeft") < ch(&still, "mouthSmileLeft"), "smile must back off while talking");
        let sad = Performance::new(vec![], vec![(0.0, Emotion::Sad, 1.0)], 7, 3.0).sample(2.0);
        assert!(ch(&sad, "browInnerUp") > 0.7);
    }
    #[test] fn emotion_ramps_over_time() {
        let p = Performance::new(vec![], vec![(0.0, Emotion::Neutral, 0.0), (1.0, Emotion::Surprise, 1.0)], 3, 3.0);
        let (a, b, c) = (p.emotion_at(0.9), p.emotion_at(1.2), p.emotion_at(2.0));
        assert!(a.get("eyeWideLeft") < 0.01 && b.get("eyeWideLeft") > 0.2 && b.get("eyeWideLeft") < c.get("eyeWideLeft"));
    }
    #[test] fn blinks_happen_and_are_deterministic() {
        let p = Performance::new(vec![], vec![], 42, 20.0);
        let f = p.bake(60.0, 20.0);
        let n = f.windows(2).filter(|w| w[0].get("eyeBlinkLeft") < 0.5 && w[1].get("eyeBlinkLeft") >= 0.5).count();
        assert!((3..=10).contains(&n), "blinks in 20 s: {n}");
        assert_eq!(p.bake(30.0, 5.0), Performance::new(vec![], vec![], 42, 20.0).bake(30.0, 5.0));
        assert_ne!(p.bake(30.0, 5.0), Performance::new(vec![], vec![], 43, 20.0).bake(30.0, 5.0));
        assert!(f.iter().all(|c| c.get("eyeBlinkLeft") == c.get("eyeBlinkRight")), "blinks are symmetric");
    }
    #[test] fn saccades_move_both_eyes_conjugately() {
        let p = Performance::new(vec![], vec![], 9, 10.0);
        for c in p.bake(30.0, 10.0) {
            assert!((c.get("eyeLookInLeft") - c.get("eyeLookOutRight")).abs() < 1e-6);
            assert!(c.0.iter().all(|w| (0.0..=1.0).contains(w)));
        }
    }
    #[test] fn bake_json_roundtrips() {
        let p = Performance::speak("hello there", Emotion::Neutral, 0.0, 1);
        let v: serde_json::Value = serde_json::from_str(&bake_json(&p, 30.0)).unwrap();
        assert_eq!(v["channels"].as_array().unwrap().len(), 52);
        assert!(v["frames"].as_array().unwrap().iter().all(|f| f.as_array().unwrap().len() == 52));
    }
}
