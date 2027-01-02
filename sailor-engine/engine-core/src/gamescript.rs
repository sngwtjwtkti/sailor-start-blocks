//! Game scripts: real code inside a game file, for anything rules cannot say. The language is Rhai (small, like JavaScript without classes), written in pure
//! Rust, so a script runs the same on a desktop, a server and in the browser. Scripts are sandboxed: no files, no network, no clock, a hard limit on work per
//! tick, and every random number comes from the game's seed, so replays stay exact.
//!
//! A script may define `start()`, `tick(dt)`, `on_event(name)`, `on_touch(tag, thing)` (the player touched it), `on_death(tag, pos)`. `this` is the script's own memory and
//! lasts the whole game. Reading functions see the world as it was at the start of the call; commands happen right after it returns.
use glam::Vec3;
use rhai::{Array, Dynamic, Engine, Map, Scope, AST};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Debug)]
pub struct Thing { pub h: i64, pub template: String, pub tags: Vec<String>, pub pos: Vec3, pub vel: Vec3, pub health: f32, /// Where its nose points.
    pub facing: Vec3 }
#[derive(Clone, Debug, Default)]
pub struct World { pub things: Vec<Thing>, pub player: Vec3, pub player_vel: Vec3, pub facing: Vec3, pub health: f32, pub grounded: bool, pub time: f32, pub vars: BTreeMap<String, f64>, pub half: [f32; 2], pub seed: u64 }
#[derive(Clone, Debug)]
pub enum Cmd {
    Set(String, f64), Spawn { h: i64, template: String, at: Vec3, vel: Option<Vec3> }, Remove(i64), Damage(i64, f32), Velocity(i64, Vec3), Push(i64, Vec3), Place(i64, Vec3), Walk(i64, Vec3, f32), Stop(i64), Play(i64, String), Color(i64, [f32; 3]),
    /// A cannon shot's smoke and flame; a splash; a ship going down.
    Puff(Vec3, Vec3, f32), Splash(Vec3, f32), Sink(i64), Light(i64, f32), Thunder(f32), Tag(i64, String, bool), Burn(i64, f32),
    Explode { at: Vec3, radius: f32, push: f32, damage: f32 }, Message(String, f32), /// A person says something: speech bubble, moving lips, facing whoever they talk to.
    Say(i64, String, Option<f32>), /// A person's mood: smile -1..1, brows -1..1.
    Mood(i64, f32, f32), Emit(String), Sound(String), Shake(f32), Hurt(f32), Heal(f32), Teleport(Vec3), PushPlayer(Vec3), Win(String), Lose(String), Goto(String, String),
}
#[derive(Default)] struct Ctx { w: World, out: Vec<Cmd>, next: i64, rng: u64 }
type Shared = Rc<RefCell<Ctx>>;
const OPS: u64 = 400_000; const MAX_CMDS: usize = 2_000;

pub struct Script { engine: Engine, ast: AST, state: Dynamic, ctx: Shared, has: BTreeMap<String, usize>, /// The first failure stops the script; the game goes on and shows this.
    pub error: Option<String> }

fn f(x: &Dynamic) -> f32 { x.as_float().map(|v| v as f32).or_else(|_| x.as_int().map(|v| v as f32)).unwrap_or(0.0) }
fn v3(x: &Dynamic) -> Vec3 { if let Some(v) = x.clone().try_cast::<Vec3>() { v } else if let Ok(a) = x.as_array_ref() { Vec3::new(a.first().map_or(0.0, f), a.get(1).map_or(0.0, f), a.get(2).map_or(0.0, f)) } else { Vec3::ZERO } }

