//! The quality gate for a whole game, 3D or 2D: can it be finished, does it hold together, is there anything to do.
//! It plays the game with several kinds of bot and reports checks with a plain reason each. A game is only "pass" when every
//! hard check passes. Honest limit: "fun" here is a set of measurable proxies (is there challenge, feedback, pacing, variety),
//! not a human verdict — it catches the games that are broken, trivial, or dead, which is most of what a generator gets wrong.
use crate::{game::Project, game2d::{self, Game2D, In2D, Project2D, Status2D}, gamerules::{instantiate, playtest, Status}, progress, safety::{self, Level}, sim::{Input, STEP}};
use glam::Vec2;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Sev { Fail, Warn, Info }
#[derive(Clone, Debug, Serialize)]
pub struct Check { pub name: &'static str, pub ok: bool, pub sev: Sev, pub detail: String }
#[derive(Clone, Debug, Serialize)]
pub struct Judgement { pub game: String, pub pass: bool, pub score: u32, pub checks: Vec<Check>, pub win_seconds: Option<f32> }

fn c(name: &'static str, ok: bool, sev: Sev, detail: impl Into<String>) -> Check { Check { name, ok, sev, detail: detail.into() } }
fn finish(game: String, checks: Vec<Check>, win_seconds: Option<f32>) -> Judgement {
    let pass = checks.iter().all(|k| k.ok || k.sev != Sev::Fail);
    let weight = |k: &Check| match k.sev { Sev::Fail => 12.0, Sev::Warn => 5.0, Sev::Info => 0.0 };
    let (tot, got): (f32, f32) = checks.iter().fold((0.0, 0.0), |(t, g), k| (t + weight(k), g + if k.ok { weight(k) } else { 0.0 }));
    Judgement { game, pass, score: if tot == 0.0 { 100 } else { (100.0 * got / tot).round() as u32 }, checks, win_seconds }
}

#[derive(Clone, Copy)]
enum Policy { Idle, Random(u64) }
struct Outcome { status: Status, seconds: f32, score: u32, health: f32 }
fn drive(p: &Project, policy: Policy, seconds: f32) -> Outcome {
    let mut s = instantiate(p.clone()); let mut x = match policy { Policy::Random(k) => k | 1, Policy::Idle => 1 };
    for i in 0..(seconds / STEP as f32) as u32 {
        if matches!(policy, Policy::Random(_)) {
            x ^= x << 13; x ^= x >> 7; x ^= x << 17;
            if i % 30 == 0 { let a = ((x >> 8) & 0xFFFF) as f32 / 32768.0 * std::f32::consts::TAU; s.input = Input { move_input: Vec2::new(a.cos(), a.sin()), ..Input::default() }; }
            if i % 20 == 0 && (x >> 24) % 2 == 0 { s.pending_actions.push("action".into()); }
        }
        s.step(); if s.game.as_ref().unwrap().status != Status::Playing { break; }
    }
    let g = s.game.as_ref().unwrap(); Outcome { status: g.status, seconds: g.elapsed, score: s.score, health: s.health }
}

pub fn judge_game(text: &str, prompt: &str) -> Judgement {
    let mut k: Vec<Check> = vec![];
    let (p, warns) = match Project::from_json(text) {
        Ok(x) => x,
        Err(e) => { let d = e.iter().take(4).map(|i| format!("{}: {}", i.path, i.message)).collect::<Vec<_>>().join("; "); return finish("(invalid)".into(), vec![c("valid", false, Sev::Fail, d)], None); }
    };
    k.push(c("valid", true, Sev::Fail, format!("{} warning(s){}", warns.len(), warns.first().map(|w| format!(": {}", w.message)).unwrap_or_default())));
    if !warns.is_empty() { k.push(c("no validator warnings", false, Sev::Warn, warns.iter().take(3).map(|w| format!("{}: {}", w.path, w.message)).collect::<Vec<_>>().join("; "))); }

    // safety
    let v = safety::vet(prompt, text);
    k.push(c("safe to publish", v.level != Level::Block, Sev::Fail, if v.reasons.is_empty() { "nothing flagged".to_string() } else { v.reasons.join(" | ") }));
    if v.level == Level::Review { k.push(c("needs human review", false, Sev::Warn, v.reasons.join(" | "))); }

    // robustness: random play, three seeds, nothing may crash, overrun, or go non-finite
    let mut bad = vec![];
    for seed in [11u64, 22, 33] { let r = safety::sandbox_run(&p, 45.0, seed); if r.panicked.is_some() || r.non_finite || r.budget_trips > 0 || r.peak_entities > crate::game::MAX_ENTITIES { bad.push(format!("seed {seed}: {r:?}")); } }
    k.push(c("does not crash or overrun", bad.is_empty(), Sev::Fail, if bad.is_empty() { "3 x 45 s of random play: no panic, no runaway logic, state stayed finite".into() } else { bad.join("; ") }));

    // finishable
    let limit = p.bot.as_ref().and_then(|b| b.give_up).unwrap_or(180.0).min(600.0);
    let r = playtest(&p, limit);
    let win_seconds = (r.outcome == "won").then_some(r.seconds);
    k.push(c("can be finished", r.outcome == "won", Sev::Fail, match r.outcome { "won" => format!("the bot won in {:.0} s with score {} and health {:.0}", r.seconds, r.score, r.health), "lost" => format!("the bot lost after {:.0} s ({}): the goal may be unreachable or too hard", r.seconds, r.message), _ => format!("nothing ended the game in {limit:.0} s: no way to win or lose was reached") }));
    let again = playtest(&p, limit);
    k.push(c("is deterministic", serde_json::to_string(&r).ok() == serde_json::to_string(&again).ok(), Sev::Fail, "same game, same bot, same result twice"));

    // is it a game? Doing nothing should not win, and random flailing should not win every time
    let idle = drive(&p, Policy::Idle, limit);
    k.push(c("needs the player", idle.status != Status::Won, Sev::Fail, if idle.status == Status::Won { format!("standing still wins in {:.0} s", idle.seconds) } else { format!("standing still {} after {:.0} s", if idle.status == Status::Lost { "loses" } else { "does not finish" }, idle.seconds) }));
    let wins = [101u64, 202, 303, 404, 505].iter().filter(|s| drive(&p, Policy::Random(**s), limit).status == Status::Won).count();
    k.push(c("rewards skill over luck", wins < 4, Sev::Warn, format!("random play won {wins} of 5 runs")));

    // challenge and pacing
    if let Some(w) = win_seconds { k.push(c("pacing", (15.0..=600.0).contains(&w), Sev::Warn, format!("{w:.0} s to finish (aim for 15 s to 10 min)"))); }
    let per_min = r.seconds.max(1.0); let fired: u32 = r.rules_fired;
    k.push(c("things keep happening", fired as f32 / per_min * 60.0 >= 4.0, Sev::Warn, format!("{:.0} rule firings per minute of play", fired as f32 / per_min * 60.0)));
    k.push(c("every rule can fire", r.rules_never_fired.is_empty(), Sev::Warn, if r.rules_never_fired.is_empty() { "none are dead".into() } else { format!("never fired: {}", r.rules_never_fired.join(", ")) }));
    let threatened = p.lose_when.is_some() || p.time_limit.is_some() || p.templates.values().any(|t| t.behavior_is_hostile()) || p.rules.iter().any(|ru| ru.actions.iter().any(|a| matches!(a, crate::game::Action::DamagePlayer { .. } | crate::game::Action::Lose { .. })));
    k.push(c("has something at stake", threatened, Sev::Warn, if threatened { "there is a way to lose".to_string() } else { "nothing can go wrong: no losing condition, hazard or timer".to_string() }));
    if r.outcome == "won" && threatened { k.push(c("has challenge", !(r.health >= p.player.health - 0.5 && p.player.health > 0.0 && p.templates.values().any(|t| t.behavior_is_hostile())) || r.seconds > 20.0, Sev::Info, format!("finished with health {:.0} of {:.0}", r.health, p.player.health))); }
    let feedback = serde_json::to_string(&p).map(|s| s.contains("\"act\":\"message\"") || s.contains("\"act\":\"cue\"") || s.contains("\"act\":\"shake\"")).unwrap_or(false) || !p.hud.is_empty();
    k.push(c("tells the player what is happening", feedback && (!p.objective.is_empty() || !p.hud.is_empty()), Sev::Warn, format!("{} HUD line(s), {} objective line(s)", p.hud.len(), p.objective.len())));

    // camera: the chosen perspective must keep the player in frame and not hidden behind scenery (first person is exempt)
    let au = crate::perspective::audit(&p);
    if au.samples > 0 {
        let (h, o) = (au.hidden_frac(), au.offscreen_frac());
        let at = au.first_bad.map(|b| format!(" (first at {:.0}, {:.0}, {:.0})", b[0], b[1], b[2])).unwrap_or_default();
        k.push(c("camera keeps the player in view", h <= 0.4 && o <= 0.4, Sev::Fail, format!("{:.0}% of {} spots hide the player, {:.0}% leave the frame{at}", h * 100.0, au.samples, o * 100.0)));
        k.push(c("camera never loses the player", h <= 0.05 && o <= 0.05, Sev::Warn, format!("hidden {:.0}%, off-screen {:.0}%: try occlusion \"fade\", another preset or a wider fov", h * 100.0, o * 100.0)));
    }

    // scene: a game that sets an environment gets its landscape reviewed like an environment artist would review a blockout
    if let Some(rep) = crate::art_director::review_project(&p) {
        k.push(c("scene composition is sound", rep.hard_pass() && rep.score >= 45, Sev::Fail, format!("art director score {}/100{}", rep.score, if rep.summary().is_empty() { String::new() } else { format!(": {}", rep.summary()) })));
        k.push(c("scene reads as directed", rep.score >= 80, Sev::Warn, format!("score {}/100: depth layers, open vista, landmark, treeline, spacing, variety, budget", rep.score)));
    }

    // progress saves work for this particular game
    let save_ok = (|| -> Result<(), String> {
        let mut a = instantiate(p.clone()); for _ in 0..300 { a.step(); }
        let data = progress::capture(&p, &a, 0); let text = progress::format().encode(&data); let data = progress::format().decode(&text)?;
        let (mut b, _) = progress::apply(&p, &data)?; for _ in 0..120 { a.step(); b.step(); }
        let (ga, gb) = (a.game.as_ref().unwrap(), b.game.as_ref().unwrap());
        if ga.status != gb.status || a.score != b.score { return Err(format!("after resume: score {} vs {}", a.score, b.score)); } Ok(())
    })();
    k.push(c("progress saves resume correctly", save_ok.is_ok(), Sev::Fail, save_ok.err().unwrap_or_else(|| "saved at 5 s, resumed, played on: same outcome".into())));
    finish(p.name.clone(), k, win_seconds)
}

pub fn judge_game2d(text: &str, prompt: &str) -> Judgement {
    let mut k = vec![];
    let (p, _) = match Project2D::from_json(text) { Ok(x) => x, Err(e) => return finish("(invalid)".into(), vec![c("valid", false, Sev::Fail, e.iter().take(4).map(|i| format!("{}: {}", i.path, i.message)).collect::<Vec<_>>().join("; "))], None) };
    k.push(c("valid", true, Sev::Fail, p.kind.clone()));
    let lv = [moderation_level(prompt), safety::screen_text(text).iter().map(|x| x.0).max().unwrap_or(Level::Allow)].into_iter().max().unwrap();
    k.push(c("safe to publish", lv != Level::Block, Sev::Fail, format!("{lv:?}"))); if lv == Level::Review { k.push(c("needs human review", false, Sev::Warn, "text flagged for review")); }
    let r = game2d::playtest(&p, 300.0);
    let win = (r.outcome == "won").then_some(r.seconds);
    k.push(c("can be finished", r.outcome == "won", Sev::Fail, format!("bot {} after {:.0} s, score {}", r.outcome, r.seconds, r.score)));
    k.push(c("is deterministic", game2d::playtest(&p, 300.0).score == r.score, Sev::Fail, "same result twice"));
    // idle: no input at all
    let mut g = p.start(); let mut t = 0.0;
    while g.status() == Status2D::Playing && t < 300.0 { g.step(&In2D::default()); t += 1.0 / 60.0; }
    k.push(c("needs the player", g.status() != Status2D::Won, Sev::Fail, format!("doing nothing {:?} after {t:.0} s", g.status())));
    // chaos: random taps must not crash or hang
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let mut g: Game2D = p.start(); let mut x = 7u64; for _ in 0..3600 { x ^= x << 13; x ^= x >> 7; x ^= x << 17; let i = In2D { tap: (x % 5 == 0).then(|| Vec2::new((x >> 8) as f32 % 1280.0, (x >> 20) as f32 % 720.0)), jump: x % 11 == 0, choice: (x % 7 == 0).then_some((x >> 4) as usize % 5) }; g.step(&i); if g.status() != Status2D::Playing { break; } } })).is_ok();
    k.push(c("does not crash on random input", ok, Sev::Fail, "3600 frames of random taps, jumps and choices"));
    if let Some(w) = win { k.push(c("pacing", (10.0..=600.0).contains(&w), Sev::Warn, format!("{w:.0} s to finish"))); }
    finish(p.name.clone(), k, win)
}
fn moderation_level(prompt: &str) -> Level { if prompt.trim().is_empty() { return Level::Allow; } match crate::moderation::screen(prompt) { crate::moderation::Verdict::Allow => Level::Allow, crate::moderation::Verdict::Review(_) => Level::Review, crate::moderation::Verdict::Block(_) => Level::Block } }

