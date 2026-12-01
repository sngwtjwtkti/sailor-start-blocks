//! Deterministic headless bot: plays the demo (coins → zone), checking world invariants every fixed step.
use crate::{ai::{AiState, GameEvent}, sim::{Sim, MAX_HEALTH, MAX_STAMINA}};
use glam::{Vec2, Vec3};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub struct BotReport {
    pub steps: u32, pub score: u32, pub coins: u32, pub zone_entered: bool, pub guard_states: BTreeSet<String>,
    pub jumps: u32, pub footsteps: u32, pub max_entities: usize, pub violations: Vec<String>,
    /// HUD objective text each time it changed, in order, as reached by walking (no teleports).
    pub objectives: Vec<String>,
    /// Bit-exact fingerprint of the final world, for replay determinism.
    pub fingerprint: u64,
}

pub fn fingerprint(s: &Sim) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut eat = |x: u32| { h ^= x as u64; h = h.wrapping_mul(0x100000001b3); };
    for e in s.ecs.entities() {
        if let Some(t) = s.ecs.transforms.get(e) { for f in t.position.to_array() { eat(f.to_bits()); } for f in t.rotation.to_array() { eat(f.to_bits()); } }
    }
    eat(s.score); eat(s.health.to_bits()); eat(s.stamina.to_bits()); eat(s.events.len() as u32);
    h
}

/// Check invariants; returns human-readable violations (empty = healthy).
pub fn invariants(s: &Sim, start_entities: usize, last_score: u32) -> Vec<String> {
    let mut v = vec![];
    for e in s.ecs.entities() {
        if let Some(t) = s.ecs.transforms.get(e) { if !(t.position.is_finite() && t.rotation.is_finite()) { v.push(format!("non-finite transform {e:?}")); } }
        if let Some(vel) = s.ecs.velocities.get(e) { if !vel.linear.is_finite() || vel.linear.length() > 200.0 { v.push(format!("runaway velocity {e:?}")); } }
    }
    if s.draw_list().iter().any(|d| !d.model.is_finite() || d.skin.iter().any(|m| !m.is_finite())) { v.push("non-finite draw matrix".into()); }
    let n = s.ecs.entities().count();
    if n > start_entities { v.push(format!("entity count grew {start_entities} -> {n}")); }
    if s.score < last_score || s.score % 10 != 0 { v.push(format!("invalid score {last_score} -> {}", s.score)); }
    if !(0.0..=MAX_HEALTH).contains(&s.health) || !(0.0..=MAX_STAMINA).contains(&s.stamina) { v.push("vitals out of range".into()); }
    if s.player_pos().y < -5.0 { v.push("player fell out of the world".into()); }
    if s.trauma.value() > s.tuning.max_trauma + 1e-6 { v.push("camera trauma above cap".into()); }
    if s.shake_offset().abs().max_element() > s.tuning.max_shake + 1e-6 { v.push("camera shake above cap".into()); }
    v
}

/// Drive the player: nearest coin first, then the trigger zone; hop when blocked.
pub fn run(max_steps: u32) -> BotReport { run_recorded(max_steps).0 }

