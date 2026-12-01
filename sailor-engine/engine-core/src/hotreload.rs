//! Change a running game by editing its file (or sending a JSON merge-patch): Sailor's "change it by chatting while
//! it runs". The game keeps playing; the edit is validated first and a bad edit is rejected with the old game intact.
use crate::{game::{Issue, Project}, gamerules::{instantiate, SwapReport}, sim::Sim};
use serde_json::Value;
use std::{path::PathBuf, time::{Duration, Instant, SystemTime}};

/// RFC 7386 JSON merge-patch: objects merge recursively, `null` deletes a key, anything else replaces.
pub fn merge_patch(base: &mut Value, patch: &Value) {
    match patch {
        Value::Object(p) => {
            if !base.is_object() { *base = Value::Object(Default::default()); }
            let b = base.as_object_mut().unwrap();
            for (k, v) in p { if v.is_null() { b.remove(k); } else { merge_patch(b.entry(k.clone()).or_insert(Value::Null), v); } }
        }
        other => *base = other.clone(),
    }
}
pub fn apply_patch_text(base: &str, patch: &str) -> Result<String, String> {
    let mut b: Value = serde_json::from_str(base).map_err(|e| format!("game file is not valid JSON: {e}"))?;
    let p: Value = serde_json::from_str(patch).map_err(|e| format!("patch is not valid JSON: {e}"))?;
    merge_patch(&mut b, &p); serde_json::to_string_pretty(&b).map_err(|e| e.to_string())
}

#[derive(Debug)]
pub enum Reload { Applied(SwapReport), Restarted(String), Rejected(Vec<Issue>) }

/// Validate `text` and apply it to the running sim: live swap if possible, full restart if the arena changed.
pub fn reload(sim: &mut Sim, text: &str) -> Reload {
    let project = match Project::from_json(text) { Ok((p, _)) => p, Err(e) => {
        if let Some(g) = sim.game.as_mut() { let first = e.first().map(|i| format!("{}: {}", i.path, i.message)).unwrap_or_default(); g.notice(&format!("EDIT REJECTED - {first}"), 6.0); }
        return Reload::Rejected(e); } };
    let Some(mut g) = sim.game.take() else { *sim = instantiate(project); return Reload::Restarted("no game was running".into()) };
    match g.hot_swap(sim, project.clone()) {
        Ok(rep) => { g.notice("GAME UPDATED", 2.0); sim.game = Some(g); Reload::Applied(rep) }
        Err(why) => { drop(g); *sim = instantiate(project); Reload::Restarted(why) }
    }
}

