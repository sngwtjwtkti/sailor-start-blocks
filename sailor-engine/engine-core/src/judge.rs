//! Recorder + judge loop: scripted bots at several skill levels play a game, every run is recorded and replayed,
//! and a JSON verdict lists each check with measured numbers. It judges what can be measured from the simulation.
//! Visual and audio quality need a model judge that looks at captured frames/audio; the verdict lists those as pending.
use crate::{bot_qa, platformer, replay::{InputFrame, Recording}, sim::Sim};
use glam::Vec2;
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct Run { pub completed: bool, pub fell: bool, pub steps: u32, pub jumps: u32, pub footsteps: u32, pub fingerprint: u64,
    pub violations: Vec<String>, pub rec: Recording, pub layered: Vec<String> }

/// Bot that holds right and jumps when its centre passes `edge + offset` metres (negative = early, large positive = late).
pub fn play(offset: f32, max_steps: u32) -> Run {
    let mut s = platformer::level(); let start = s.ecs.entities().count();
    let edges = platformer::edges(); let mut next = 0usize;
    let mut rec = Recording::default(); let (mut jumps, mut foot, mut violations) = (0u32, 0u32, vec![]);
    let (mut completed, mut fell, mut steps) = (false, false, 0);
    for i in 0..max_steps {
        let p = s.player_pos();
        s.input.cam_yaw = 0.0; s.input.move_input = Vec2::new(1.0, 0.0); s.input.sprint = false; s.input.jump_queued = false;
        if next < edges.len() && p.x >= edges[next] + offset && s.ecs.bodies.get(s.player.unwrap()).is_some_and(|b| b.grounded() || p.x > edges[next]) {
            s.input.jump_queued = true; next += 1;
        }
        rec.frames.push(InputFrame::capture(&s.input));
        let score = s.score; s.step(); steps = i + 1;
        violations.extend(bot_qa::invariants(&s, start, score).into_iter().filter(|v| !v.contains("fell out")).map(|v| format!("step {i}: {v}")));
        if s.events.contains(&crate::ai::GameEvent::ZoneEntered) { completed = true; break; }
        if s.player_pos().y < -3.0 { fell = true; break; }
    }
    jumps = s.events.iter().filter(|e| **e == crate::ai::GameEvent::Jumped).count() as u32;
    foot = s.events.iter().filter(|e| **e == crate::ai::GameEvent::Footstep).count() as u32;
    let layered = s.telemetry.layered_feedback_violations(&["jump", "zone"]);
    Run { completed, fell, steps, jumps, footsteps: foot, fingerprint: bot_qa::fingerprint(&s), violations, rec, layered }
}

fn replay_matches(r: &Run) -> bool { crate::replay::replay(&r.rec, platformer::level) == r.fingerprint }

pub fn judge() -> (Value, Vec<(String, Recording)>) {
    let mut checks: Vec<Value> = vec![]; let mut replays = vec![];
    let mut check = |name: &str, pass: bool, detail: Value| checks.push(json!({"name": name, "pass": pass, "detail": detail}));
    let probe = Sim::empty(); let reach = platformer::max_jump_distance(&probe);
    let widest = platformer::gaps().into_iter().fold(0.0f32, f32::max);
    check("fairness: widest gap under 80% of jump reach", widest < 0.8 * reach, json!({"widest_gap_m": widest, "reach_m": reach}));

    let perfect = play(-0.1, 3600);
    let seconds = perfect.steps as f32 / 60.0;
    check("completion: a perfect run reaches the goal", perfect.completed && !perfect.fell, json!({"steps": perfect.steps, "seconds": seconds}));
    check("pacing: a perfect run takes 4 to 60 seconds", (4.0..=60.0).contains(&seconds), json!({"seconds": seconds}));
    check("determinism: recorded replay is bit-identical", replay_matches(&perfect), json!({"fingerprint": format!("{:016x}", perfect.fingerprint)}));
    check("invariants: no violations during a perfect run", perfect.violations.is_empty(), json!(perfect.violations.iter().take(5).collect::<Vec<_>>()));
    check("feedback: jump and goal reach 2+ channels", perfect.layered.is_empty(), json!(perfect.layered));
    check("feedback: footsteps and jumps happened", perfect.footsteps > 5 && perfect.jumps >= platformer::gaps().len() as u32, json!({"footsteps": perfect.footsteps, "jumps": perfect.jumps}));
    replays.push(("perfect".to_string(), perfect.rec.clone()));

    // Forgiveness probe: how late (in metres past the edge) can the jump press be and still clear every gap?
    let offsets: Vec<f32> = (-10..=40).map(|i| i as f32 * 0.1).collect();
    let results: Vec<(f32, bool)> = offsets.iter().map(|&o| (o, play(o, 3600).completed)).collect();
    let late_limit = results.iter().filter(|(_, ok)| *ok).map(|(o, _)| *o).fold(f32::MIN, f32::max);
    let early_limit = results.iter().filter(|(_, ok)| *ok).map(|(o, _)| *o).fold(f32::MAX, f32::min);
    let window = late_limit - early_limit;
    check("forgiveness: a usable timing window exists (>= 0.5 m)", window >= 0.5, json!({"early_limit_m": early_limit, "late_limit_m": late_limit, "window_m": window}));
    check("forgiveness: lateness is finite (the game is still failable)", late_limit < 3.9, json!({"late_limit_m": late_limit}));
    let sloppy = play(late_limit + 0.5, 3600);
    check("difficulty: a sloppy player fails", !sloppy.completed, json!({"fell": sloppy.fell}));
    replays.push(("sloppy".to_string(), sloppy.rec.clone()));
    check("determinism: failed run also replays identically", replay_matches(&sloppy), json!({}));

    let pass = checks.iter().all(|c| c["pass"] == true);
    let verdict = json!({"game": "platformer", "pass": pass, "checks": checks,
        "pending_model_judges": ["visual quality from captured frames", "audio quality from captured mixdown", "fun / feel with human players"],
        "note": "Pass means the measurable rules hold. It does not say the game is fun."});
    (verdict, replays)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn judge_passes_the_platformer_and_reports_every_check() {
        let (v, replays) = judge();
        let failed: Vec<_> = v["checks"].as_array().unwrap().iter().filter(|c| c["pass"] != true).collect();
        assert!(failed.is_empty(), "{failed:#?}");
        assert!(v["checks"].as_array().unwrap().len() >= 10 && replays.len() == 2);
    }
    #[test]
    fn judge_actually_catches_a_broken_game() {
        let mut r = play(-0.1, 3600); assert!(r.completed);
        r.rec.frames[30].jump = true;
        assert_ne!(crate::replay::replay(&r.rec, platformer::level), r.fingerprint, "a changed input must change the world");
        assert!(!play(3.0, 3600).completed, "a very late press fails");
    }
}