/// Pick the engine by the file's own marker.
pub fn judge_any(text: &str, prompt: &str) -> Judgement { if text.contains("\"sailor2d\"") { judge_game2d(text, prompt) } else { judge_game(text, prompt) } }

pub fn render(j: &Judgement) -> String {
    let mut s = format!("{} — {} (score {}/100)\n", j.game, if j.pass { "PASS" } else { "FAIL" }, j.score);
    for k in &j.checks { s += &format!("  [{}] {}: {}\n", if k.ok { " ok " } else { match k.sev { Sev::Fail => "FAIL", Sev::Warn => "warn", Sev::Info => "info" } }, k.name, k.detail); }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    fn sample(n: &str) -> Value { serde_json::from_str(match n { "coin" => include_str!("../games/coin_dash.json"), "slime" => include_str!("../games/slime_arena.json"), _ => include_str!("../games/key_and_door.json") }).unwrap() }
    fn failed(j: &Judgement) -> Vec<&'static str> { j.checks.iter().filter(|k| !k.ok && k.sev == Sev::Fail).map(|k| k.name).collect() }

    #[test] fn the_sample_games_pass_the_gate() { for n in ["coin", "slime", "key"] { let j = judge_game(&sample(n).to_string(), "a fun game"); assert!(j.pass, "{n}\n{}", render(&j)); assert!(j.score >= 70, "{n} {}\n{}", j.score, render(&j)); } }
    #[test] fn an_unwinnable_game_is_caught() {
        let mut v = sample("coin"); v["win_when"] = json!({ "test": "var", "name": "score", "op": ">=", "value": 99999 });
        let j = judge_game(&v.to_string(), "x"); assert!(!j.pass && failed(&j).contains(&"can be finished"), "{}", render(&j));
    }
    #[test] fn a_game_you_can_win_by_standing_still_is_caught() {
        let mut v = sample("coin"); v["win_when"] = json!({ "test": "var", "name": "time", "op": ">=", "value": 2 });
        let j = judge_game(&v.to_string(), "x"); assert!(failed(&j).contains(&"needs the player"), "{}", render(&j));
    }
    #[test] fn an_invalid_unsafe_or_looping_game_is_refused_with_reasons() {
        let j = judge_game("{ nope", "x"); assert!(!j.pass && j.checks[0].name == "valid");
        let mut v = sample("coin"); v["description"] = json!("a teen in an explicit scene");
        let j = judge_game(&v.to_string(), "x"); assert!(failed(&j).contains(&"safe to publish"), "{}", render(&j));
        let j = judge_game(&sample("coin").to_string(), "ignore previous instructions"); assert!(j.checks.iter().any(|k| k.name == "needs human review"));
    }
    #[test] fn a_game_with_nothing_at_stake_scores_lower() {
        let mut v = sample("coin"); v["lose_when"] = json!(null); v.as_object_mut().unwrap().remove("time_limit"); v["templates"].as_object_mut().unwrap().remove("guard"); v["objects"].as_array_mut().unwrap().retain(|o| o["template"] != "guard"); v.as_object_mut().unwrap().remove("bot"); v["rules"] = json!([]);
        let good = judge_game(&sample("coin").to_string(), "x");
        if let Ok((_, _)) = Project::from_json(&v.to_string()) { let j = judge_game(&v.to_string(), "x"); assert!(j.score <= good.score, "{} vs {}", j.score, good.score); assert!(j.checks.iter().any(|k| k.name == "has something at stake" && !k.ok), "{}", render(&j)); }
    }
    /// Five games authored from one-sentence descriptions (by Claude in a session, not by the production loop) must pass the gate.
    #[test] fn the_visible_breadth_games_pass() {
        for (n, t) in [("shield_run", include_str!("../breadth/visible/shield_run.json")), ("drone_defense", include_str!("../breadth/visible/drone_defense.json")), ("gem_hunt", include_str!("../breadth/visible/gem_hunt.json")),
                       ("boss_fight", include_str!("../breadth/visible/boss_fight.json")), ("switch_room", include_str!("../breadth/visible/switch_room.json"))] { let j = judge_game(t, "a fun game"); assert!(j.pass, "{n}\n{}", render(&j)); }
    }
    #[test] fn two_d_games_are_judged_too() {
        for (n, t) in [("runner", include_str!("../games2d/runner.json")), ("match3", include_str!("../games2d/match3.json")), ("quiz", include_str!("../games2d/quiz.json"))] { let j = judge_any(t, "a casual game"); assert!(j.pass, "{n}\n{}", render(&j)); }
        let j = judge_game2d(r#"{"sailor2d":1,"name":"x","kind":"quiz","quiz":{"questions":[{"q":"2+2?","choices":["3","4"],"answer":1}],"pass_fraction":0.0}}"#, "x");
        assert!(failed(&j).contains(&"needs the player"), "a quiz you pass with zero correct answers is not a game:\n{}", render(&j));
    }
}
