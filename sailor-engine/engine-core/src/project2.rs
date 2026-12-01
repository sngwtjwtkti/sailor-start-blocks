//! Sailor Project v2: a game as a folder of small validated files, edited by atomic patch operations (spec sections 4 and 11).
//! This module is the folder format, the file index, `check`, `patch`, the project hash, and the converter to and from the
//! single-file contract (game.rs) that the runtime executes today. Scripts (`scripts/*.luau`) are stored and size-checked
//! but NOT run: the script language is decided by the bake-off, which is not done. Only one scene runs (the start scene).
use crate::{game::{Issue, Project}, registry};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

/// A project in memory: relative path -> file text. A folder on disk is just this written out.
pub type Files = BTreeMap<String, String>;
pub const MAX_FILE_BYTES: usize = 64_000; // "one file stays small enough for a single answer"
pub const MANIFEST: &str = "sailor.project.json";
const TOP_DIRS: [&str; 7] = ["scenes", "prefabs", "scripts", "kits", "data", "ui", "playtests"];

fn sha(s: &str) -> String { Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }
pub fn project_hash(f: &Files) -> String { let mut h = Sha256::new(); for (p, t) in f { h.update(p.as_bytes()); h.update([0]); h.update(t.as_bytes()); h.update([0]); } h.finalize().iter().map(|b| format!("{b:02x}")).collect() }

pub fn read_dir(dir: &Path) -> Result<Files, String> {
    fn walk(root: &Path, cur: &Path, out: &mut Files) -> Result<(), String> {
        for e in std::fs::read_dir(cur).map_err(|e| format!("{}: {e}", cur.display()))? { let e = e.map_err(|e| e.to_string())?; let p = e.path();
            if p.is_dir() { walk(root, &p, out)?; } else if let Ok(t) = std::fs::read_to_string(&p) { out.insert(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), t); } }
        Ok(())
    }
    let mut f = Files::new(); walk(dir, dir, &mut f)?; Ok(f)
}
pub fn write_dir(dir: &Path, f: &Files) -> Result<(), String> {
    for (p, t) in f { let full = dir.join(p); if let Some(par) = full.parent() { std::fs::create_dir_all(par).map_err(|e| e.to_string())?; } std::fs::write(&full, t).map_err(|e| e.to_string())?; }
    Ok(())
}
/// A safe relative path inside the project: no `..`, no absolute paths, no hidden or odd characters.
pub fn safe_path(p: &str) -> bool {
    !p.is_empty() && p.len() <= 120 && !p.starts_with('/') && !p.contains("..") && !p.contains("//") && !p.ends_with('/')
        && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.')) && !p.split('/').any(|s| s.starts_with('.'))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct IndexEntry { pub path: String, pub bytes: usize, pub sha256: String, pub summary: String }
/// What Claude reads first: the tree with sizes, hashes and a one-line summary per file (no model call).
pub fn index(f: &Files) -> Vec<IndexEntry> {
    f.iter().map(|(p, t)| { let v: Option<Value> = if p.ends_with(".json") { serde_json::from_str(t).ok() } else { None };
        let summary = match (&v, p.as_str()) {
            (Some(v), MANIFEST) => format!("project \"{}\", start scene {}", v["title"].as_str().unwrap_or("?"), v["start_scene"].as_str().unwrap_or("?")),
            (Some(v), _) if p.starts_with("scenes/") => format!("scene with {} entities", v["entities"].as_array().map(|a| a.len()).unwrap_or(0)),
            (Some(v), _) if p.starts_with("prefabs/") => format!("prefab, tags {:?}", v["tags"]),
            (Some(v), _) if p.starts_with("data/") => format!("data: {}", match v { Value::Array(a) => format!("{} items", a.len()), Value::Object(o) => format!("keys {}", o.keys().take(6).cloned().collect::<Vec<_>>().join(", ")), _ => "value".into() }),
            _ => t.lines().next().unwrap_or("").chars().take(60).collect() };
        IndexEntry { path: p.clone(), bytes: t.len(), sha256: sha(t)[..16].to_string(), summary } }).collect()
}

fn j<'a>(f: &'a Files, p: &str, issues: &mut Vec<Issue>) -> Option<Value> {
    let t = f.get(p)?; match serde_json::from_str::<Value>(t) { Ok(v) => Some(v), Err(e) => { issues.push(Issue::err(p, format!("not valid JSON: {e}"))); None } }
}

