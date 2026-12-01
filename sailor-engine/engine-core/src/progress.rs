//! Player progress: save slots, autosave rotation, corruption recovery, and cloud sync with conflict handling.
//! Built on save.rs (versioned, checksummed, atomic). What is stored is the game's own state (see GameRuntime::snapshot),
//! never personal data: the account id is hashed before it becomes a folder name.
//! Honest limits: the cloud side is a trait with a folder-backed implementation (tested); an HTTP backend must implement `CloudStore`.
//! Checksums catch damage and casual edits, not a determined cheater: anything that ranks players must be verified server-side.
use crate::{game::Project, gamerules::{instantiate, Status}, save::SaveFormat, sim::Sim};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

pub const MAX_SAVE_BYTES: usize = 2_000_000;
pub const AUTOSAVES: usize = 3;

pub fn format() -> SaveFormat { SaveFormat::new(vec![]) }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
/// Identifies a game's content, so a save can say "this was made for another version".
pub fn fingerprint(p: &Project) -> String { hex(&Sha256::digest(serde_json::to_string(p).unwrap_or_default().as_bytes()))[..16].to_string() }
fn safe_name(s: &str) -> String { let n: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(48).collect(); if n.is_empty() { "game".into() } else { n } }
fn user_dir(account: &str) -> String { hex(&Sha256::digest(account.as_bytes()))[..20].to_string() }

/// The data a save file holds.
pub fn capture(p: &Project, sim: &Sim, now: u64) -> Value {
    let g = sim.game.as_ref().expect("a data-driven game is running");
    json!({ "game": p.name, "fingerprint": fingerprint(p), "saved_at": now, "play_seconds": g.elapsed, "score": sim.score,
            "finished": g.status != Status::Playing, "state": g.snapshot(sim) })
}

