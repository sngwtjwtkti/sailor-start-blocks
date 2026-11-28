//! `CharacterSpecCompiler`: prompt text → typed morphology spec + route choice.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Archetype { StylizedHumanoid, RealisticHuman, Quadruped, WingedCreature, RobotMech, Serpentine }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface { Organic, HardSurface }

/// A: direct text-to-3D model, B: multiview turnaround reconstruction,
/// C: hybrid organic composer, D: parametric hard-surface assembler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RouteId { A, B, C, D }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterSpec {
    pub prompt: String,
    pub asset_id: String,
    pub archetype: Archetype,
    pub surface: Surface,
    /// Overall height in metres (standing height, or body length for serpents).
    pub height_m: f32,
    pub legs: u8,
    pub arms: u8,
    pub wings: u8,
    pub tail_segments: u8,
    /// Axial body segments (spine pieces; long for serpents).
    pub body_segments: u8,
    pub head: bool,
    /// 0 = realistic proportions, 1 = strongly stylized (big head, slim limbs).
    pub stylization: f32,
    /// 0 = slender, 1 = heavy.
    pub bulk: f32,
    pub seed: u64,
    /// Preferred route first, then fallbacks.
    pub routes: Vec<RouteId>,
    pub notes: Vec<String>,
}

const NUMBERS: [(&str, u8); 12] = [("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("nine", 9), ("ten", 10), ("twelve", 12), ("single", 1)];

fn words(p: &str) -> Vec<String> {
    p.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == '.')).filter(|w| !w.is_empty()).map(|w| w.trim_end_matches('.').to_string()).collect()
}

fn has(w: &[String], keys: &[&str]) -> usize { keys.iter().filter(|k| w.iter().any(|x| x == *k || x.strip_suffix('s') == Some(**k))).count() }

/// "six legs", "4 arms", "2 wings" → count for a noun.
fn count_of(w: &[String], noun: &[&str]) -> Option<u8> {
    for i in 1..w.len() {
        let n = w[i].trim_end_matches('s');
        if noun.iter().any(|k| *k == n || *k == w[i]) {
            let prev = &w[i - 1];
            if let Ok(v) = prev.parse::<u8>() { return Some(v); }
            if let Some((_, v)) = NUMBERS.iter().find(|(s, _)| s == prev) { return Some(*v); }
            if prev == "no" || prev == "without" { return Some(0); }
            let prev2 = if i >= 2 { w[i - 2].as_str() } else { "" };
            if prev2 == "no" || prev2 == "without" { return Some(0); }
        }
    }
    None
}

/// Tentacle count. Unlike limbs, tentacles are usually described with adjectives between the number
/// and the noun ("two long flexible tentacles"), so the number is searched up to three words back.
/// A bare plural without a number means a pair; an octopus defaults to eight.
fn tentacle_count(w: &[String]) -> Option<u8> {
    for i in 0..w.len() {
        if w[i].trim_end_matches('s') != "tentacle" { continue; }
        for back in 1..=3usize {
            if i < back { break; }
            let prev = &w[i - back];
            if let Ok(v) = prev.parse::<u8>() { return Some(v); }
            if let Some((_, v)) = NUMBERS.iter().find(|(s, _)| s == prev) { return Some(*v); }
            if prev == "no" || prev == "without" { return Some(0); }
        }
        return Some(if w.iter().any(|x| x == "octopus") { 8 } else { 2 });
    }
    None
}

fn height_of(w: &[String]) -> Option<f32> {
    for (i, x) in w.iter().enumerate() {
        for (suf, mul) in [("cm", 0.01f32), ("m", 1.0), ("ft", 0.3048)] {
            if let Some(num) = x.strip_suffix(suf) { if let Ok(v) = num.parse::<f32>() { if v > 0.0 { return Some(v * mul); } } }
            if x == suf && i > 0 { if let Ok(v) = w[i - 1].parse::<f32>() { if v > 0.0 { return Some(v * mul); } } }
        }
    }
    None
}

fn fnv(s: &str) -> u64 { s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) }

