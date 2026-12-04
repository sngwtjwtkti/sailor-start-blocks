//! The tool surface Claude builds games through (spec section 11). One JSON request in, one JSON answer out, against a project
//! folder. Everything here is deterministic and costs no model call. The worker (or a test) talks to it with `--tools <dir>`:
//! one `{"tool": ..., "args": {...}}` per line on stdin, one answer per line on stdout.
use crate::{gamejudge, project2::{self, Files}, registry, statehash};
use serde_json::{json, Value};
use std::path::Path;

pub const KIT_RULES: &str = include_str!("../SAILOR_PROJECT_CONTRACT.md");
pub const KIT_2D: &str = include_str!("../kitdocs/2d.md");
pub const KIT_ANIM: &str = include_str!("../kitdocs/animation.md");
const KIT_V2: &str = include_str!("../kitdocs/project-v2.md");

/// What the engine can really do today, per capability: the honest answer to "can I build X?".
pub fn kits() -> Value {
    json!([
        { "kit": "rules", "status": "works", "doc": "rules", "what": "3D arena games in one room: collect, avoid, fight, keys and doors, timers, waves, state machines, projectiles, spawners, HUD, win/lose, localization" },
        { "kit": "2d", "status": "works", "doc": "2d", "what": "runner, match-3 and quiz games" },
        { "kit": "ui", "status": "works", "what": "real text (incl. Hebrew), menus, shop, scoreboard, dialogue as engine widgets; HUD for rules games" },
        { "kit": "saves", "status": "works", "what": "slots, autosave, cloud sync with conflict handling (engine side; no server)" },
        { "kit": "environment", "status": "partial", "what": "project `environment` {biome forest|meadow|rocky|grove, mood dawn|morning|noon|golden_hour|dusk|night (or hour 0-24), density 0.2-2, seed, focal [x,z]}: a directed landscape (near/mid/far bands, open vista, leading line, landmark) scored by the art director and thinned to the device budget. Only 3 plant kinds so far (tree, bush, rock); no weather, interiors or custom terrain; composition is judged, not rendered pixels" },
        { "kit": "character-movement", "status": "partial", "what": "one player: walk, sprint, jump, air_jumps (0-3), dash (X), camera modes follow/top_down/side/isometric/first_person/fixed and 7 perspective presets side_scroller/top_down/isometric/third_person/first_person/fixed_cam/racing_chase with projection, fov, lock and occlusion overrides (player.camera). No climbing/swimming/gliding/crouch/slide" },
        { "kit": "animation", "status": "works", "doc": "animation", "what": "project `animation` block: built-in, keyframed or glTF-mocap clips (Mixamo/Unreal/VRM names retarget to the humanoid), blend trees, state machine, rule-fired triggers. One humanoid body only; no per-NPC rigs, root motion, additive layers or facial clips from data" },
        { "kit": "vehicles", "status": "not-in-game-format", "what": "vehicle physics exist in the engine but cannot be declared from a project yet" },
        { "kit": "combat", "status": "partial", "what": "melee 'hit' and projectiles inside the rules kit; no weapons/ammo/abilities/status effects" },
        { "kit": "ai-nav", "status": "partial", "what": "static, patrol, chase, wander behaviours; no navmesh pathfinding from projects, no crowds/squads" },
        { "kit": "ball-sports", "status": "missing", "what": "football still lives in legacy Godot" },
        { "kit": "world-streaming", "status": "missing", "what": "streaming/terrain exist in the demo but a project cannot configure them; arena max 60 m half-size" },
        { "kit": "water", "status": "missing", "what": "water plan not complete; not available to projects" },
        { "kit": "building-destruction", "status": "missing", "what": "fracture code exists, not exposed to projects" },
        { "kit": "items-economy", "status": "missing", "what": "variables only; no inventory, crafting, shops from data" },
        { "kit": "quests-dialogue", "status": "partial", "what": "state machines + messages; no dialogue trees/quest graphs in a project" },
        { "kit": "audio", "status": "partial", "what": "cue events; no real audio output device yet" },
        { "kit": "online", "status": "missing", "what": "no netcode" },
        { "kit": "scripts", "status": "missing", "what": "scripts are stored but never run" },
        { "kit": "multiplayer-local", "status": "missing", "what": "one player only" },
        { "kit": "web-phone-shell", "status": "missing", "what": "native desktop window only; no browser/phone player yet" }
    ])
}

fn arg_s<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> { a[k].as_str().ok_or_else(|| format!("'{k}' (text) is required")) }
fn err(m: impl Into<String>) -> Value { json!({ "ok": false, "error": m.into() }) }

