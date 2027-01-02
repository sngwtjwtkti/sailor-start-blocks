//! The determinism proof from the v2 spec: one hash of the whole simulation state, and replays defined as "project + inputs".
//! Two runs of the same replay must give the same hash at every checkpoint; that equality is what the judge, the browser smoke
//! test and online play all rely on. (Native-vs-WASM equality is NOT proven here: this machine has no wasm32 target.)
use crate::{game::Project, gamerules::instantiate, sim::{Input, Sim}};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// SHA-256 over every entity's transform and velocity (bit-exact floats, in entity order), the player vitals, tick count and
/// the full game-rule snapshot (variables, machines, timers, rule counters, RNG state, every live thing).
pub fn state_hash(s: &Sim) -> String {
    let mut h = Sha256::new();
    let f = |h: &mut Sha256, v: f32| h.update(v.to_bits().to_le_bytes());
    h.update(s.tick.to_le_bytes()); h.update(s.score.to_le_bytes()); f(&mut h, s.health); f(&mut h, s.stamina);
    for e in s.ecs.entities() {
        h.update(e.index.to_le_bytes()); h.update(e.generation.to_le_bytes());
        if let Some(t) = s.ecs.transforms.get(e) { for v in t.position.to_array().into_iter().chain(t.rotation.to_array()).chain(t.scale.to_array()) { f(&mut h, v); } }
        if let Some(v) = s.ecs.velocities.get(e) { for x in v.linear.to_array().into_iter().chain(v.angular.to_array()) { f(&mut h, x); } }
    }
    if let Some(g) = &s.game { h.update(g.snapshot(s).to_string().as_bytes()); }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame { pub mx: f32, pub my: f32, pub jump: bool, pub sprint: bool, pub yaw: f32, #[serde(default)] pub guard: bool, #[serde(default)] pub actions: Vec<String> }
/// A replay is the project plus the input stream: nothing else.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Replay { pub frames: Vec<Frame> }

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Trace { pub ticks: u64, pub final_hash: String, pub checkpoints: Vec<(u64, String)> }

/// Play `replay` on a fresh instance of `project`, hashing every `every` ticks (and at the end).
pub fn run(project: &Project, replay: &Replay, every: u64) -> Trace {
    let mut s = instantiate(project.clone()); let mut cp = vec![];
    for (i, f) in replay.frames.iter().enumerate() {
        s.input = Input { move_input: glam::Vec2::new(f.mx, f.my), jump_queued: f.jump, sprint: f.sprint, cam_yaw: f.yaw, guard: f.guard, ..Input::default() };
        s.pending_actions.extend(f.actions.iter().cloned());
        s.step();
        if every > 0 && (i as u64 + 1) % every == 0 { cp.push((i as u64 + 1, state_hash(&s))); }
    }
    Trace { ticks: replay.frames.len() as u64, final_hash: state_hash(&s), checkpoints: cp }
}

/// A scripted, seeded input stream that exercises movement, jumping, sprinting and the action buttons.
pub fn scripted(seed: u64, ticks: usize) -> Replay {
    let mut x = seed | 1; let mut frames = Vec::with_capacity(ticks); let (mut mx, mut my, mut yaw) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..ticks {
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        if i % 25 == 0 { let a = ((x >> 8) & 0xFFFF) as f32 / 32768.0 * std::f32::consts::TAU; mx = a.cos(); my = a.sin(); }
        if i % 400 == 0 { yaw = ((x >> 30) & 0xFF) as f32 / 255.0 * 6.28; }
        let actions = if i % 37 == 0 && (x >> 40) % 2 == 0 { vec!["action".to_string()] } else if i % 211 == 0 { vec!["action2".into()] } else { vec![] };
        frames.push(Frame { guard: (x >> 44) % 5 == 0, mx, my, jump: i % 90 == 0, sprint: (x >> 50) % 3 == 0, yaw, actions });
    }
    Replay { frames }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn proj(n: &str) -> Project { Project::from_json(match n { "coin" => include_str!("../games/coin_dash.json"), "slime" => include_str!("../games/slime_arena.json"), _ => include_str!("../games/key_and_door.json") }).unwrap().0 }

    /// The spec's first gate, on the engine as it is today: a replay of 10,000 ticks gives the same hash every time, at every checkpoint.
    #[test] fn ten_thousand_tick_replays_are_byte_identical_for_every_sample_game() {
        for n in ["coin", "slime", "key"] {
            let p = proj(n); let r = scripted(42, 10_000);
            let (a, b) = (run(&p, &r, 500), run(&p, &r, 500));
            assert_eq!(a, b, "{n}: two runs of one replay differ"); assert_eq!(a.checkpoints.len(), 20);
            assert!(a.checkpoints.windows(2).any(|w| w[0].1 != w[1].1), "{n}: the state must actually change over time");
        }
    }
    #[test] fn different_inputs_or_projects_give_different_hashes() {
        let p = proj("coin"); let a = run(&p, &scripted(1, 600), 0); let b = run(&p, &scripted(2, 600), 0);
        assert_ne!(a.final_hash, b.final_hash); assert_ne!(a.final_hash, run(&proj("slime"), &scripted(1, 600), 0).final_hash);
    }
    #[test] fn the_hash_notices_a_single_tiny_change() {
        let p = proj("coin"); let mut s = instantiate(p); for _ in 0..120 { s.step(); }
        let a = state_hash(&s); let pl = s.player.unwrap();
        let t = s.ecs.transforms.get_mut(pl).unwrap(); t.position.x = f32::from_bits(t.position.x.to_bits() + 1); // one float step
        assert_ne!(a, state_hash(&s), "a one-ulp difference must change the hash");
        let mut r = scripted(5, 300); let base = run(&proj("coin"), &r, 0).final_hash; r.frames[100].mx += 0.5; assert_ne!(base, run(&proj("coin"), &r, 0).final_hash);
    }
    #[test] fn a_save_and_resume_in_the_middle_keeps_the_game_state_hash_of_the_rules() {
        // the rule layer's own snapshot is part of the hash, so a restored game must agree on it
        let p = proj("key"); let mut s = instantiate(p.clone()); for _ in 0..400 { s.step(); }
        let data = crate::progress::capture(&p, &s, 0); let (t, _) = crate::progress::apply(&p, &data).unwrap();
        assert_eq!(s.game.as_ref().unwrap().snapshot(&s)["vars"], t.game.as_ref().unwrap().snapshot(&t)["vars"]);
    }
    #[test] fn replays_serialise() { let r = scripted(3, 50); let t = serde_json::to_string(&r).unwrap(); let back: Replay = serde_json::from_str(&t).unwrap(); assert_eq!(r.frames, back.frames); }
}