/// Compiles free text into a spec. Unknown words never fail: every prompt yields
/// a valid, morphology-neutral spec, with the reasoning recorded in `notes`.
pub fn compile(prompt: &str) -> CharacterSpec {
    let w = words(prompt);
    let mech = has(&w, &["robot", "mech", "android", "cyborg", "droid", "machine", "golem", "metal", "armored", "armoured", "tank", "drone"]);
    let serp = has(&w, &["snake", "serpent", "worm", "eel", "naga", "wyrm", "centipede", "leviathan", "tentacle"]);
    let wing = has(&w, &["dragon", "griffin", "gryphon", "bird", "eagle", "bat", "wyvern", "phoenix", "wing", "angel", "pegasus", "owl", "hawk"]);
    let quad = has(&w, &["horse", "cat", "dog", "wolf", "lion", "tiger", "fox", "bear", "deer", "cow", "quadruped", "feline", "canine", "beast", "pony", "unicorn", "elephant", "spider"]);
    let real = has(&w, &["realistic", "photoreal", "photorealistic", "lifelike", "realism", "adult", "soldier", "athlete"]);
    let styl = has(&w, &["stylized", "stylised", "cartoon", "cute", "chibi", "pixar", "animated", "toon", "girl", "boy", "kid", "child"]);
    let mut notes = vec![];
    let archetype = if mech > 0 && mech >= serp.max(quad) { Archetype::RobotMech }
        else if serp > 0 && serp >= wing.max(quad) { Archetype::Serpentine }
        else if wing > 0 && wing >= quad { Archetype::WingedCreature }
        else if quad > 0 { Archetype::Quadruped }
        else if real > styl { Archetype::RealisticHuman }
        else { Archetype::StylizedHumanoid };
    notes.push(format!("archetype {:?} (mech {mech}, serpent {serp}, wing {wing}, quadruped {quad}, realistic {real}, stylized {styl})", archetype));
    let (mut legs, mut arms, mut wings, mut tail, mut segs, mut h) = match archetype {
        Archetype::StylizedHumanoid => (2, 2, 0, 0, 3, 1.45),
        Archetype::RealisticHuman => (2, 2, 0, 0, 3, 1.75),
        Archetype::Quadruped => (4, 0, 0, 4, 3, 1.6),
        Archetype::WingedCreature => (4, 0, 2, 6, 3, 2.2),
        Archetype::RobotMech => (2, 2, 0, 0, 3, 2.4),
        Archetype::Serpentine => (0, 0, 0, 0, 14, 4.0),
    };
    if archetype == Archetype::WingedCreature && has(&w, &["bird", "eagle", "owl", "hawk", "phoenix", "angel"]) > 0 { legs = 2; tail = 2; h = 1.0; }
    if archetype == Archetype::Quadruped && has(&w, &["cat", "feline", "fox", "dog"]) > 0 { h = 0.6; }
    if has(&w, &["spider"]) > 0 { legs = 8; tail = 0; }
    if let Some(n) = count_of(&w, &["leg"]) { legs = n.min(12); notes.push(format!("legs {n} from prompt")); }
    if let Some(n) = count_of(&w, &["arm"]) { arms = n.min(8); notes.push(format!("arms {n} from prompt")); }
    if let Some(n) = tentacle_count(&w) {
        arms = n.min(8);
        notes.push(format!("{n} flexible tentacles mapped to articulated appendage chains"));
    }
    if let Some(n) = count_of(&w, &["wing"]) { wings = n.min(6); notes.push(format!("wings {n} from prompt")); }
    if let Some(n) = count_of(&w, &["tail"]) { tail = if n == 0 { 0 } else { tail.max(4) }; }
    if has(&w, &["tail", "tailed"]) > 0 && tail == 0 && count_of(&w, &["tail"]) != Some(0) { tail = 4; }
    if has(&w, &["wing", "winged"]) > 0 && wings == 0 && count_of(&w, &["wing"]) != Some(0) { wings = 2; }
    if legs % 2 == 1 { legs += 1; notes.push("odd leg count rounded up to keep left/right pairs".into()); }
    if arms % 2 == 1 { arms += 1; }
    if wings % 2 == 1 { wings += 1; }
    if archetype == Archetype::Serpentine { segs = segs.max(8); }
    if has(&w, &["giant", "huge", "colossal", "titan"]) > 0 { h *= 2.5; }
    if has(&w, &["tiny", "small", "little", "mini"]) > 0 { h *= 0.5; }
    if let Some(v) = height_of(&w) { h = v; notes.push(format!("height {v} m from prompt")); }
    let stylization = match archetype { Archetype::StylizedHumanoid => 0.8, Archetype::RealisticHuman => 0.0, _ => if styl > 0 { 0.7 } else { 0.25 } };
    let bulk = if has(&w, &["heavy", "bulky", "muscular", "fat", "chunky", "strong", "tank"]) > 0 { 0.85 } else if has(&w, &["slim", "slender", "thin", "skinny", "lean"]) > 0 { 0.2 } else { 0.5 };
    let surface = if archetype == Archetype::RobotMech { Surface::HardSurface } else { Surface::Organic };
    let routes = match surface { Surface::HardSurface => vec![RouteId::A, RouteId::D], Surface::Organic => vec![RouteId::A, RouteId::C, RouteId::B] };
    let seed = fnv(prompt);
    let asset_id = format!("asset.{:?}.{:012x}", archetype, seed & 0xffff_ffff_ffff).to_lowercase();
    CharacterSpec { prompt: prompt.into(), asset_id, archetype, surface, height_m: h.clamp(0.05, 200.0), legs, arms, wings, tail_segments: tail, body_segments: segs, head: count_of(&w, &["head"]) != Some(0), stylization, bulk, seed, routes, notes }
}