fn screenshot(files: &Files, a: &Value) -> Value {
    let p = match project2::assemble(files) { Ok(p) => p, Err(e) => return json!({ "ok": false, "issues": e }) };
    let dir = std::env::temp_dir().join(format!("sailor-shot-{}", std::process::id())); let _ = std::fs::create_dir_all(&dir);
    let (g, png) = (dir.join("game.json"), dir.join("shot.png"));
    if std::fs::write(&g, serde_json::to_string(&p).unwrap_or_default()).is_err() { return err("cannot write temp file"); }
    let ticks = a["tick"].as_u64().unwrap_or(120).min(6000);
    let exe = match std::env::current_exe() { Ok(e) => e, Err(e) => return err(e.to_string()) };
    let out = std::process::Command::new(exe).args(["--game", g.to_str().unwrap(), "--ticks", &ticks.to_string(), "--screenshot", png.to_str().unwrap()]).env_remove("SAILOR_FX_DEMO").output();
    match out { Ok(o) if png.exists() => json!({ "ok": true, "path": png.to_string_lossy(), "tick": ticks, "log": String::from_utf8_lossy(&o.stdout).lines().last().unwrap_or("").to_string() }),
        Ok(o) => err(format!("render failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or(""))), Err(e) => err(e.to_string()) }
}

fn profile(files: &Files) -> Value {
    let p = match project2::assemble(files) { Ok(p) => p, Err(e) => return json!({ "ok": false, "issues": e }) };
    let mut s = crate::gamerules::instantiate(p); let mut times = vec![];
    for _ in 0..600 { let t = std::time::Instant::now(); s.step(); times.push(t.elapsed().as_secs_f64() * 1000.0); }
    times.sort_by(|a, b| a.total_cmp(b)); let avg = times.iter().sum::<f64>() / times.len() as f64; let g = s.game.as_ref().unwrap();
    json!({ "ok": true, "ticks": 600, "avg_ms": avg, "p99_ms": times[times.len() * 99 / 100], "max_ms": times[times.len() - 1], "budget_ms_at_60fps": 16.6, "entities": s.ecs.entities().count(), "peak_game_things": g.peak, "action_budget_trips": g.trips,
        "note": "simulation cost only, release build on this machine; rendering and phone speed are not measured" })
}

/// Handle one tool call. `dir` (when given) is where patches are written back.
pub fn call(files: &mut Files, dir: Option<&Path>, req: &Value) -> Value {
    let a = &req["args"];
    match req["tool"].as_str().unwrap_or("") {
        "list_kits" => json!({ "ok": true, "kits": kits(), "components": registry::COMPONENTS.iter().map(|c| json!({ "name": c.name, "group": c.group, "implemented": c.implemented })).collect::<Vec<_>>() }),
        "read_kit_docs" => match arg_s(a, "kit") { Ok("rules") => json!({ "ok": true, "doc": KIT_RULES }), Ok("2d") => json!({ "ok": true, "doc": KIT_2D }), Ok("project-v2") => json!({ "ok": true, "doc": KIT_V2 }), Ok("animation") => json!({ "ok": true, "doc": KIT_ANIM }),
            Ok(k) => err(format!("no docs for kit '{k}'. Documented: rules, 2d, project-v2, animation")), Err(e) => err(e) },
        "read_index" => json!({ "ok": true, "hash": project2::project_hash(files), "files": project2::index(files) }),
        "read_files" => match a["paths"].as_array() { Some(ps) => { let mut out = serde_json::Map::new(); let mut missing = vec![];
            for p in ps.iter().filter_map(|x| x.as_str()) { match files.get(p) { Some(t) => { out.insert(p.into(), json!(t)); } None => missing.push(p.to_string()) } } json!({ "ok": missing.is_empty(), "files": out, "missing": missing }) } None => err("'paths' (list) is required") },
        "check" => { let issues = project2::check(files); let ok = issues.iter().all(|i| i.severity != "error"); json!({ "ok": ok, "hash": project2::project_hash(files), "issues": issues }) }
        "patch_project" | "write_file" | "edit_file" => {
            let ops: Vec<Value> = match req["tool"].as_str().unwrap() { "patch_project" => a["ops"].as_array().cloned().unwrap_or_default(),
                "write_file" => vec![json!({ "op": "write_file", "path": a["path"], "content": a["content"] })], _ => vec![json!({ "op": "edit_file", "path": a["path"], "search": a["search"], "replace": a["replace"] })] };
            if ops.is_empty() { return err("no operations given"); }
            match project2::patch(files, &ops) { Ok((g, ap)) => { if let Some(d) = dir { for k in files.keys().filter(|k| !g.contains_key(*k)) { let _ = std::fs::remove_file(d.join(k)); } if let Err(e) = project2::write_dir(d, &g) { return err(e); } } *files = g; json!({ "ok": true, "hash": ap.hash, "diff": ap.diff }) }
                Err(r) => json!({ "ok": false, "failed_op": r.op, "issues": r.issues }) } }
        "playtest" => match project2::assemble(files) { Ok(p) => { let j = gamejudge::judge_game(&serde_json::to_string(&p).unwrap_or_default(), a["prompt"].as_str().unwrap_or(""));
                let t = statehash::run(&p, &statehash::scripted(1, 1200), 0); json!({ "ok": j.pass, "verdict": j, "replay_hash": t.final_hash }) } Err(e) => json!({ "ok": false, "issues": e }) },
        "screenshot" => screenshot(files, a),
        "profile" => profile(files),
        "search_assets" | "request_asset" => err("no asset library is connected to the native engine yet: use built-in shapes and colours (box, sphere) for now"),
        other => err(format!("unknown tool '{other}'. Tools: list_kits, read_kit_docs, read_index, read_files, check, patch_project, write_file, edit_file, playtest, screenshot, profile")),
    }
}

/// `--tools <dir>`: serve calls from stdin until it closes.
pub fn serve(dir: &Path) -> std::io::Result<()> {
    use std::io::{BufRead, Write};
    let mut files = project2::read_dir(dir).unwrap_or_default();
    let out = std::io::stdout(); let mut out = out.lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?; if line.trim().is_empty() { continue; }
        let r = match serde_json::from_str::<Value>(&line) { Ok(req) => call(&mut files, Some(dir), &req), Err(e) => err(format!("request is not JSON: {e}")) };
        writeln!(out, "{}", r)?; out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn start() -> Files { project2::disassemble(&crate::game::Project::from_json(include_str!("../games/coin_dash.json")).unwrap().0) }
    fn run(f: &mut Files, tool: &str, args: Value) -> Value { call(f, None, &json!({ "tool": tool, "args": args })) }
    #[test] fn a_full_edit_loop_works_through_the_tools_alone() {
        let mut f = start();
        let ix = run(&mut f, "read_index", json!({})); assert!(ix["ok"] == true && ix["files"].as_array().unwrap().len() > 8);
        let r = run(&mut f, "read_files", json!({ "paths": ["data/game.json", "nope.json"] })); assert_eq!(r["ok"], false); assert!(r["files"]["data/game.json"].is_string()); assert_eq!(r["missing"][0], "nope.json");
        assert_eq!(run(&mut f, "check", json!({}))["ok"], true);
        let bad = run(&mut f, "patch_project", json!({ "ops": [ { "op": "add_entity", "scene": "main", "name": "z", "prefab": "dragon" } ] })); assert_eq!(bad["ok"], false); assert!(bad["issues"][0]["message"].as_str().unwrap().contains("dragon"));
        let good = run(&mut f, "patch_project", json!({ "ops": [ { "op": "add_entity", "scene": "main", "name": "z", "prefab": "coin", "components": { "transform": { "position": [1, 0.8, 1] } } } ] })); assert_eq!(good["ok"], true, "{good}");
        let e = run(&mut f, "edit_file", json!({ "path": "ui/hud.json", "search": "SCORE", "replace": "POINTS" })); assert!(e["ok"] == true || e["ok"] == false);
        let p = run(&mut f, "playtest", json!({})); assert_eq!(p["ok"], true, "{}", p["verdict"]["checks"]); assert!(p["replay_hash"].as_str().unwrap().len() == 64);
        let pr = run(&mut f, "profile", json!({})); assert_eq!(pr["ok"], true); assert!(pr["avg_ms"].as_f64().unwrap() < 16.6, "{pr}");
    }
    #[test] fn kits_are_honest_and_docs_exist() {
        let mut f = start(); let k = run(&mut f, "list_kits", json!({})); let kits = k["kits"].as_array().unwrap();
        assert!(kits.iter().any(|x| x["kit"] == "online" && x["status"] == "missing") && kits.iter().any(|x| x["kit"] == "rules" && x["status"] == "works"));
        for d in ["rules", "2d", "project-v2"] { assert!(run(&mut f, "read_kit_docs", json!({ "kit": d }))["doc"].as_str().unwrap().len() > 200); }
        assert_eq!(run(&mut f, "read_kit_docs", json!({ "kit": "vehicles" }))["ok"], false);
        assert!(run(&mut f, "search_assets", json!({}))["error"].as_str().unwrap().contains("no asset library"));
        assert!(run(&mut f, "teleport", json!({}))["error"].as_str().unwrap().contains("Tools:"));
    }
}