fn engine(ctx: &Shared) -> Engine {
    let mut e = Engine::new(); e.set_max_operations(OPS).set_max_call_levels(24).set_max_string_size(4096).set_max_array_size(4096).set_max_map_size(1024).set_max_expr_depths(96, 64); e.on_print(|_| {}).on_debug(|_, _, _| {});
    // vectors
    e.register_type_with_name::<Vec3>("Vec3").register_fn("vec", |x: Dynamic, y: Dynamic, z: Dynamic| Vec3::new(f(&x), f(&y), f(&z)));
    macro_rules! axis { ($n:literal, $k:ident) => { e.register_get($n, |v: &mut Vec3| v.$k as f64).register_set($n, |v: &mut Vec3, a: f64| v.$k = a as f32).register_set($n, |v: &mut Vec3, a: i64| v.$k = a as f32); } } axis!("x", x); axis!("y", y); axis!("z", z);
    e.register_fn("+", |a: Vec3, b: Vec3| a + b).register_fn("-", |a: Vec3, b: Vec3| a - b).register_fn("*", |a: Vec3, b: f64| a * b as f32).register_fn("*", |a: Vec3, b: i64| a * b as f32).register_fn("-", |a: Vec3| -a);
    e.register_fn("length", |a: &mut Vec3| a.length() as f64).register_fn("unit", |a: &mut Vec3| a.normalize_or_zero()).register_fn("flat", |a: &mut Vec3| Vec3::new(a.x, 0.0, a.z)).register_fn("dist", |a: Vec3, b: Vec3| a.distance(b) as f64).register_fn("to_string", |a: &mut Vec3| format!("{:.2}, {:.2}, {:.2}", a.x, a.y, a.z));
    e.register_fn("clamp", |x: Dynamic, a: Dynamic, b: Dynamic| f(&x).max(f(&a)).min(f(&b)) as f64).register_fn("lerp", |a: Dynamic, b: Dynamic, t: Dynamic| (f(&a) + (f(&b) - f(&a)) * f(&t)) as f64);
    // reading
    macro_rules! read { ($n:literal, |$c:ident $(, $a:ident : $t:ty)*| $b:expr) => { { let k = ctx.clone(); e.register_fn($n, move |$($a: $t),*| { let $c = k.borrow(); $b }); } } }
    read!("player", |c| c.w.player); read!("player_velocity", |c| c.w.player_vel); read!("facing", |c| c.w.facing); read!("health", |c| c.w.health as f64); read!("on_ground", |c| c.w.grounded); read!("time", |c| c.w.time as f64);
    read!("get", |c, n: &str| c.w.vars.get(n).copied().unwrap_or(0.0)); read!("half_size", |c| Vec3::new(c.w.half[0], 0.0, c.w.half[1]));
    read!("things", |c, tag: &str| c.w.things.iter().filter(|t| t.template == tag || t.tags.iter().any(|x| x == tag)).map(|t| Dynamic::from(t.h)).collect::<Array>()); read!("count", |c, tag: &str| c.w.things.iter().filter(|t| t.template == tag || t.tags.iter().any(|x| x == tag)).count() as i64);
    read!("alive", |c, h: i64| c.w.things.iter().any(|t| t.h == h)); read!("pos", |c, h: i64| c.w.things.iter().find(|t| t.h == h).map_or(Vec3::ZERO, |t| t.pos)); read!("velocity", |c, h: i64| c.w.things.iter().find(|t| t.h == h).map_or(Vec3::ZERO, |t| t.vel));
    read!("health_of", |c, h: i64| c.w.things.iter().find(|t| t.h == h).map_or(0.0, |t| t.health as f64)); read!("has_tag", |c, h: i64, tag: &str| c.w.things.iter().any(|t| t.h == h && (t.template == tag || t.tags.iter().any(|x| x == tag))));
    read!("nearest", |c, tag: &str, p: Dynamic| { let p = v3(&p); c.w.things.iter().filter(|t| t.template == tag || t.tags.iter().any(|x| x == tag)).min_by(|a, b| a.pos.distance_squared(p).total_cmp(&b.pos.distance_squared(p))).map_or(0i64, |t| t.h) });
    { let k = ctx.clone(); e.register_fn("rand", move |a: Dynamic, b: Dynamic| { let mut c = k.borrow_mut(); let mut x = c.rng | 1; x ^= x << 13; x ^= x >> 7; x ^= x << 17; c.rng = x; let u = (x >> 40) as f32 / 16_777_216.0; (f(&a) + (f(&b) - f(&a)) * u) as f64 }); }
    // commands
    macro_rules! cmd { ($n:literal, |$($a:ident : $t:ty),*| $b:expr) => { { let k = ctx.clone(); e.register_fn($n, move |$($a: $t),*| { let c = $b; let mut k = k.borrow_mut(); if k.out.len() < MAX_CMDS { k.out.push(c); } }); } } }
    { let k = ctx.clone(); e.register_fn("set", move |n: &str, v: Dynamic| { let v = v.as_bool().map(|b| b as i64 as f64).unwrap_or(f(&v) as f64); let mut k = k.borrow_mut(); k.w.vars.insert(n.into(), v); if k.out.len() < MAX_CMDS { k.out.push(Cmd::Set(n.into(), v)); } }); } // `get` sees it at once
    cmd!("remove", |h: i64| Cmd::Remove(h)); cmd!("damage", |h: i64, n: Dynamic| Cmd::Damage(h, f(&n))); cmd!("set_velocity", |h: i64, v: Dynamic| Cmd::Velocity(h, v3(&v))); cmd!("push", |h: i64, v: Dynamic| Cmd::Push(h, v3(&v)));
    cmd!("place", |h: i64, p: Dynamic| Cmd::Place(h, v3(&p))); cmd!("walk_to", |h: i64, p: Dynamic, s: Dynamic| Cmd::Walk(h, v3(&p), f(&s))); cmd!("stop", |h: i64| Cmd::Stop(h)); cmd!("play", |h: i64, n: &str| Cmd::Play(h, n.into())); cmd!("color", |h: i64, r: Dynamic, g: Dynamic, b: Dynamic| Cmd::Color(h, [f(&r), f(&g), f(&b)]));
    cmd!("explode", |p: Dynamic, r: Dynamic, push: Dynamic, d: Dynamic| Cmd::Explode { at: v3(&p), radius: f(&r), push: f(&push), damage: f(&d) }); cmd!("tag", |h: i64, n: &str| Cmd::Tag(h, n.into(), true)); cmd!("untag", |h: i64, n: &str| Cmd::Tag(h, n.into(), false)); cmd!("thunder", |p: Dynamic| Cmd::Thunder(f(&p))); cmd!("light", |h: i64, p: Dynamic| Cmd::Light(h, f(&p))); cmd!("burn", |h: i64, p: Dynamic| Cmd::Burn(h, f(&p))); cmd!("message", |t: &str, s: Dynamic| Cmd::Message(t.into(), f(&s))); cmd!("message", |t: &str| Cmd::Message(t.into(), 2.5)); cmd!("puff", |p: Dynamic, d: Dynamic, s: Dynamic| Cmd::Puff(v3(&p), v3(&d), f(&s))); cmd!("splash", |p: Dynamic, s: Dynamic| Cmd::Splash(v3(&p), f(&s))); cmd!("sink", |h: i64| Cmd::Sink(h));
    read!("heading", |c, h: i64| c.w.things.iter().find(|t| t.h == h).map_or(Vec3::ZERO, |t| t.facing)); cmd!("say", |h: i64, t: &str| Cmd::Say(h, t.into(), None)); cmd!("say", |h: i64, t: &str, s: Dynamic| Cmd::Say(h, t.into(), Some(f(&s)))); cmd!("mood", |h: i64, smile: Dynamic, brow: Dynamic| Cmd::Mood(h, f(&smile), f(&brow))); cmd!("emit", |n: &str| Cmd::Emit(n.into())); cmd!("sound", |n: &str| Cmd::Sound(n.into()));
    cmd!("shake", |a: Dynamic| Cmd::Shake(f(&a))); cmd!("hurt", |a: Dynamic| Cmd::Hurt(f(&a))); cmd!("heal", |a: Dynamic| Cmd::Heal(f(&a))); cmd!("teleport", |p: Dynamic| Cmd::Teleport(v3(&p))); cmd!("push_player", |v: Dynamic| Cmd::PushPlayer(v3(&v))); cmd!("win", |m: &str| Cmd::Win(m.into())); cmd!("lose", |m: &str| Cmd::Lose(m.into())); cmd!("goto_state", |m: &str, s: &str| Cmd::Goto(m.into(), s.into()));
    for moving in [false, true] { let k = ctx.clone(); let add = move |t: &str, p: &Dynamic, v: Option<Vec3>| -> i64 { let mut k = k.borrow_mut(); k.next -= 1; let h = k.next; if k.out.len() < MAX_CMDS { k.out.push(Cmd::Spawn { h, template: t.into(), at: v3(p), vel: v }); } h };
        if moving { e.register_fn("make", move |t: &str, p: Dynamic, v: Dynamic| add(t, &p, Some(v3(&v)))); } else { e.register_fn("make", move |t: &str, p: Dynamic| add(t, &p, None)); } }
    e
}