/// Everything wrong with a project, `path: message`, errors first. Includes a full assemble-and-validate through the runtime's own validator.
pub fn check(f: &Files) -> Vec<Issue> {
    let mut v: Vec<Issue> = vec![];
    for (p, t) in f {
        if !safe_path(p) { v.push(Issue::err(p, "unsafe file path")); continue; }
        let cap = if p.starts_with("data/animsrc/") { crate::animdata::MAX_SOURCE_B64 } else { MAX_FILE_BYTES };
        if t.len() > cap { v.push(Issue::err(p, format!("{} bytes; one file must stay under {cap}: split it", t.len()))); }
        let top = p.split('/').next().unwrap_or("");
        if p != MANIFEST && p != "assets.json" && !TOP_DIRS.contains(&top) { v.push(Issue::err(p, format!("files live in {} (or are {MANIFEST} / assets.json)", TOP_DIRS.join(", ")))); }
        if p.ends_with(".json") { if let Err(e) = serde_json::from_str::<Value>(t) { v.push(Issue::err(p, format!("not valid JSON: {e}"))); } }
        if top == "scripts" && !p.ends_with(".luau") && !p.ends_with(".lua") { v.push(Issue::err(p, "scripts end in .luau")); }
        if top == "scripts" { v.push(Issue::warn(p, "scripts are stored but not executed yet: the script language is still being chosen")); }
    }
    let Some(m) = j(f, MANIFEST, &mut v) else { if !f.contains_key(MANIFEST) { v.push(Issue::err(MANIFEST, "missing: every project has a manifest")); } return sorted(v) };
    for k in ["id", "title", "start_scene"] { if m[k].as_str().map_or(true, |s| s.is_empty()) { v.push(Issue::err(format!("{MANIFEST}.{k}"), "required text")); } }
    if m["sailor"] != 2 { v.push(Issue::err(format!("{MANIFEST}.sailor"), "must be 2 (Sailor Project v2)")); }
    let start = m["start_scene"].as_str().unwrap_or("");
    let scene_path = format!("scenes/{start}.json");
    if !f.contains_key(&scene_path) { v.push(Issue::err(&scene_path, format!("start scene \"{start}\" does not exist"))); }
    let prefabs: BTreeSet<&str> = f.keys().filter_map(|p| p.strip_prefix("prefabs/").and_then(|x| x.strip_suffix(".json"))).collect();
    for (p, _) in f.iter().filter(|(p, _)| p.starts_with("scenes/")) {
        let Some(s) = j(f, p, &mut vec![]) else { continue };
        let ents = s["entities"].as_array().cloned().unwrap_or_default(); let mut names = BTreeSet::new();
        for (i, e) in ents.iter().enumerate() {
            let at = format!("{p}.entities[{i}]");
            let Some(name) = e["name"].as_str().filter(|n| !n.is_empty()) else { v.push(Issue::err(format!("{at}.name"), "every entity has a name")); continue };
            if !names.insert(name.to_string()) { v.push(Issue::err(format!("{at}.name"), format!("duplicate entity name '{name}'"))); }
            if let Some(pf) = e["prefab"].as_str() { if !prefabs.contains(pf) { v.push(Issue::err(format!("{at}.prefab"), format!("no file prefabs/{pf}.json. Prefabs: {}", prefabs.iter().cloned().collect::<Vec<_>>().join(", ")))); } }
            if let Some(par) = e["parent"].as_str() { if !ents.iter().any(|x| x["name"] == par) { v.push(Issue::err(format!("{at}.parent"), format!("parent '{par}' is not an entity in this scene"))); } }
            if let Some(c) = e["components"].as_object() { for (cn, cv) in c {
                let Some(def) = registry::find(cn) else { v.push(Issue::err(format!("{at}.components.{cn}"), format!("unknown component. Known: {}", registry::COMPONENTS.iter().map(|c| c.name).collect::<Vec<_>>().join(", ")))); continue };
                if !def.implemented { v.push(Issue::warn(format!("{at}.components.{cn}"), format!("'{cn}' is part of the v2 design but no engine system runs it yet"))); }
                if let Some(o) = cv.as_object() { for (fname, fv) in o { match def.fields.iter().find(|x| x.name == fname) {
                    Some(fd) => if !registry::type_ok(fd.ty, fv) { v.push(Issue::err(format!("{at}.components.{cn}.{fname}"), format!("expected {:?}", fd.ty))); },
                    None if !def.fields.is_empty() => v.push(Issue::err(format!("{at}.components.{cn}.{fname}"), format!("unknown field. Fields: {}", def.fields.iter().map(|x| x.name).collect::<Vec<_>>().join(", ")))),
                    None => {} } } } else { v.push(Issue::err(format!("{at}.components.{cn}"), "must be an object")); }
            } }
        }
        // parent cycles
        for e in &ents { let mut cur = e["name"].as_str().unwrap_or(""); let mut n = 0; while let Some(par) = ents.iter().find(|x| x["name"] == cur).and_then(|x| x["parent"].as_str()) { cur = par; n += 1; if n > ents.len() { v.push(Issue::err(format!("{p}"), format!("parent cycle through '{}'", e["name"].as_str().unwrap_or("?")))); break; } } }
    }
    // The strongest check: hand the assembled game to the runtime's own validator.
    if v.iter().all(|i| i.severity != "error") { match assemble(f) { Ok(_) => {}, Err(e) => v.extend(e) } }
    sorted(v)
}
fn sorted(mut v: Vec<Issue>) -> Vec<Issue> { v.sort_by_key(|i| i.severity != "error"); v }