/// Judge the animation and rigging toolchain end to end on synthetic but measured cases.
pub fn judge_animation() -> Value {
    use crate::{mocap::*, motion_fix::*, motion_qa::analyze, skin_qa::*};
    let (p, s) = (Proportions::default(), Skel::humanoid(&Proportions::default()));
    let mut checks: Vec<Value> = vec![];
    let mut check = |name: &str, pass: bool, detail: Value| checks.push(json!({"name": name, "pass": pass, "detail": detail}));
    let clean = analyze(&s, &p, &gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0), true);
    check("judge: a clean walk passes", clean.pass(), json!({"skate": clean.skate, "pop": clean.pop, "seam": clean.seam}));
    let mut sk = gen_walk(&s, &p, 2.0, 30.0, 1.0, 0.75); let before = analyze(&s, &p, &sk, true); lock_feet(&s, &p, &mut sk, 3); let after = analyze(&s, &p, &sk, true);
    check("judge: skating is detected", before.skate > 0.05, json!({"skate": before.skate}));
    check("fix: foot locking removes skating", after.skate < 0.02 && after.penetration < 0.01, json!({"skate_after": after.skate}));
    let mut pop = gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0); pop.frames[20].root.y += 0.4; let found = analyze(&s, &p, &pop, true).pop; let n = despike(&s, &p, &mut pop);
    check("fix: pops are found and removed", found > 0.1 && analyze(&s, &p, &pop, true).pop < 0.1, json!({"pop_before": found, "repaired": n}));
    let mut lp = gen_walk(&s, &p, 1.75, 30.0, 1.0, 1.0); let sb = analyze(&s, &p, &lp, true).seam; close_loop(&mut lp, 8); let sa = analyze(&s, &p, &lp, true).seam;
    check("fix: loop seam closes", sb > 2.0 && sa < 1.0, json!({"before": sb, "after": sa}));
    let dp = Proportions { thigh: 0.27, shin: 0.27, foot_h: 0.04, ..p }; let ds = Skel::humanoid(&dp);
    let rt = analyze(&ds, &dp, &retarget(&p, &ds, &dp, &gen_walk(&s, &p, 2.0, 30.0, 1.0, 1.0)), true);
    check("retarget: short-legged character keeps feet planted", rt.pass(), json!({"skate": rt.skate, "penetration": rt.penetration}));
    let tube_m = tube(60, 16, 0.1, 0.2); let d = deform_report(&tube_m, 0.15);
    check("skinning: linear blending collapses on twist, dual quaternion holds", d.lbs_worst > 0.5 && d.dqs_worst < 0.15 && d.recommend == Recommend::Dqs, json!({"lbs_worst": d.lbs_worst, "dqs_worst": d.dqs_worst}));
    let wr = check_weights(&tube_m, 2, 4); check("skinning: weights are sane", wr.ok, json!({"max_edge_jump": wr.max_edge_jump}));
    let pass = checks.iter().all(|c| c["pass"] == true);
    json!({"game": "animation", "pass": pass, "checks": checks,
        "pending_model_judges": ["real generated meshes and mocap clips (needs GPU generation)", "visual review of deformation", "motion naturalness with human raters"],
        "note": "Pass means the repair tools and judges work on measured synthetic cases. It does not yet cover real generated assets."})
}

#[cfg(test)]
mod anim_tests { #[test] fn animation_judge_passes() { let v = super::judge_animation(); assert!(v["pass"] == true, "{v:#}"); assert!(v["checks"].as_array().unwrap().len() >= 8); } }