#[derive(Debug, PartialEq)]
pub enum Loaded { Exact, OtherVersion }
/// Start the game and put a save back into it. A save from another version of the game still loads (restore drops what no longer fits).
pub fn apply(p: &Project, data: &Value) -> Result<(Sim, Loaded), String> {
    if data["game"].as_str() != Some(p.name.as_str()) { return Err(format!("this save is for \"{}\", not \"{}\"", data["game"].as_str().unwrap_or("?"), p.name)); }
    let mut sim = instantiate(p.clone());
    let mut g = sim.game.take().ok_or("no game")?;
    let r = g.restore(&mut sim, &data["state"]); sim.game = Some(g); r?;
    Ok((sim, if data["fingerprint"].as_str() == Some(fingerprint(p).as_str()) { Loaded::Exact } else { Loaded::OtherVersion }))
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotInfo { pub slot: String, pub saved_at: u64, pub play_seconds: f64, pub score: u64, pub finished: bool, pub ok: bool }

/// A player's save folder for one game: `slot1`..`slotN` chosen by the player, plus rotating autosaves.
pub struct Slots { dir: PathBuf, fmt: SaveFormat }
impl Slots {
    pub fn new(root: &Path, account: &str, game: &str) -> std::io::Result<Self> { let dir = root.join(user_dir(account)).join(safe_name(game)); fs::create_dir_all(&dir)?; Ok(Self { dir, fmt: format() }) }
    fn path(&self, slot: &str) -> PathBuf { self.dir.join(format!("{}.json", safe_name(slot))) }
    pub fn save(&self, slot: &str, data: &Value) -> Result<(), String> {
        if data.to_string().len() > MAX_SAVE_BYTES { return Err("save is too large".into()); }
        let path = self.path(slot);
        if path.exists() { let _ = fs::copy(&path, path.with_extension("bak")); } // keep the previous good copy
        self.fmt.write(&path, data).map_err(|e| e.to_string())
    }
    /// Newest autosave becomes `auto0`; older ones shift to `auto1`, `auto2`; the oldest is dropped.
    pub fn autosave(&self, data: &Value) -> Result<(), String> {
        for i in (0..AUTOSAVES - 1).rev() { let (a, b) = (self.path(&format!("auto{i}")), self.path(&format!("auto{}", i + 1))); if a.exists() { let _ = fs::rename(&a, &b); } }
        self.save("auto0", data)
    }
    /// Read a slot; if the file is damaged, fall back to its `.bak`, and say so.
    pub fn load(&self, slot: &str) -> Result<(Value, bool), String> {
        let path = self.path(slot);
        match self.fmt.read(&path) {
            Ok(v) => Ok((v, false)),
            Err(e) => match self.fmt.read(&path.with_extension("bak")) { Ok(v) => Ok((v, true)), Err(_) => Err(e) },
        }
    }
    pub fn list(&self) -> Vec<SlotInfo> {
        let mut out = vec![];
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let p = e.path(); if p.extension().and_then(|x| x.to_str()) != Some("json") || p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.ends_with(".conflict") || s == "sync_state") { continue; }
            let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            match self.load(&name) { Ok((v, _)) => out.push(SlotInfo { slot: name, saved_at: v["saved_at"].as_u64().unwrap_or(0), play_seconds: v["play_seconds"].as_f64().unwrap_or(0.0), score: v["score"].as_u64().unwrap_or(0), finished: v["finished"].as_bool().unwrap_or(false), ok: true }),
                       Err(_) => out.push(SlotInfo { slot: name, saved_at: 0, play_seconds: 0.0, score: 0, finished: false, ok: false }) }
        }
        out.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then(a.slot.cmp(&b.slot))); out
    }
    /// "Continue": the newest save that is not damaged.
    pub fn latest_valid(&self) -> Option<(String, Value)> { self.list().into_iter().filter(|s| s.ok).find_map(|s| self.load(&s.slot).ok().map(|(v, _)| (s.slot, v))) }
    pub fn delete(&self, slot: &str) { let p = self.path(slot); let _ = fs::remove_file(&p); let _ = fs::remove_file(p.with_extension("bak")); }
    fn raw(&self, slot: &str) -> Option<String> { fs::read_to_string(self.path(slot)).ok() }
    fn put_raw(&self, slot: &str, text: &str) -> std::io::Result<()> { let p = self.path(slot); let tmp = p.with_extension("tmp"); fs::write(&tmp, text)?; fs::rename(tmp, p) }
    fn sync_file(&self) -> PathBuf { self.dir.join("sync_state.json") }
    fn synced(&self) -> BTreeMap<String, [u64; 2]> { fs::read_to_string(self.sync_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
    fn set_synced(&self, m: &BTreeMap<String, [u64; 2]>) { let _ = fs::write(self.sync_file(), serde_json::to_string(m).unwrap_or_default()); }
}

// ---------------------------------------------------------------- cloud
pub trait CloudStore {
    /// Stored text and its revision (1, 2, 3 ... per slot).
    fn get(&self, account: &str, game: &str, slot: &str) -> Option<(String, u64)>;
    /// Store only if `expect` is the current revision (0 = must not exist): this is what prevents silent overwrites between devices.
    fn put(&self, account: &str, game: &str, slot: &str, text: &str, expect: u64) -> Result<u64, u64>;
    fn slots(&self, account: &str, game: &str) -> Vec<String>;
}
/// Folder-backed cloud: the same contract a real server must honour.
pub struct FolderCloud { root: PathBuf }
impl FolderCloud {
    pub fn new(root: &Path) -> Self { Self { root: root.to_path_buf() } }
    fn dir(&self, a: &str, g: &str) -> PathBuf { let d = self.root.join(user_dir(a)).join(safe_name(g)); let _ = fs::create_dir_all(&d); d }
}
impl CloudStore for FolderCloud {
    fn get(&self, a: &str, g: &str, slot: &str) -> Option<(String, u64)> {
        let d = self.dir(a, g); let t = fs::read_to_string(d.join(format!("{}.json", safe_name(slot)))).ok()?; let r = fs::read_to_string(d.join(format!("{}.rev", safe_name(slot)))).ok()?.trim().parse().ok()?; Some((t, r)) }
    fn put(&self, a: &str, g: &str, slot: &str, text: &str, expect: u64) -> Result<u64, u64> {
        if text.len() > MAX_SAVE_BYTES { return Err(u64::MAX); }
        let d = self.dir(a, g); let cur = self.get(a, g, slot).map(|x| x.1).unwrap_or(0);
        if cur != expect { return Err(cur); }
        let n = safe_name(slot); fs::write(d.join(format!("{n}.json")), text).map_err(|_| u64::MAX)?; fs::write(d.join(format!("{n}.rev")), (cur + 1).to_string()).map_err(|_| u64::MAX)?; Ok(cur + 1) }
    fn slots(&self, a: &str, g: &str) -> Vec<String> { fs::read_dir(self.dir(a, g)).into_iter().flatten().flatten().filter_map(|e| { let p = e.path(); (p.extension()?.to_str()? == "rev").then(|| p.file_stem()?.to_str().map(String::from)).flatten() }).collect() }
}

#[derive(Debug, Default, PartialEq)]
pub struct SyncReport { pub uploaded: Vec<String>, pub downloaded: Vec<String>, pub conflicts: Vec<String>, pub skipped_damaged: Vec<String> }
fn progress_of(text: &str) -> Option<f64> { let v: Value = serde_json::from_str(text).ok()?; format().decode(text).ok().map(|_| v["data"]["play_seconds"].as_f64().unwrap_or(0.0)) }

/// Two-way sync. For each slot: only one side changed since the last sync -> copy it across. Both changed -> a conflict: the
/// save with more play time stays in the slot on both sides, and the other one is kept next to it as `<slot>.conflict` so nothing is lost.
pub fn sync(local: &Slots, cloud: &dyn CloudStore, account: &str, game: &str) -> SyncReport {
    let mut rep = SyncReport::default(); let mut state = local.synced(); // slot -> [cloud revision at last sync, hash of local file at last sync]
    let mut names: Vec<String> = cloud.slots(account, game);
    for i in local.list() { if !i.slot.ends_with(".conflict") && !names.contains(&i.slot) { names.push(i.slot); } }
    names.sort(); names.dedup();
    for slot in names {
        let [last_rev, last_hash] = state.get(&slot).copied().unwrap_or([0, 0]);
        let mine = local.raw(&slot); let theirs = cloud.get(account, game, &slot);
        if mine.as_deref().is_some_and(|t| progress_of(t).is_none()) { rep.skipped_damaged.push(slot); continue; } // never upload a damaged file
        if theirs.as_ref().is_some_and(|(t, _)| progress_of(t).is_none()) { rep.skipped_damaged.push(slot); continue; }
        let mut done = |state: &mut BTreeMap<String, [u64; 2]>, rev: u64, text: &str| { state.insert(slot.clone(), [rev, short_hash(text)]); };
        match (mine, theirs) {
            (Some(m), None) => { if let Ok(r) = cloud.put(account, game, &slot, &m, 0) { done(&mut state, r, &m); rep.uploaded.push(slot); } }
            (None, Some((t, r))) => { if local.put_raw(&slot, &t).is_ok() { done(&mut state, r, &t); rep.downloaded.push(slot); } }
            (Some(m), Some((t, r))) => {
                if m == t { done(&mut state, r, &m); continue; }
                let (local_changed, cloud_changed) = (short_hash(&m) != last_hash, r != last_rev);
                match (local_changed, cloud_changed) {
                    (true, false) => { if let Ok(n) = cloud.put(account, game, &slot, &m, r) { done(&mut state, n, &m); rep.uploaded.push(slot); } }
                    (false, true) => { if local.put_raw(&slot, &t).is_ok() { done(&mut state, r, &t); rep.downloaded.push(slot); } }
                    _ => {
                        let (pm, pt) = (progress_of(&m).unwrap_or(0.0), progress_of(&t).unwrap_or(0.0));
                        let (keep, other) = if pm >= pt { (&m, &t) } else { (&t, &m) };
                        let _ = local.put_raw(&format!("{slot}.conflict"), other); let _ = local.put_raw(&slot, keep);
                        if let Ok(n) = cloud.put(account, game, &slot, keep, r) { done(&mut state, n, keep); }
                        rep.conflicts.push(slot);
                    }
                }
            }
            (None, None) => {}
        }
    }
    local.set_synced(&state); rep
}
fn short_hash(s: &str) -> u64 { let d = Sha256::digest(s.as_bytes()); u64::from_le_bytes(d[..8].try_into().unwrap()) }

#[cfg(test)]
mod tests {
    use super::*;
    fn proj(n: &str) -> Project { Project::from_json(match n { "coin" => include_str!("../games/coin_dash.json"), "slime" => include_str!("../games/slime_arena.json"), _ => include_str!("../games/key_and_door.json") }).unwrap().0 }
    fn tmp(tag: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("sailor-prog-{tag}-{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); d }
    fn play(s: &mut Sim, secs: f32) { for _ in 0..(secs / crate::sim::STEP as f32) as usize { s.step(); } }
    fn digest(s: &Sim) -> String { let g = s.game.as_ref().unwrap(); let p = s.player_pos(); format!("{:?}|{}|{:.2}|{:.2},{:.2}|{}|{}", g.status, s.score, g.elapsed, p.x, p.z, g.count("coin") + g.count("slime") + g.count("key"), g.rules_fired.iter().sum::<u32>()) }

    #[test] fn a_game_resumes_exactly_where_it_was_saved() {
        for name in ["coin", "slime", "key"] {
            let p = proj(name); let mut a = instantiate(p.clone()); play(&mut a, 6.0);
            let data = capture(&p, &a, 1000);
            let (mut b, how) = apply(&p, &data).unwrap(); assert_eq!(how, Loaded::Exact);
            assert_eq!(digest(&a), digest(&b), "{name}: state right after loading");
            play(&mut a, 8.0); play(&mut b, 8.0);
            let (da, db) = (digest(&a), digest(&b)); // physics is deterministic, but contact order may differ by ids: compare the game-level state
            let ga = a.game.as_ref().unwrap(); let gb = b.game.as_ref().unwrap();
            assert_eq!(ga.status, gb.status, "{name}: {da} vs {db}"); assert_eq!(a.score, b.score, "{name}: {da} vs {db}"); assert!((ga.elapsed - gb.elapsed).abs() < 0.01);
        }
    }
    #[test] fn the_hud_variables_and_machines_survive_the_round_trip() {
        let p = proj("key"); let mut a = instantiate(p.clone()); let key = a.game.as_ref().unwrap().positions(&a, "key")[0]; let pl = a.player.unwrap();
        a.ecs.transforms.get_mut(pl).unwrap().position = key; play(&mut a, 1.0);
        assert_eq!(a.game.as_ref().unwrap().var_now(&a, "has_key"), 1.0);
        let text = format().encode(&capture(&p, &a, 5)); let data = format().decode(&text).unwrap();
        let (b, _) = apply(&p, &data).unwrap(); assert_eq!(b.game.as_ref().unwrap().var_now(&b, "has_key"), 1.0); { let (x, y) = (a.game.as_ref().unwrap().hud(&a), b.game.as_ref().unwrap().hud(&b)); assert_eq!((x.lines, x.objective), (y.lines, y.objective)); }
        assert_eq!(b.game.as_ref().unwrap().count("key"), 0, "the picked-up key is not back");
    }
    #[test] fn a_save_from_an_edited_game_still_loads_and_a_save_for_another_game_is_refused() {
        let p = proj("coin"); let mut a = instantiate(p.clone()); play(&mut a, 4.0); let data = capture(&p, &a, 1);
        let mut v: Value = serde_json::from_str(include_str!("../games/coin_dash.json")).unwrap(); v["vars"]["bonus"] = json!(3); v["player"]["speed"] = json!(7.0); v["objects"].as_array_mut().unwrap().retain(|o| o["template"] != "guard");
        let Ok((edited, _)) = Project::from_json(&v.to_string()) else { panic!("edited game should be valid") };
        let (s, how) = apply(&edited, &data).unwrap(); assert_eq!(how, Loaded::OtherVersion); assert_eq!(s.game.as_ref().unwrap().var_now(&s, "bonus"), 3.0, "new variable gets its default"); assert!(s.game.as_ref().unwrap().count("coin") > 0 && s.game.as_ref().unwrap().count("guard") == 2, "saved guards come back with the save");
        assert!(apply(&proj("slime"), &data).err().unwrap().contains("not"));
    }
    #[test] fn hostile_or_garbled_state_cannot_break_a_load() {
        let p = proj("coin"); let mut a = instantiate(p.clone()); play(&mut a, 2.0); let good = capture(&p, &a, 1);
        for bad in [json!(null), json!([]), json!({ "ents": "x", "vars": 5, "player": [1e30, 0, 0], "health": 1e30, "timers": [1], "machines": 3, "rule_cd": [1, 2] }), json!({ "ents": [ { "template": "coin", "at": [f64::MAX, 0, 0] }, { "template": 5 }, 7 ], "player": [1, 2] })] {
            let mut d = good.clone(); d["state"] = bad; let r = apply(&p, &d); if let Ok((mut s, _)) = r { play(&mut s, 1.0); assert!(s.player_pos().is_finite()); assert!(s.health <= crate::sim::MAX_HEALTH); }
        }
    }
    #[test] fn slots_autosave_rotation_and_listing() {
        let root = tmp("slots"); let s = Slots::new(&root, "player@example.com", "Coin Dash").unwrap();
        for i in 0..5u64 { s.autosave(&json!({ "game": "x", "saved_at": 100 + i, "play_seconds": i as f64, "score": i })).unwrap(); }
        let l = s.list(); assert_eq!(l.len(), AUTOSAVES, "{l:?}"); assert_eq!(l[0].slot, "auto0"); assert_eq!(l[0].saved_at, 104); assert_eq!(l[2].saved_at, 102);
        s.save("slot1", &json!({ "saved_at": 500, "play_seconds": 9.0 })).unwrap(); assert_eq!(s.latest_valid().unwrap().0, "slot1");
        assert!(root.read_dir().unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("example")), "no account name on disk");
        assert!(Slots::new(&root, "x", "../../etc").unwrap().dir.starts_with(&root), "path traversal is neutralised");
        let big = json!({ "x": "a".repeat(MAX_SAVE_BYTES + 10) }); assert!(s.save("big", &big).is_err());
    }
    #[test] fn a_damaged_save_falls_back_to_its_backup_then_to_the_previous_slot() {
        let root = tmp("dmg"); let s = Slots::new(&root, "p", "g").unwrap();
        s.save("slot1", &json!({ "saved_at": 10, "n": 1 })).unwrap(); s.save("slot1", &json!({ "saved_at": 20, "n": 2 })).unwrap();
        let path = s.path("slot1"); let txt = fs::read_to_string(&path).unwrap(); fs::write(&path, txt.replace("20", "99")).unwrap(); // tampered
        let (v, used_backup) = s.load("slot1").unwrap(); assert!(used_backup && v["n"] == 1);
        fs::write(&path, "{ half a file").unwrap(); fs::remove_file(path.with_extension("bak")).unwrap();
        assert!(s.load("slot1").is_err()); assert!(s.list().iter().any(|i| i.slot == "slot1" && !i.ok));
        s.save("slot2", &json!({ "saved_at": 5, "n": 3 })).unwrap(); assert_eq!(s.latest_valid().unwrap().0, "slot2", "Continue skips the broken file");
    }
    #[test] fn cloud_sync_uploads_downloads_and_never_overwrites_silently() {
        let (r1, r2, rc) = (tmp("d1"), tmp("d2"), tmp("cloud")); let cloud = FolderCloud::new(&rc);
        let phone = Slots::new(&r1, "dave", "g").unwrap(); let tablet = Slots::new(&r2, "dave", "g").unwrap();
        phone.save("slot1", &json!({ "saved_at": 1, "play_seconds": 10.0 })).unwrap();
        let rep = sync(&phone, &cloud, "dave", "g"); assert_eq!(rep.uploaded, vec!["slot1"]);
        let rep = sync(&tablet, &cloud, "dave", "g"); assert_eq!(rep.downloaded, vec!["slot1"]); assert_eq!(tablet.load("slot1").unwrap().0["play_seconds"], 10.0);
        // tablet plays on; phone is unchanged: tablet's progress flows to the phone
        tablet.save("slot1", &json!({ "saved_at": 2, "play_seconds": 30.0 })).unwrap();
        assert_eq!(sync(&tablet, &cloud, "dave", "g").uploaded, vec!["slot1"]); let rep = sync(&phone, &cloud, "dave", "g"); assert_eq!(rep.downloaded, vec!["slot1"]); assert_eq!(phone.load("slot1").unwrap().0["play_seconds"], 30.0);
        // both sides play offline: conflict. The longer run stays, the other is kept.
        phone.save("slot1", &json!({ "saved_at": 3, "play_seconds": 50.0 })).unwrap(); tablet.save("slot1", &json!({ "saved_at": 3, "play_seconds": 40.0 })).unwrap();
        assert_eq!(sync(&phone, &cloud, "dave", "g").uploaded, vec!["slot1"]);
        let rep = sync(&tablet, &cloud, "dave", "g"); assert_eq!(rep.conflicts, vec!["slot1"], "{rep:?}");
        assert_eq!(tablet.load("slot1").unwrap().0["play_seconds"], 50.0, "the longer run wins the slot"); assert_eq!(tablet.load("slot1.conflict").unwrap().0["play_seconds"], 40.0, "the other is kept, not deleted");
        // a damaged local file is never uploaded over a good cloud copy
        fs::write(phone.path("slot1"), "garbage").unwrap(); let rep = sync(&phone, &cloud, "dave", "g"); assert_eq!(rep.skipped_damaged, vec!["slot1"]); assert!(cloud.get("dave", "g", "slot1").unwrap().0.contains("checksum"));
        // another account sees nothing
        assert!(cloud.slots("someone-else", "g").is_empty());
    }
    #[test] fn the_cloud_rejects_stale_writes() {
        let c = FolderCloud::new(&tmp("cas")); assert_eq!(c.put("a", "g", "s", "one", 0), Ok(1)); assert_eq!(c.put("a", "g", "s", "two", 0), Err(1)); assert_eq!(c.put("a", "g", "s", "two", 1), Ok(2));
        assert!(c.put("a", "g", "s", &"x".repeat(MAX_SAVE_BYTES + 1), 2).is_err());
    }
}