/// Build the single-file game the runtime executes from the folder's pieces.
pub fn assemble(f: &Files) -> Result<Project, Vec<Issue>> {
    let mut iss = vec![]; let m = j(f, MANIFEST, &mut iss).ok_or_else(|| vec![Issue::err(MANIFEST, "missing or invalid")])?;
    let start = m["start_scene"].as_str().unwrap_or("main");
    let scene = j(f, &format!("scenes/{start}.json"), &mut iss).ok_or_else(|| vec![Issue::err(format!("scenes/{start}.json"), "missing or invalid")])?;
    let mut o = Map::new();
    o.insert("sailor".into(), json!(1)); o.insert("name".into(), m["title"].clone()); if !m["description"].is_null() { o.insert("description".into(), m["description"].clone()); } if !m["seed"].is_null() { o.insert("seed".into(), m["seed"].clone()); }
    for k in ["world", "player"] { if !scene[k].is_null() { o.insert(k.into(), scene[k].clone()); } }
    let mut templates = Map::new();
    for (p, t) in f { if let Some(id) = p.strip_prefix("prefabs/").and_then(|x| x.strip_suffix(".json")) { templates.insert(id.to_string(), serde_json::from_str(t).unwrap_or(Value::Null)); } }
    o.insert("templates".into(), Value::Object(templates));
    let objects: Vec<Value> = scene["entities"].as_array().cloned().unwrap_or_default().iter().filter(|e| e["prefab"].is_string()).map(|e| {
        let at = e["components"]["transform"]["position"].clone(); let mut p = Map::new();
        p.insert("template".into(), e["prefab"].clone()); p.insert("at".into(), if at.is_null() { json!([0, 0, 0]) } else { at });
        if !e["count"].is_null() { p.insert("count".into(), e["count"].clone()); } if !e["spacing"].is_null() { p.insert("spacing".into(), e["spacing"].clone()); } Value::Object(p) }).collect();
    o.insert("objects".into(), Value::Array(objects));
    for (file, key) in [("data/vars.json", "vars"), ("data/rules.json", "rules"), ("data/machines.json", "machines"), ("data/spawners.json", "spawners"), ("data/strings.json", "strings")] { if let Some(v) = j(f, file, &mut iss) { o.insert(key.into(), v); } }
    if let Some(Value::Object(g)) = j(f, "data/game.json", &mut iss) { for (k, v) in g { o.insert(k, v); } }
    if let Some(mut a) = j(f, "data/animation.json", &mut iss) {
        let mut src = Map::new();
        for (path, text) in f { if let Some(k) = path.strip_prefix("data/animsrc/").and_then(|x| x.strip_suffix(".b64")) { src.insert(k.to_string(), Value::String(text.trim().to_string())); } }
        if !src.is_empty() { a["sources"] = Value::Object(src); }
        o.insert("animation".into(), a);
    }
    if let Some(Value::Object(u)) = j(f, "ui/hud.json", &mut iss) { for (k, v) in u { o.insert(k, v); } }
    if !iss.is_empty() { return Err(iss); }
    Project::from_json(&Value::Object(o).to_string()).map(|x| x.0)
}