/// Same as `run`, also returning the exact input trace so it can be replayed.
pub fn run_recorded(max_steps: u32) -> (BotReport, crate::replay::Recording) {
    let mut rec = crate::replay::Recording::default();
    let mut s = Sim::demo();
    let start = s.ecs.entities().count();
    let mut r = BotReport { steps: 0, score: 0, coins: 0, zone_entered: false, guard_states: BTreeSet::new(), jumps: 0, footsteps: 0,
        max_entities: start, violations: vec![], objectives: vec![crate::hud::HudState::from_sim(&s).objective], fingerprint: 0 };
    let zone = s.ecs.entities().find(|&e| s.triggers.get(e).is_some()).and_then(|e| s.ecs.transforms.get(e)).map(|t| t.position).unwrap_or(Vec3::ZERO);
    let mut last = s.player_pos(); let mut stuck = 0u32;
    for step in 0..max_steps {
        let p = s.player_pos();
        let target = s.ecs.entities().filter(|&e| s.pickups.get(e).is_some()).filter_map(|e| s.ecs.transforms.get(e).map(|t| t.position))
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p))).unwrap_or(zone);
        let d = Vec2::new(target.x - p.x, target.z - p.z);
        s.input.cam_yaw = 0.0; // forward = -Z, right = +X
        s.input.move_input = if d.length() > 0.3 { Vec2::new(d.x, -d.y).normalize() } else { Vec2::ZERO };
        s.input.sprint = s.stamina > 30.0;
        if Vec2::new(p.x - last.x, p.z - last.z).length() < 0.01 && d.length() > 0.5 { stuck += 1; } else { stuck = 0; }
        if stuck > 10 { s.input.jump_queued = true; stuck = 0; }
        last = p;
        let score = s.score;
        rec.frames.push(crate::replay::InputFrame::capture(&s.input));
        s.step();
        r.steps = step + 1;
        for g in s.ecs.entities().filter_map(|e| s.brains.get(e)) { r.guard_states.insert(format!("{:?}", g.state)); }
        r.max_entities = r.max_entities.max(s.ecs.entities().count());
        r.violations.extend(invariants(&s, start, score).into_iter().map(|v| format!("step {step}: {v}")));
        r.zone_entered |= s.events.contains(&GameEvent::ZoneEntered);
        let obj = crate::hud::HudState::from_sim(&s).objective;
        if r.objectives.last() != Some(&obj) { r.objectives.push(obj); }
        if r.zone_entered && !s.ecs.entities().any(|e| s.pickups.get(e).is_some()) { break; }
    }
    r.score = s.score;
    r.coins = s.events.iter().filter(|e| matches!(e, GameEvent::PickedUp { .. })).count() as u32;
    r.jumps = s.events.iter().filter(|e| **e == GameEvent::Jumped).count() as u32;
    r.footsteps = s.events.iter().filter(|e| **e == GameEvent::Footstep).count() as u32;
    r.fingerprint = fingerprint(&s);
    let _ = AiState::Idle;
    (r, rec)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bot_clears_the_demo_with_zero_invariant_violations() {
        let r = run(3600);
        assert!(r.violations.is_empty(), "{:?}", &r.violations[..r.violations.len().min(5)]);
        assert_eq!((r.coins, r.score), (4, 40), "all coins collected: {r:?}");
        assert!(r.zone_entered, "zone fired: {r:?}");
        assert!(r.guard_states.contains("Chase"), "guards reacted: {:?}", r.guard_states);
        assert!(r.footsteps > 5);
        assert!(r.max_entities <= Sim::demo().ecs.entities().count());
    }
    #[test]
    fn steered_bot_walks_the_whole_objective_loop() {
        let r = run(3600);
        assert_eq!(r.objectives, ["COLLECT COINS 4 LEFT", "COLLECT COINS 3 LEFT", "COLLECT COINS 2 LEFT", "COLLECT COINS 1 LEFT",
            "REACH THE BLUE ZONE", "ALL OBJECTIVES DONE"], "{r:?}");
        assert!(r.footsteps > 10 && r.steps > 120 && r.jumps == 0, "reached by walking, not snapping: {r:?}");
    }
    #[test]
    fn bot_run_replays_bit_identically() {
        assert_eq!(run(900), run(900));
    }
    #[test]
    fn recorded_input_replays_to_the_same_fingerprint() {
        let (r, rec) = run_recorded(900);
        assert_eq!(crate::replay::replay(&rec, Sim::demo), r.fingerprint);
        let back = crate::replay::Recording::from_json(&rec.to_json()).unwrap();
        assert_eq!(back, rec);
        assert_eq!(crate::replay::replay(&back, Sim::demo), r.fingerprint);
    }
    #[test]
    fn a_changed_input_changes_the_fingerprint() {
        let (r, mut rec) = run_recorded(900);
        rec.frames[100].mx += 0.5; rec.frames[100].my -= 0.5;
        assert_ne!(crate::replay::replay(&rec, Sim::demo), r.fingerprint);
    }
    #[test]
    fn primary_actions_reach_two_feedback_channels() {
        let mut s = Sim::demo();
        let p = s.player.unwrap();
        for _ in 0..300 { if s.ecs.bodies.get(p).is_some_and(|b| b.grounded()) { break; } s.step(); }
        s.input.jump_queued = true; s.step();
        assert!(s.events.contains(&GameEvent::Jumped), "player grounded at start");
        assert!(s.telemetry.layered_feedback_violations(&["jump"]).is_empty());
        assert!(s.telemetry.channels_for("jump").len() >= 2);
    }
    #[test]
    fn bot_run_feedback_and_footstep_rules_hold() {
        let mut s = Sim::demo();
        let (_, rec) = run_recorded(3600);
        for f in &rec.frames { f.apply(&mut s.input); s.step(); }
        let v = s.telemetry.layered_feedback_violations(&["jump", "caught", "pickup", "alert", "zone"]);
        assert!(v.is_empty(), "{v:?}");
        let names: Vec<&str> = s.telemetry.records.iter().filter(|r| r.cause == "footstep").map(|r| r.name.as_str()).collect();
        assert!(names.len() > 5 && names.windows(2).all(|w| w[0] != w[1]), "{names:?}");
    }
    #[test]
    fn being_caught_freezes_frames_and_shakes_the_camera() {
        let mut s = Sim::demo();
        s.events.push(GameEvent::Caught);
        s.react(0, 1.0 / 60.0);
        assert!(s.trauma.value() > 0.0 && s.hitstop.active());
        let t0 = s.tick;
        let n = s.tuning.hitstop_frames as u64;
        for _ in 0..n { s.step(); }
        assert!(!s.hitstop.active());
        assert_eq!(s.tick, t0 + n);
    }
    #[test]
    fn luau_script_changes_the_game_without_an_engine_rebuild_and_stays_deterministic() {
        let script = "local spawned = false\nfunction on_tick(s) if s.tick == 10 and not spawned then spawned = true; sailor.spawn_pickup(s.x + 2, 0.5, s.z, 10) end end\nfunction on_event(s, e) if e == 'Jumped' then sailor.emit('visual', 'jump', 'dust_puff') end end";
        let go = || {
            let mut s = Sim::demo(); s.attach_script(script, 42).unwrap();
            let (_, rec) = run_recorded(300);
            for f in &rec.frames { f.apply(&mut s.input); s.step(); }
            assert!(s.script.as_ref().unwrap().errors.is_empty());
            let pickups = s.ecs.entities().filter(|&e| s.pickups.get(e).is_some()).count();
            (pickups, fingerprint(&s))
        };
        let (base, _) = { let mut s = Sim::demo(); let (_, rec) = run_recorded(300); for f in &rec.frames { f.apply(&mut s.input); s.step(); } (s.ecs.entities().filter(|&e| s.pickups.get(e).is_some()).count(), 0) };
        let a = go(); let b = go();
        assert_eq!(a, b, "scripted runs replay identically");
        assert_eq!(a.0, base + 1, "script spawned exactly one extra pickup");
    }
    #[test]
    fn invariants_catch_nan_and_score_regressions() {
        let mut s = Sim::demo(); let n = s.ecs.entities().count();
        assert!(invariants(&s, n, 0).is_empty());
        s.score = 5; assert!(!invariants(&s, n, 10).is_empty());
        s.score = 0; let p = s.player.unwrap(); s.ecs.transforms.get_mut(p).unwrap().position.x = f32::NAN;
        assert!(invariants(&s, n, 0).iter().any(|v| v.contains("non-finite")));
    }
}