impl Script {
    /// Compiles `src`. The message names the line, so whoever (or whatever) wrote it can fix it.
    pub fn new(src: &str, seed: u64) -> Result<Self, String> {
        if src.len() > 64_000 { return Err("the script is longer than 64 KB".into()); }
        let ctx: Shared = Rc::new(RefCell::new(Ctx { rng: seed ^ 0xD1B5_4A32_D192_ED03, ..Default::default() })); let engine = engine(&ctx); let ast = engine.compile(src).map_err(|e| e.to_string())?;
        let has: BTreeMap<String, usize> = ast.iter_functions().map(|m| (m.name.to_string(), m.params.len())).collect();
        for (n, k) in [("start", 0), ("tick", 1), ("on_event", 1), ("on_touch", 2), ("on_death", 2)] { if has.get(n).is_some_and(|p| *p != k) { return Err(format!("`{n}` takes {k} parameter{}", if k == 1 { "" } else { "s" })); } }
        if !["start", "tick", "on_event", "on_touch", "on_death"].iter().any(|n| has.contains_key(*n)) { return Err("the script defines none of start(), tick(dt), on_event(name), on_touch(tag, thing), on_death(tag, pos)".into()); }
        Ok(Self { engine, ast, state: Dynamic::from_map(Map::new()), ctx, has, error: None })
    }
    pub fn wants(&self, hook: &str) -> bool { self.error.is_none() && self.has.contains_key(hook) }
    pub fn see(&mut self, w: World) { self.ctx.borrow_mut().w = w; }
    /// Runs one hook and returns what it asked for.
    pub fn call(&mut self, hook: &str, args: Vec<Dynamic>) -> Vec<Cmd> {
        if !self.wants(hook) { return vec![]; } let mut scope = Scope::new(); let opts = rhai::CallFnOptions::new().eval_ast(false).rewind_scope(true).bind_this_ptr(&mut self.state);
        if let Err(e) = self.engine.call_fn_with_options::<Dynamic>(opts, &mut scope, &self.ast, hook, args) { self.error = Some(format!("{hook}: {e}")); }
        std::mem::take(&mut self.ctx.borrow_mut().out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_script_hands_out_tags_lights_lamps_and_can_ask_about_both() {
        let g = serde_json::json!({ "sailor": 1, "name": "t", "player": { "start": [0, 0, 5] }, "templates": { "post": { "shape": "box", "tags": ["post"], "physics": "static" } }, "objects": [{ "template": "post", "at": [0, 1, 0], "count": 2, "spacing": 3 }], "vars": { "n": 0 },
            "script": "fn start() { let l = things(\"post\"); tag(l[0], \"dark\"); light(l[0], 1.0); light(l[1], 2.0); light(l[1], 0); } fn tick(dt) { set(\"n\", count(\"dark\")); if has_tag(things(\"dark\")[0], \"dark\") && time() > 0.2 { win(\"ok\"); } }", "bot": { "seek": ["dark"] }, "win_when": { "test": "var", "name": "n", "op": ">", "value": 9 } });
        let (mut s, _, _) = crate::gamerules::load(&g.to_string()).unwrap(); for _ in 0..40 { s.step(); } let r = s.game.as_ref().unwrap(); assert_eq!(r.script_error(), None); assert_eq!(s.lamps.len(), 1); assert_eq!(r.status, crate::gamerules::Status::Won);
    }
    use crate::{game::Project, gamerules::{instantiate, load, Status}};
    use serde_json::{json, Value};
    fn game(script: Value, templates: Value, objects: Value) -> crate::sim::Sim { let g = json!({ "sailor": 1, "name": "t", "world": { "half": [20, 20] }, "player": { "start": [0, 0, 5] }, "vars": { "n": 0 }, "templates": templates, "objects": objects, "script": script }).to_string(); load(&g).unwrap_or_else(|e| panic!("{e:?}")).0 }
    fn run(s: &mut crate::sim::Sim, secs: f32) { for _ in 0..(secs * 60.0) as usize { s.step(); } }
    fn n(s: &crate::sim::Sim) -> f64 { s.game.as_ref().unwrap().var_now(s, "n") }
    #[test] fn a_script_remembers_spawns_steers_and_wins() {
        let mut s = game(json!(["fn start() { this.made = []; for i in 0..3 { this.made.push(make(\"drone\", vec(i * 2, 1, -5))); } }", "fn tick(dt) {", "  for d in this.made { if alive(d) { walk_to(d, player(), 3.0); } }", "  set(\"n\", count(\"drone\"));", "  if time() > 1.0 && this.boom != true { this.boom = true; for d in things(\"drone\") { damage(d, 99); } }", "}", "fn on_death(tag, p) { if tag == \"drone\" { this.dead = (this.dead ?? 0) + 1; if this.dead == 3 { win(\"CLEARED\"); } } }"]),
            json!({ "drone": { "size": [0.4, 0.4, 0.4], "tags": ["drone"], "health": 10 } }), json!([]));
        run(&mut s, 0.9); assert_eq!(n(&s), 3.0); let z = s.game.as_ref().unwrap().positions(&s, "drone").iter().map(|p| p.z).fold(f32::MAX, f32::min); assert!(z > -4.0, "drones walk toward the player: {z}");
        run(&mut s, 0.5); let g = s.game.as_ref().unwrap(); assert_eq!(g.script_error(), None); assert_eq!(g.status, Status::Won); assert_eq!(g.end_message, "CLEARED");
    }
    #[test] fn touch_and_events_reach_the_script() {
        let mut s = game(json!("fn on_touch(tag, t) { if tag == \"gem\" { set(\"n\", get(\"n\") + 5); remove(t); emit(\"got\"); } } fn on_event(name) { if name == \"got\" { heal(1); set(\"n\", get(\"n\") + 1); if get(\"n\") != 6.0 { lose(\"stale\"); } } if name == \"stop\" { win(\"\"); } }"), json!({ "gem": { "tags": ["gem"] } }), json!([{ "template": "gem", "at": [0, 0.9, 5] }]));
        run(&mut s, 0.5); assert_eq!(n(&s), 6.0);
    }
    #[test] fn a_runaway_or_broken_script_stops_alone_and_the_game_goes_on() {
        let mut s = game(json!("fn tick(dt) { loop { } } fn start() { if false { win(\"\"); } }"), json!({}), json!([])); run(&mut s, 0.5); let g = s.game.as_ref().unwrap(); assert!(g.script_error().unwrap().contains("operations"), "{:?}", g.script_error()); assert_eq!(g.status, Status::Playing); assert!(s.tick > 20);
        let bad = json!({ "sailor": 1, "name": "t", "player": { "start": [0, 0, 5] }, "script": ["fn tick(dt) {", "  let x = ;", "  win(\"\");", "}"] }).to_string(); let e = match Project::from_json(&bad) { Err(e) => e, Ok(_) => panic!("accepted") }; assert!(e.iter().any(|i| i.path == "script" && i.message.contains("line 2")), "{e:?}");
    }
    #[test] fn scripted_games_replay_exactly() {
        let p = Project::from_json(&json!({ "sailor": 1, "name": "t", "seed": 9, "player": { "start": [0, 0, 5] }, "templates": { "c": { "shape": "box", "size": [0.3, 0.3, 0.3], "physics": "dynamic", "tags": ["c"] } }, "script": "fn tick(dt) { if rand(0, 1) < 0.1 { make(\"c\", vec(rand(-5, 5), 4, rand(-5, 5))); } if time() > 99 { win(\"\"); } }" }).to_string()).unwrap().0;
        let go = || { let mut s = instantiate(p.clone()); run(&mut s, 3.0); s.game.as_ref().unwrap().positions(&s, "c") }; let a = go(); assert!(a.len() > 5); assert_eq!(a, go());
    }
}