/// The deterministic converter: single-file game -> project folder. `assemble(disassemble(p))` gives `p` back.
pub fn disassemble(p: &Project) -> Files {
    let v = serde_json::to_value(p).unwrap(); let mut f = Files::new();
    let pretty = |x: &Value| serde_json::to_string_pretty(x).unwrap() + "\n";
    let id: String = p.name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>().split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    f.insert(MANIFEST.into(), pretty(&json!({ "sailor": 2, "id": if id.is_empty() { "game".into() } else { id }, "title": p.name, "description": p.description, "seed": p.seed,
        "platforms": ["web", "android", "desktop"], "start_scene": "main", "style_dna": null, "min_engine": env!("CARGO_PKG_VERSION"), "kits": ["character-movement", "rules"] })));
    for (n, t) in v["templates"].as_object().unwrap() { f.insert(format!("prefabs/{n}.json"), pretty(t)); }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let ents: Vec<Value> = v["objects"].as_array().unwrap().iter().map(|o| { let t = o["template"].as_str().unwrap(); let n = seen.entry(t.to_string()).or_insert(0); *n += 1;
        json!({ "name": format!("{t}_{n}"), "prefab": t, "components": { "transform": { "position": o["at"] } }, "count": o["count"], "spacing": o["spacing"] }) }).collect();
    f.insert("scenes/main.json".into(), pretty(&json!({ "world": v["world"], "player": v["player"], "entities": ents })));
    f.insert("data/vars.json".into(), pretty(&v["vars"])); f.insert("data/rules.json".into(), pretty(&v["rules"])); f.insert("data/machines.json".into(), pretty(&v["machines"]));
    f.insert("data/spawners.json".into(), pretty(&v["spawners"])); f.insert("data/strings.json".into(), pretty(&v["strings"]));
    f.insert("data/game.json".into(), pretty(&json!({ "win_when": v["win_when"], "lose_when": v["lose_when"], "time_limit": v["time_limit"], "bot": v["bot"] })));
    if let Some(a) = v.get("animation").filter(|a| a.is_object()) {
        let mut a = a.clone(); let src = a.as_object_mut().and_then(|o| o.remove("sources"));
        f.insert("data/animation.json".into(), pretty(&a));
        if let Some(Value::Object(s)) = src { for (k, b) in s { f.insert(format!("data/animsrc/{k}.b64"), b.as_str().unwrap_or("").to_string() + "\n"); } }
    }
    f.insert("ui/hud.json".into(), pretty(&json!({ "hud": v["hud"], "objective": v["objective"] })));
    f.insert("assets.json".into(), pretty(&json!({ "assets": [] })));
    f
}

