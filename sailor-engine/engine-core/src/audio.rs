//! Event-driven audio: gameplay events become synthesized PCM cues mixed into a sink.
//! No device is required — headless/CI runs use the silent sink, and `--audio-out` captures a WAV.
use crate::ai::GameEvent;

pub const SAMPLE_RATE: u32 = 44_100;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Cue { Coin, Zone, Alert, Caught, Jump, Footstep }

pub fn cue_for(e: &GameEvent) -> Cue {
    match e {
        GameEvent::PickedUp { .. } => Cue::Coin, GameEvent::ZoneEntered => Cue::Zone, GameEvent::GuardAlert => Cue::Alert,
        GameEvent::Caught => Cue::Caught, GameEvent::Jumped => Cue::Jump, GameEvent::Footstep => Cue::Footstep, GameEvent::Dashed => Cue::Jump, GameEvent::Impact { .. } => Cue::Footstep, GameEvent::Blast { .. } | GameEvent::Shot { .. } | GameEvent::Clash { .. } | GameEvent::Struck { .. } => Cue::Caught, GameEvent::Splash { .. } => Cue::Footstep,
    }
}

/// Deterministic noise so footsteps sound identical on every run.
fn hash_noise(i: u32) -> f32 {
    let mut h = i.wrapping_mul(2654435761) ^ 0x9E37_79B9; h ^= h >> 15; h = h.wrapping_mul(2246822519); h ^= h >> 13;
    (h & 0xFFFF) as f32 / 32768.0 - 1.0
}

/// Synthesize one cue as mono f32 PCM in [-1, 1].
pub fn synth(cue: Cue) -> Vec<f32> {
    let (secs, gain) = match cue { Cue::Coin => (0.22, 0.5), Cue::Zone => (0.45, 0.4), Cue::Alert => (0.35, 0.45),
        Cue::Caught => (0.5, 0.55), Cue::Jump => (0.18, 0.35), Cue::Footstep => (0.07, 0.25) };
    let n = (secs * SAMPLE_RATE as f32) as u32;
    let tau = std::f32::consts::TAU;
    let mut phase = 0.0f32;
    (0..n).map(|i| {
        let t = i as f32 / SAMPLE_RATE as f32; let k = t / secs;
        let attack = (t / 0.005).min(1.0);
        let (freq, env, wave): (f32, f32, fn(f32) -> f32) = match cue {
            // Two-note chime (B5 → E6).
            Cue::Coin => (if k < 0.35 { 987.8 } else { 1318.5 }, (1.0 - k).powi(2), f32::sin),
            // Rising arpeggio.
            Cue::Zone => ([523.3, 659.3, 784.0][((k * 3.0) as usize).min(2)], 1.0 - k, f32::sin),
            // Two-tone siren blip, square-ish.
            Cue::Alert => (if (k * 4.0) as u32 % 2 == 0 { 880.0 } else { 660.0 }, 1.0 - k * 0.6, |p: f32| p.sin().signum() * 0.6),
            // Falling buzz.
            Cue::Caught => (220.0 - 130.0 * k, (1.0 - k).powf(0.7), |p: f32| (p % std::f32::consts::TAU) / std::f32::consts::PI - 1.0),
            // Upward sweep.
            Cue::Jump => (300.0 + 500.0 * k, 1.0 - k, f32::sin),
            Cue::Footstep => (0.0, (1.0 - k).powi(3), f32::sin),
        };
        phase += tau * freq / SAMPLE_RATE as f32;
        let s = if cue == Cue::Footstep { hash_noise(i) * 0.7 + (tau * 90.0 * t).sin() * 0.3 } else { wave(phase) };
        (s * env * attack * gain).clamp(-1.0, 1.0)
    }).collect()
}

/// Where mixed audio goes. Real devices plug in here; the engine never requires one.
pub trait Sink { fn write(&mut self, samples: &[f32]); }
/// Silent sink for headless/CI and machines without an audio device.
pub struct NullSink;
impl Sink for NullSink { fn write(&mut self, _: &[f32]) {} }
/// Captures everything for WAV export and tests.
#[derive(Default)]
pub struct CaptureSink { pub samples: Vec<f32> }
impl Sink for CaptureSink { fn write(&mut self, s: &[f32]) { self.samples.extend_from_slice(s); } }

struct Voice { pcm: std::rc::Rc<Vec<f32>>, pos: usize }