/// Polls a game file (and an optional `<file>.patch.json` dropped next to it) a couple of times a second.
pub struct Watcher { path: PathBuf, seen: Option<SystemTime>, last: Instant, every: Duration }
impl Watcher {
    pub fn new(path: &str) -> Self { let p = PathBuf::from(path); let seen = std::fs::metadata(&p).and_then(|m| m.modified()).ok(); Self { path: p, seen, last: Instant::now(), every: Duration::from_millis(400) } }
    fn patch_path(&self) -> PathBuf { let mut s = self.path.clone().into_os_string(); s.push(".patch.json"); PathBuf::from(s) }
    /// New file text when it changed (a patch is merged in, written back to the file and consumed).
    pub fn poll(&mut self) -> Option<String> {
        if self.last.elapsed() < self.every { return None; } self.last = Instant::now();
        let pp = self.patch_path();
        if let Ok(patch) = std::fs::read_to_string(&pp) {
            let base = std::fs::read_to_string(&self.path).ok()?;
            let _ = std::fs::remove_file(&pp);
            return match apply_patch_text(&base, &patch) { Ok(merged) => { let _ = std::fs::write(&self.path, &merged); self.seen = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok(); Some(merged) } Err(e) => { eprintln!("patch rejected: {e}"); None } };
        }
        let m = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok()?;
        if self.seen != Some(m) { self.seen = Some(m); std::fs::read_to_string(&self.path).ok() } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamerules::GameRuntime;
    fn sample() -> Value { serde_json::from_str(include_str!("../games/coin_dash.json")).unwrap() }
    fn started() -> Sim { let (p, _) = Project::from_json(&sample().to_string()).unwrap(); let mut s = instantiate(p); for _ in 0..30 { s.step(); } s }
    fn n(s: &Sim, v: &str) -> f64 { s.game.as_ref().unwrap().p.vars.get(v).copied().unwrap_or(0.0) }

    #[test] fn merge_patch_follows_rfc7386() {
        let mut b = serde_json::json!({"a": {"b": 1, "c": 2}, "d": [1, 2], "e": 5});
        merge_patch(&mut b, &serde_json::json!({"a": {"b": 9, "c": null}, "d": [3], "f": {"g": 1}})); assert_eq!(b, serde_json::json!({"a": {"b": 9}, "d": [3], "e": 5, "f": {"g": 1}}));
        assert!(apply_patch_text("{", "{}").is_err() && apply_patch_text("{}", "nope").is_err());
    }
    #[test] fn a_live_edit_keeps_state_and_applies_changes_immediately() {
        let mut s = started();
        // play for a bit with state: set a var and teleport a coin-collecting situation
        { let g = s.game.as_mut().unwrap(); g.notice("x", 0.0); }
        let mut v = sample();
        v["templates"]["coin"]["color"] = serde_json::json!([0.0, 1.0, 0.0, 1.0]);
        v["player"]["speed"] = serde_json::json!(9.0);
        v["time_limit"] = serde_json::json!(999);
        v["vars"]["bonus"] = serde_json::json!(7);
        v["objects"].as_array_mut().unwrap().push(serde_json::json!({ "template": "coin", "at": [3, 0.8, 3] }));
        let coins_before = s.game.as_ref().unwrap().count("coin"); let t_before = s.game.as_ref().unwrap().elapsed;
        let Reload::Applied(rep) = reload(&mut s, &v.to_string()) else { panic!("should apply live") };
        let g = s.game.as_ref().unwrap();
        assert_eq!(rep.spawned, 1); assert_eq!(g.count("coin"), coins_before + 1); assert_eq!(g.elapsed, t_before, "the game kept running");
        assert_eq!(s.ecs.players.get(s.player.unwrap()).unwrap().move_speed, 9.0);
        let c = g.positions(&s, "coin")[0]; let _ = c;
        assert!(s.ecs.entities().any(|e| s.ecs.renderables.get(e).is_some_and(|r| r.color == [0.0, 1.0, 0.0, 1.0])), "template colour applied to live coins");
        assert_eq!(n(&s, "bonus"), 7.0, "new var appears"); assert_eq!(g.p.time_limit, Some(999.0));
    }
    #[test] fn variables_machines_and_rule_state_survive_a_swap() {
        let text = include_str!("../games/key_and_door.json");
        let (p, _) = Project::from_json(text).unwrap(); let mut s = instantiate(p);
        // pick up the key and open the door so the machine moves to `unlocked`
        let key = s.game.as_ref().unwrap().positions(&s, "key")[0]; let pl = s.player.unwrap();
        s.ecs.transforms.get_mut(pl).unwrap().position = key; for _ in 0..10 { s.step(); }
        let door = s.game.as_ref().unwrap().positions(&s, "door")[0]; s.ecs.transforms.get_mut(pl).unwrap().position = door + glam::Vec3::new(0.0, 0.0, 1.2); for _ in 0..20 { s.step(); }
        assert!(s.game.as_ref().unwrap().hud(&s).objective.contains("GREEN PAD") || s.game.as_ref().unwrap().count("door") == 0);
        let mut v: Value = serde_json::from_str(text).unwrap(); v["description"] = serde_json::json!("edited"); v["templates"]["guard"]["behavior"]["speed"] = serde_json::json!(4.0);
        let Reload::Applied(_) = reload(&mut s, &v.to_string()) else { panic!() };
        let g = s.game.as_ref().unwrap(); assert_eq!(g.count("door"), 0, "the opened door stays open"); assert_eq!(g.var_now(&s, "has_key"), 1.0, "has_key kept");
        assert!(g.hud(&s).objective.contains("GREEN PAD"), "machine stayed in `unlocked`: {:?}", g.hud(&s));
        match &g.p.templates["guard"].behavior { crate::game::Behavior::Patrol { speed, .. } => assert_eq!(*speed, 4.0), _ => panic!() }
    }
    #[test] fn deleting_a_template_or_object_removes_it_from_the_live_game() {
        let mut s = started(); let mut v = sample();
        v["objects"] = serde_json::json!([ { "template": "coin", "at": [-8, 0.8, 4], "count": 5, "spacing": 4 } ]); // drops the 6-coin row and both guards
        let Reload::Applied(rep) = reload(&mut s, &v.to_string()) else { panic!() };
        let g = s.game.as_ref().unwrap(); assert_eq!(g.count("coin"), 5); assert_eq!(g.count("guard"), 0); assert_eq!(rep.removed, 8, "{rep:?}");
        v["templates"].as_object_mut().unwrap().remove("guard"); v["objects"] = serde_json::json!([ { "template": "coin", "at": [-8, 0.8, 4], "count": 5, "spacing": 4 } ]); v["spawners"] = serde_json::json!([]);
        v["rules"] = serde_json::json!([]); v.as_object_mut().unwrap().remove("bot");
        let r = reload(&mut s, &v.to_string()); assert!(matches!(r, Reload::Applied(_)), "{r:?}");
    }
    #[test] fn a_bad_edit_is_rejected_and_the_old_game_keeps_running() {
        let mut s = started(); let before = s.game.as_ref().unwrap().count("coin");
        let mut v = sample(); v["objects"][0]["template"] = serde_json::json!("ghost");
        let Reload::Rejected(e) = reload(&mut s, &v.to_string()) else { panic!("must reject") }; assert!(e.iter().any(|i| i.message.contains("unknown template 'ghost'")));
        for _ in 0..10 { s.step(); } let g = s.game.as_ref().unwrap(); assert_eq!(g.count("coin"), before);
        assert!(g.hud(&s).banner.contains("EDIT REJECTED"), "{:?}", g.hud(&s).banner);
        assert!(matches!(reload(&mut s, "{ not json"), Reload::Rejected(_)));
    }
    #[test] fn changing_the_arena_restarts_instead_of_corrupting_the_world() {
        let mut s = started(); let mut v = sample(); v["world"]["half"] = serde_json::json!([20, 20]);
        let Reload::Restarted(why) = reload(&mut s, &v.to_string()) else { panic!() }; assert!(why.contains("arena"), "{why}");
        assert_eq!(s.game.as_ref().unwrap().elapsed, 0.0); assert!(s.ecs.entities().count() > 5);
    }
    #[test] fn the_watcher_applies_file_edits_and_patch_files_and_consumes_the_patch() {
        let dir = std::env::temp_dir().join(format!("sailor-hot-{}", std::process::id())); std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("g.json"); std::fs::write(&f, sample().to_string()).unwrap();
        let mut w = Watcher::new(f.to_str().unwrap()); w.every = Duration::from_millis(0);
        assert!(w.poll().is_none(), "unchanged file: nothing to do");
        std::fs::write(dir.join("g.json.patch.json"), r#"{"player":{"speed":11}}"#).unwrap();
        let text = w.poll().expect("patch applied"); let v: Value = serde_json::from_str(&text).unwrap(); assert_eq!(v["player"]["speed"], 11);
        assert!(!dir.join("g.json.patch.json").exists(), "patch consumed"); assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(&f).unwrap()).unwrap()["player"]["speed"], 11);
        assert!(w.poll().is_none(), "our own write is not a new edit");
        std::thread::sleep(Duration::from_millis(30)); std::fs::write(&f, text.replace("\"speed\": 11", "\"speed\": 12")).unwrap(); assert!(w.poll().is_some());
        let _ = std::fs::remove_dir_all(&dir); let _ = GameRuntime::new;
    }
}