// ------------------------------------------------------------------ patches
#[derive(Serialize, Debug, PartialEq)]
pub struct Change { pub path: String, pub change: &'static str, pub lines_added: usize, pub lines_removed: usize }
#[derive(Serialize, Debug)]
pub struct Applied { pub hash: String, pub diff: Vec<Change> }
#[derive(Serialize, Debug)]
pub struct Rejected { pub op: usize, pub issues: Vec<Issue> }

fn scene_edit(files: &mut Files, scene: &str, op: usize, f: impl FnOnce(&mut Vec<Value>) -> Result<(), String>) -> Result<(), Rejected> {
    let path = format!("scenes/{scene}.json");
    let rej = |m: String| Rejected { op, issues: vec![Issue::err(path.clone(), m)] };
    let text = files.get(&path).ok_or_else(|| rej(format!("scene '{scene}' does not exist")))?;
    let mut v: Value = serde_json::from_str(text).map_err(|e| rej(format!("not valid JSON: {e}")))?;
    let mut ents = v["entities"].as_array().cloned().unwrap_or_default();
    f(&mut ents).map_err(rej)?; v["entities"] = Value::Array(ents);
    files.insert(path, serde_json::to_string_pretty(&v).unwrap() + "\n"); Ok(())
}
fn find_ent<'a>(ents: &'a mut [Value], name: &str) -> Result<&'a mut Value, String> { ents.iter_mut().find(|e| e["name"] == name).ok_or_else(|| format!("no entity named '{name}'")) }