pub struct Mixer<S: Sink> {
    pub sink: S, voices: Vec<Voice>, cursor: usize, cache: std::collections::HashMap<Cue, std::rc::Rc<Vec<f32>>>,
    pub max_voices: usize, pub played: Vec<Cue>, carry: f64,
}
impl<S: Sink> Mixer<S> {
    pub fn new(sink: S) -> Self {
        Self { sink, voices: vec![], cursor: 0, cache: Default::default(), max_voices: 16, played: vec![], carry: 0.0 }
    }
    /// Start cues for events appended since the last call (the event log is append-only).
    pub fn consume(&mut self, events: &[GameEvent]) {
        let start = self.cursor.min(events.len()); self.cursor = events.len(); self.cues(&events[start..]);
    }
    /// Plays every event in `events` (pass one tick's `Sim::new_events`).
    pub fn cues(&mut self, events: &[GameEvent]) {
        for e in events {
            let cue = cue_for(e);
            let pcm = self.cache.entry(cue).or_insert_with(|| std::rc::Rc::new(synth(cue))).clone();
            if self.voices.len() >= self.max_voices { self.voices.remove(0); } // steal the oldest voice
            self.voices.push(Voice { pcm, pos: 0 }); self.played.push(cue);
        }
    }
    /// Mix `seconds` of audio into the sink (fractional samples carry over so 60 steps = exactly 1 s).
    pub fn render(&mut self, seconds: f64) {
        self.carry += seconds * SAMPLE_RATE as f64;
        let n = self.carry.floor() as usize; self.carry -= n as f64;
        let mut out = vec![0.0f32; n];
        for v in &mut self.voices {
            for (o, s) in out.iter_mut().zip(&v.pcm[v.pos.min(v.pcm.len())..]) { *o += s; }
            v.pos += n;
        }
        self.voices.retain(|v| v.pos < v.pcm.len());
        // Soft clip so overlapping cues never exceed full scale.
        for o in &mut out { *o = o.tanh(); }
        self.sink.write(&out);
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn active_voices(&self) -> usize { self.voices.len() }
}

/// Encode mono f32 PCM as a 16-bit WAV file.
pub fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32; let mut b = Vec::with_capacity(44 + data as usize);
    b.extend(b"RIFF"); b.extend((36 + data).to_le_bytes()); b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(1u16.to_le_bytes());
    b.extend(SAMPLE_RATE.to_le_bytes()); b.extend((SAMPLE_RATE * 2).to_le_bytes()); b.extend(2u16.to_le_bytes()); b.extend(16u16.to_le_bytes());
    b.extend(b"data"); b.extend(data.to_le_bytes());
    for s in samples { b.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_cue_is_finite_bounded_audible_and_deterministic() {
        for c in [Cue::Coin, Cue::Zone, Cue::Alert, Cue::Caught, Cue::Jump, Cue::Footstep] {
            let a = synth(c);
            assert!(!a.is_empty() && a.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(a.iter().map(|s| s * s).sum::<f32>() / a.len() as f32 > 1e-4, "{c:?} audible");
            assert_eq!(a, synth(c));
        }
        assert_ne!(synth(Cue::Coin), synth(Cue::Jump));
    }
    #[test]
    fn mixer_plays_new_events_once_and_voices_expire() {
        let mut m = Mixer::new(CaptureSink::default());
        let mut log = vec![GameEvent::PickedUp { value: 10 }, GameEvent::Jumped];
        m.consume(&log); m.consume(&log);
        assert_eq!(m.played, vec![Cue::Coin, Cue::Jump]);
        log.push(GameEvent::GuardAlert); m.consume(&log);
        assert_eq!(m.played.len(), 3);
        for _ in 0..60 { m.render(1.0 / 60.0); }
        assert_eq!(m.sink.samples.len(), SAMPLE_RATE as usize, "60 steps = exactly one second");
        assert_eq!(m.active_voices(), 0);
        assert!(m.sink.samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(m.sink.samples[..2000].iter().any(|s| s.abs() > 0.05));
    }
    #[test]
    fn null_sink_runs_without_a_device_and_voices_are_capped() {
        let mut m = Mixer::new(NullSink);
        m.consume(&vec![GameEvent::Footstep; 100]);
        assert_eq!(m.active_voices(), 16);
        m.render(1.0);
        assert_eq!(m.active_voices(), 0);
    }
    #[test]
    fn wav_header_is_valid() {
        let b = wav_bytes(&[0.0, 1.0, -1.0]);
        assert_eq!(&b[..4], b"RIFF"); assert_eq!(&b[8..12], b"WAVE"); assert_eq!(b.len(), 44 + 6);
        assert_eq!(i16::from_le_bytes([b[46], b[47]]), 32767);
    }
}
