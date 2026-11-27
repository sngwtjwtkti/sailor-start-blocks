//! ActionSpec compiler: free text ("anticipation → takeoff → flight cycle → landing impact",
//! "walk forward for 3s, turn left, then stop, sad") becomes an ordered list of intent phases
//! plus style/emotion tags. Phases are morphology-neutral; the synthesizer adapts them to the rig.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gait { Walk, Trot, Run, Gallop }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PhaseKind {
    Idle,
    /// Ground locomotion; `turn` is the total heading change over the phase (radians, + = left).
    Locomote { gait: Gait, turn: f32 },
    Anticipate,
    Takeoff,
    /// Ballistic flight: duration is derived from the launch velocity, never chosen.
    Flight,
    Land,
    Recover,
    /// Powered (winged) flight cycle at cruise altitude.
    Fly,
    /// Powered descent back to the ground.
    FlyLand,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Phase { pub kind: PhaseKind, pub duration: f32, pub label: String }

/// Style axes in [-1, 1] (0 = neutral). Tags are kept verbatim.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Style { pub energy: f32, pub weight: f32, pub stealth: f32, pub mood: f32, pub tags: Vec<String> }

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Obstacle { pub x: f32, pub z: f32, pub radius: f32 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionSpec { pub text: String, pub phases: Vec<Phase>, pub style: Style, pub obstacles: Vec<Obstacle>, pub unknown: Vec<String> }

fn dur_in(tok: &str) -> Option<f32> {
    let w: Vec<&str> = tok.split_whitespace().collect();
    for (i, x) in w.iter().enumerate() {
        let t = x.trim_end_matches(|c: char| c == 's' || c == ',');
        if let Ok(v) = t.parse::<f32>() {
            let unit_next = w.get(i + 1).map_or(false, |u| u.starts_with("sec") || *u == "s");
            if x.ends_with('s') || unit_next { return Some(v.clamp(0.1, 60.0)); }
        }
    }
    None
}

const STYLE: [(&str, f32, f32, f32, f32); 14] = [
    ("energetic", 0.8, -0.2, 0.0, 0.4), ("excited", 0.7, -0.2, 0.0, 0.6), ("happy", 0.5, -0.2, 0.0, 0.8),
    ("heavy", -0.3, 0.9, 0.0, 0.0), ("tired", -0.7, 0.4, 0.0, -0.4), ("sad", -0.5, 0.3, 0.0, -0.9),
    ("sneaky", -0.2, -0.2, 0.9, 0.0), ("stealthy", -0.2, -0.2, 1.0, 0.0), ("angry", 0.6, 0.4, 0.0, -0.6),
    ("confident", 0.4, 0.1, 0.0, 0.6), ("light", 0.3, -0.8, 0.0, 0.2), ("cautious", -0.3, 0.0, 0.6, -0.2),
    ("proud", 0.3, 0.2, 0.0, 0.7), ("scared", 0.4, -0.3, 0.6, -0.8),
];

/// Compiles intent text into phases. Unknown words are reported, never silently guessed.
pub fn compile(text: &str) -> ActionSpec {
    let low = text.to_lowercase();
    let mut style = Style::default();
    for (w, e, h, s, m) in STYLE { if low.contains(w) { style.energy += e; style.weight += h; style.stealth += s; style.mood += m; style.tags.push(w.into()); } }
    style.energy = style.energy.clamp(-1.0, 1.0); style.weight = style.weight.clamp(-1.0, 1.0); style.stealth = style.stealth.clamp(0.0, 1.0); style.mood = style.mood.clamp(-1.0, 1.0);
    let mut obstacles = vec![];
    if low.contains("rock") || low.contains("obstacle") || low.contains("around a") || low.contains("past a") { obstacles.push(Obstacle { x: 0.12, z: -2.2, radius: 0.35 }); }
    let norm = low.replace("→", ",").replace("->", ",").replace(" then ", ",").replace(';', ",").replace(" and ", ",");
    let mut phases = vec![]; let mut unknown = vec![];
    let ph = |k: PhaseKind, d: f32, l: &str| Phase { kind: k, duration: d, label: l.into() };
    for raw in norm.split(',') {
        let t = raw.trim(); if t.is_empty() { continue; }
        let d = dur_in(t);
        let turn = if t.contains("turn") { let a = if t.contains("around") { std::f32::consts::PI } else { std::f32::consts::FRAC_PI_2 }; if t.contains("right") { -a } else { a } } else { 0.0 };
        let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
        if has(&["jump", "leap", "hop"]) && !has(&["anticipat", "takeoff", "take off"]) {
            phases.push(ph(PhaseKind::Anticipate, 0.35, "anticipation")); phases.push(ph(PhaseKind::Takeoff, 0.14, "takeoff"));
            phases.push(ph(PhaseKind::Flight, 0.0, "flight")); phases.push(ph(PhaseKind::Land, 0.2, "landing impact")); phases.push(ph(PhaseKind::Recover, 0.4, "recover"));
        } else if has(&["anticipat", "crouch", "wind up", "wind-up"]) { phases.push(ph(PhaseKind::Anticipate, d.unwrap_or(0.35), t));
        } else if has(&["takeoff", "take off", "take-off", "launch"]) { phases.push(ph(PhaseKind::Takeoff, d.unwrap_or(0.14), t));
        } else if has(&["flight cycle", "fly", "flap", "soar", "glide"]) { phases.push(ph(PhaseKind::Fly, d.unwrap_or(2.0), t));
        } else if has(&["flight", "airborne"]) { phases.push(ph(PhaseKind::Flight, 0.0, t));
        } else if has(&["land", "impact", "touch down", "touchdown"]) { phases.push(ph(PhaseKind::Land, d.unwrap_or(0.2), t));
        } else if has(&["recover", "settle"]) { phases.push(ph(PhaseKind::Recover, d.unwrap_or(0.4), t));
        } else if has(&["gallop"]) { phases.push(ph(PhaseKind::Locomote { gait: Gait::Gallop, turn }, d.unwrap_or(2.0), t));
        } else if has(&["run", "sprint", "dash", "jog"]) { phases.push(ph(PhaseKind::Locomote { gait: Gait::Run, turn }, d.unwrap_or(2.0), t));
        } else if has(&["trot"]) { phases.push(ph(PhaseKind::Locomote { gait: Gait::Trot, turn }, d.unwrap_or(2.0), t));
        } else if has(&["walk", "stroll", "march", "sneak", "slither", "crawl", "move", "step", "turn", "patrol"]) {
            phases.push(ph(PhaseKind::Locomote { gait: Gait::Walk, turn }, d.unwrap_or(if turn != 0.0 { 1.6 } else { 2.0 }), t));
        } else if has(&["idle", "stand", "stop", "breath", "wait", "rest", "pause", "halt"]) { phases.push(ph(PhaseKind::Idle, d.unwrap_or(1.2), t));
        } else if STYLE.iter().any(|s| t == s.0) || has(&["past a rock", "obstacle"]) { continue;
        } else { unknown.push(t.to_string()); }
    }
    // A powered landing follows a flight cycle.
    for i in 1..phases.len() { if phases[i].kind == PhaseKind::Land && phases[i - 1].kind == PhaseKind::Fly { phases[i].kind = PhaseKind::FlyLand; phases[i].duration = phases[i].duration.max(0.9); } }
    if phases.is_empty() { phases.push(ph(PhaseKind::Idle, 1.5, "idle")); }
    // Every action starts and ends grounded and settled.
    if phases[0].kind != PhaseKind::Idle { phases.insert(0, ph(PhaseKind::Idle, 0.3, "settle in")); }
    if !matches!(phases.last().unwrap().kind, PhaseKind::Idle) { phases.push(ph(PhaseKind::Idle, 0.6, "settle out")); }
    ActionSpec { text: text.into(), phases, style, obstacles, unknown }
}