/// Apply one batch atomically: every op, then a full `check`; if anything is an error nothing changes and the issues come back.
pub fn patch(files: &Files, ops: &[Value]) -> Result<(Files, Applied), Rejected> {
    let mut f = files.clone();
    for (i, o) in ops.iter().enumerate() {
        let bad = |m: String| Rejected { op: i, issues: vec![Issue::err(format!("ops[{i}]"), m)] };
        let s = |k: &str| o[k].as_str().map(String::from).ok_or_else(|| bad(format!("'{k}' (text) is required")));
        match o["op"].as_str().unwrap_or("") {
            "write_file" => { let (p, c) = (s("path")?, s("content")?); if !safe_path(&p) { return Err(bad(format!("unsafe path '{p}'"))); } f.insert(p, c); }
            "edit_file" => { let (p, a, b) = (s("path")?, s("search")?, s("replace")?); let t = f.get(&p).ok_or_else(|| bad(format!("no file '{p}'")))?;
                match t.matches(&a).count() { 1 => { let n = t.replacen(&a, &b, 1); f.insert(p, n); } 0 => return Err(bad(format!("search text not found in {p}"))), n => return Err(bad(format!("search text found {n} times in {p}: include more surrounding text"))) } }
            "delete_file" => { let p = s("path")?; if f.remove(&p).is_none() { return Err(bad(format!("no file '{p}'"))); } }
            "add_asset" => { let mut a: Value = serde_json::from_str(f.get("assets.json").map(String::as_str).unwrap_or("{\"assets\":[]}")).map_err(|e| bad(e.to_string()))?;
                for k in ["id", "source", "license", "sha256"] { if o[k].as_str().map_or(true, str::is_empty) { return Err(bad(format!("an asset needs '{k}': untagged assets are rejected"))); } }
                a["assets"].as_array_mut().ok_or_else(|| bad("assets.json is malformed".into()))?.push(json!({ "id": o["id"], "source": o["source"], "license": o["license"], "sha256": o["sha256"] })); f.insert("assets.json".into(), serde_json::to_string_pretty(&a).unwrap() + "\n"); }
            "add_entity" => { let (sc, name) = (s("scene")?, s("name")?); let mut e = json!({ "name": name }); for k in ["prefab", "parent", "components", "count", "spacing"] { if !o[k].is_null() { e[k] = o[k].clone(); } }
                scene_edit(&mut f, &sc, i, |ents| { if ents.iter().any(|x| x["name"] == name) { return Err(format!("entity '{name}' already exists")); } ents.push(e); Ok(()) })?; }
            "set_component" => { let (sc, en, cn) = (s("scene")?, s("entity")?, s("component")?); let val = o["value"].clone();
                scene_edit(&mut f, &sc, i, |ents| { let e = find_ent(ents, &en)?; if !e["components"].is_object() { e["components"] = json!({}); }
                    match (e["components"][&cn].as_object_mut(), val.as_object()) { (Some(cur), Some(new)) => for (k, v) in new { cur.insert(k.clone(), v.clone()); }, _ => { e["components"][&cn] = val; } } Ok(()) })?; }
            "remove_component" => { let (sc, en, cn) = (s("scene")?, s("entity")?, s("component")?);
                scene_edit(&mut f, &sc, i, |ents| { let e = find_ent(ents, &en)?; if e["components"].as_object_mut().and_then(|c| c.remove(&cn)).is_none() { return Err(format!("'{en}' has no component '{cn}'")); } Ok(()) })?; }
            "move_entity" => { let (sc, en) = (s("scene")?, s("entity")?); let at = o["to"].clone(); if !registry::type_ok(registry::Ty::Vec3, &at) { return Err(bad("'to' must be [x, y, z]".into())); }
                scene_edit(&mut f, &sc, i, |ents| { let e = find_ent(ents, &en)?; if !e["components"].is_object() { e["components"] = json!({}); } e["components"]["transform"]["position"] = at; Ok(()) })?; }
            "delete_entity" => { let (sc, en) = (s("scene")?, s("entity")?);
                scene_edit(&mut f, &sc, i, |ents| { let n = ents.len(); ents.retain(|x| x["name"] != en); if ents.len() == n { return Err(format!("no entity named '{en}'")); } for x in ents.iter_mut() { if x["parent"] == en { x.as_object_mut().unwrap().remove("parent"); } } Ok(()) })?; }
            other => return Err(bad(format!("unknown op '{other}'. Ops: write_file, edit_file, delete_file, add_asset, add_entity, set_component, remove_component, move_entity, delete_entity"))),
        }
    }
    let errs: Vec<Issue> = check(&f).into_iter().filter(|x| x.severity == "error").collect();
    // Only problems the patch introduced block it: a project that was already broken can still be repaired step by step.
    let before: BTreeSet<String> = check(files).into_iter().filter(|x| x.severity == "error").map(|x| format!("{}: {}", x.path, x.message)).collect();
    let new: Vec<Issue> = errs.into_iter().filter(|x| !before.contains(&format!("{}: {}", x.path, x.message))).collect();
    if !new.is_empty() { return Err(Rejected { op: ops.len(), issues: new }); }
    let mut diff = vec![];
    for p in files.keys().chain(f.keys()).collect::<BTreeSet<_>>() {
        match (files.get(p), f.get(p)) {
            (None, Some(n)) => diff.push(Change { path: p.clone(), change: "added", lines_added: n.lines().count(), lines_removed: 0 }),
            (Some(o), None) => diff.push(Change { path: p.clone(), change: "removed", lines_added: 0, lines_removed: o.lines().count() }),
            (Some(o), Some(n)) if o != n => { let (ol, nl): (BTreeSet<_>, BTreeSet<_>) = (o.lines().collect(), n.lines().collect()); diff.push(Change { path: p.clone(), change: "modified", lines_added: nl.difference(&ol).count(), lines_removed: ol.difference(&nl).count() }); }
            _ => {}
        }
    }
    let hash = project_hash(&f); Ok((f, Applied { hash, diff }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn proj(n: &str) -> Project { Project::from_json(match n { "coin" => include_str!("../games/coin_dash.json"), "slime" => include_str!("../games/slime_arena.json"), _ => include_str!("../games/key_and_door.json") }).unwrap().0 }
    fn errors(f: &Files) -> Vec<String> { check(f).into_iter().filter(|i| i.severity == "error").map(|i| format!("{}: {}", i.path, i.message)).collect() }

    #[test] fn the_converter_is_lossless_and_the_converted_game_replays_identically() {
        for n in ["coin", "slime", "key"] {
            let p = proj(n); let files = disassemble(&p); assert!(errors(&files).is_empty(), "{n}: {:?}", errors(&files));
            let back = assemble(&files).unwrap_or_else(|e| panic!("{n}: {e:?}"));
            assert_eq!(serde_json::to_value(&p).unwrap(), serde_json::to_value(&back).unwrap(), "{n}: the folder must describe exactly the same game");
            let r = crate::statehash::scripted(9, 3000);
            assert_eq!(crate::statehash::run(&p, &r, 0), crate::statehash::run(&back, &r, 0), "{n}: replay parity");
        }
    }
    #[test] fn conversion_is_deterministic_and_files_stay_small() {
        let a = disassemble(&proj("slime")); let b = disassemble(&proj("slime")); assert_eq!(a, b); assert_eq!(project_hash(&a), project_hash(&b));
        assert!(a.values().all(|t| t.len() < MAX_FILE_BYTES)); assert!(a.contains_key("prefabs/slime.json") || a.keys().any(|k| k.starts_with("prefabs/")));
    }
    #[test] fn the_index_summarises_every_file_without_a_model() {
        let ix = index(&disassemble(&proj("coin"))); assert!(ix.iter().any(|e| e.path == MANIFEST && e.summary.contains("Coin Dash"))); assert!(ix.iter().any(|e| e.path == "scenes/main.json" && e.summary.contains("entities")));
        assert!(ix.iter().all(|e| e.sha256.len() == 16 && e.bytes > 0));
    }
    #[test] fn check_explains_mistakes_with_paths() {
        let mut f = disassemble(&proj("coin")); f.insert("scenes/main.json".into(), r#"{"entities":[{"name":"a","prefab":"nope"},{"name":"a"},{"name":"b","parent":"zzz","components":{"health":{"max":"lots"},"warp_drive":{}, "vehicle":{}, "transform":{"colour":1}}}]}"#.into());
        let e = errors(&f).join("\n"); for want in ["duplicate entity name 'a'", "no file prefabs/nope.json", "parent 'zzz'", "health.max", "unknown component", "unknown field"] { assert!(e.contains(want), "missing '{want}' in\n{e}"); }
        assert!(check(&f).iter().any(|i| i.severity == "warning" && i.message.contains("no engine system runs it")), "unimplemented components are called out");
        let mut g = disassemble(&proj("coin")); g.insert("stray.txt".into(), "x".into()); g.insert("data/big.json".into(), format!("[{}0]", "0,".repeat(40_000))); g.insert("../evil.json".into(), "{}".into());
        let e = errors(&g).join("\n"); assert!(e.contains("unsafe file path") && e.contains("must stay under") && e.contains("files live in"), "{e}");
        assert!(errors(&Files::new()).iter().any(|m| m.contains("missing: every project has a manifest")));
    }
    #[test] fn a_cycle_of_parents_is_found() {
        let mut f = disassemble(&proj("coin")); f.insert("scenes/main.json".into(), r#"{"entities":[{"name":"a","parent":"b"},{"name":"b","parent":"a"}]}"#.into());
        assert!(errors(&f).iter().any(|m| m.contains("parent cycle")));
    }
    #[test] fn patch_operations_edit_by_name_and_return_a_hash_and_diff() {
        let f = disassemble(&proj("coin"));
        let ops = vec![ json!({ "op": "add_entity", "scene": "main", "name": "bonus_coin", "prefab": "coin", "components": { "transform": { "position": [1, 0.8, 1] } } }),
                        json!({ "op": "move_entity", "scene": "main", "entity": "bonus_coin", "to": [2, 0.8, 2] }),
                        json!({ "op": "edit_file", "path": "data/game.json", "search": "\"time_limit\"", "replace": "\"time_limit\"" }) ];
        let (g, a) = patch(&f, &ops).unwrap_or_else(|r| panic!("{r:?}"));
        assert_ne!(a.hash, project_hash(&f)); assert_eq!(a.hash, project_hash(&g)); assert!(a.diff.iter().any(|c| c.path == "scenes/main.json" && c.change == "modified"));
        let p = assemble(&g).unwrap(); assert_eq!(p.objects.len(), proj("coin").objects.len() + 1);
        assert!(g["scenes/main.json"].contains("[\n            2.0,") || g["scenes/main.json"].contains("2.0"), "moved");
        // set_component merges fields; remove_component removes
        let (g2, _) = patch(&g, &[json!({ "op": "set_component", "scene": "main", "entity": "bonus_coin", "component": "health", "value": { "max": 10 } }), json!({ "op": "set_component", "scene": "main", "entity": "bonus_coin", "component": "health", "value": { "current": 5 } })]).unwrap();
        assert!(g2["scenes/main.json"].contains("\"max\": 10") && g2["scenes/main.json"].contains("\"current\": 5"));
        let (g3, _) = patch(&g2, &[json!({ "op": "remove_component", "scene": "main", "entity": "bonus_coin", "component": "health" }), json!({ "op": "delete_entity", "scene": "main", "entity": "bonus_coin" })]).unwrap();
        assert_eq!(assemble(&g3).unwrap().objects.len(), proj("coin").objects.len());
    }
    #[test] fn a_bad_batch_changes_nothing_and_says_why() {
        let f = disassemble(&proj("coin")); let before = project_hash(&f);
        let r = patch(&f, &[json!({ "op": "add_entity", "scene": "main", "name": "ok1", "prefab": "coin" }), json!({ "op": "add_entity", "scene": "main", "name": "bad", "prefab": "dragon" })]).unwrap_err();
        assert!(r.issues.iter().any(|i| i.message.contains("no file prefabs/dragon.json")), "{r:?}"); assert_eq!(before, project_hash(&f));
        for (op, want) in [ (json!({ "op": "teleport" }), "unknown op"), (json!({ "op": "delete_entity", "scene": "main", "entity": "ghost" }), "no entity named 'ghost'"), (json!({ "op": "write_file", "path": "../x", "content": "" }), "unsafe path"),
                            (json!({ "op": "edit_file", "path": "ui/hud.json", "search": "zzz-not-there", "replace": "" }), "not found"), (json!({ "op": "edit_file", "path": "data/vars.json", "search": "\"", "replace": "'" }), "found"),
                            (json!({ "op": "add_asset", "id": "tree" }), "untagged assets are rejected") ] {
            let r = patch(&f, &[op]).unwrap_err(); assert!(r.issues[0].message.contains(want), "{want}: {r:?}"); }
        let (g, _) = patch(&f, &[json!({ "op": "add_asset", "id": "tree.glb", "source": "kenney", "license": "CC0", "sha256": "ab12" })]).unwrap(); assert!(g["assets.json"].contains("kenney"));
    }
    #[test] fn an_already_broken_project_can_be_repaired_one_patch_at_a_time() {
        let mut f = disassemble(&proj("coin")); f.insert("data/rules.json".into(), "{ nope".into());
        assert!(!errors(&f).is_empty());
        let (g, _) = patch(&f, &[json!({ "op": "write_file", "path": "data/rules.json", "content": "[]" })]).unwrap_or_else(|r| panic!("{r:?}")); assert!(errors(&g).iter().all(|m| !m.contains("not valid JSON")));
    }
    #[test] fn folders_round_trip_through_disk() {
        let d = std::env::temp_dir().join(format!("sailor-p2-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d);
        let f = disassemble(&proj("key")); write_dir(&d, &f).unwrap(); assert_eq!(read_dir(&d).unwrap(), f); let _ = std::fs::remove_dir_all(&d);
    }

    #[test] fn animation_and_mocap_sources_survive_the_folder_round_trip() {
        let mut v: Value = serde_json::from_str(include_str!("../breadth/visible/ledge_hopper_animated.json")).unwrap();
        v["animation"]["sources"] = json!({ "hero": crate::gltfanim::b64_encode(&crate::gltfanim::tests::mixamo_like()) });
        v["animation"]["clips"]["kick"] = json!({ "gltf": "hero", "clip": "Kick" });
        let (p, _) = Project::from_json(&v.to_string()).unwrap_or_else(|e| panic!("{e:?}"));
        let f = disassemble(&p);
        assert!(f.contains_key("data/animation.json") && f.contains_key("data/animsrc/hero.b64"));
        assert!(!f["data/animation.json"].contains("sources"), "binary data lives in its own file");
        assert!(check(&f).iter().all(|i| i.severity != "error"), "{:?}", check(&f));
        let back = assemble(&f).unwrap(); assert_eq!(serde_json::to_value(&back).unwrap(), serde_json::to_value(&p).unwrap());
        // a corrupt source is a clear error, not a crash
        let mut bad = f.clone(); bad.insert("data/animsrc/hero.b64".into(), "AAAA".into());
        assert!(check(&bad).iter().any(|i| i.message.contains("animation.sources.hero") || i.path.contains("animation")), "{:?}", check(&bad));
    }
}
