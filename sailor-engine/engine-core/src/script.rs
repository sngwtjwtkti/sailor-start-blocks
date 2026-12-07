//! Sandboxed Luau scripting host. Scripts never touch the world directly: they read a snapshot table and
//! queue commands that the sim applies after the hook returns. That keeps runs deterministic and replayable.
use crate::telemetry::Channel;
#[cfg(not(target_arch = "wasm32"))]
use mlua::{prelude::*, VmState};
#[cfg(not(target_arch = "wasm32"))]
use std::{cell::{Cell, RefCell}, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    SpawnPickup { pos: [f32; 3], value: u32 },
    Shake(f32),
    Hitstop(u32),
    Heal(f32),
    Emit { channel: Channel, cause: String, name: String },
    Log(String),
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot { pub tick: u64, pub player: [f32; 3], pub score: u32, pub health: f32, pub stamina: f32, pub dt: f32 }

pub const HOOK_BUDGET: u32 = 50_000;

#[cfg(not(target_arch = "wasm32"))]
pub struct ScriptHost {
    lua: Lua,
    queue: Rc<RefCell<Vec<Command>>>,
    budget: Rc<Cell<u32>>,
    pub errors: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptHost {
    pub fn new(source: &str, seed: u64) -> Result<Self, String> {
        let lua = Lua::new();
        let queue: Rc<RefCell<Vec<Command>>> = Rc::default();
        let budget = Rc::new(Cell::new(HOOK_BUDGET));
        let rng = Rc::new(Cell::new(seed ^ 0x9E3779B97F4A7C15));
        let build = || -> LuaResult<()> {
            let api = lua.create_table()?;
            let q = queue.clone();
            api.set("spawn_pickup", lua.create_function(move |_, (x, y, z, v): (f32, f32, f32, u32)| {
                if x.is_finite() && y.is_finite() && z.is_finite() { q.borrow_mut().push(Command::SpawnPickup { pos: [x, y, z], value: v.min(1000) }); }
                Ok(())
            })?)?;
            let q = queue.clone();
            api.set("shake", lua.create_function(move |_, a: f32| { q.borrow_mut().push(Command::Shake(a)); Ok(()) })?)?;
            let q = queue.clone();
            api.set("hitstop", lua.create_function(move |_, n: u32| { q.borrow_mut().push(Command::Hitstop(n.min(12))); Ok(()) })?)?;
            let q = queue.clone();
            api.set("heal", lua.create_function(move |_, a: f32| { q.borrow_mut().push(Command::Heal(a)); Ok(()) })?)?;
            let q = queue.clone();
            api.set("log", lua.create_function(move |_, s: String| { q.borrow_mut().push(Command::Log(s.chars().take(200).collect())); Ok(()) })?)?;
            let q = queue.clone();
            api.set("emit", lua.create_function(move |_, (ch, cause, name): (String, String, String)| {
                let channel = Channel::parse(&ch).ok_or_else(|| LuaError::runtime(format!("unknown channel '{ch}' (motion, sound, visual, ui)")))?;
                q.borrow_mut().push(Command::Emit { channel, cause, name }); Ok(())
            })?)?;
            let r = rng.clone();
            api.set("rand", lua.create_function(move |_, ()| {
                let s = r.get().wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); r.set(s);
                Ok(((s >> 40) as f64) / ((1u64 << 24) as f64))
            })?)?;
            lua.globals().set("sailor", api)?;
            let b = budget.clone();
            lua.set_interrupt(move |_| {
                let n = b.get();
                if n == 0 { return Err(LuaError::runtime("script budget exceeded")); }
                b.set(n - 1); Ok(VmState::Continue)
            });
            for name in ["os", "io", "require", "dofile", "loadfile", "load", "loadstring", "debug"] { lua.globals().raw_set(name, LuaValue::Nil)?; }
            lua.sandbox(true)?;
            budget.set(HOOK_BUDGET);
            lua.load(source).set_name("main.luau").exec()
        };
        build().map_err(|e| e.to_string())?;
        Ok(Self { lua, queue, budget, errors: vec![] })
    }

    /// Run a hook (`on_start`, `on_tick`, `on_event`) if the script defines it; returns the queued commands.
    pub fn call(&mut self, hook: &str, snap: &Snapshot, arg: Option<&str>) -> Vec<Command> {
        self.queue.borrow_mut().clear();
        let run = || -> LuaResult<()> {
            let Some(f) = self.lua.globals().get::<Option<LuaFunction>>(hook)? else { return Ok(()) };
            let t = self.lua.create_table()?;
            t.set("tick", snap.tick)?; t.set("x", snap.player[0])?; t.set("y", snap.player[1])?; t.set("z", snap.player[2])?;
            t.set("score", snap.score)?; t.set("health", snap.health)?; t.set("stamina", snap.stamina)?; t.set("dt", snap.dt)?;
            self.budget.set(HOOK_BUDGET);
            f.call::<()>((t, arg.map(str::to_owned)))
        };
        if let Err(e) = run() { if self.errors.len() < 50 { self.errors.push(format!("{hook}: {e}")); } self.queue.borrow_mut().clear(); }
        std::mem::take(&mut *self.queue.borrow_mut())
    }
}

/// Browser build: scripts are stored but not run (the Luau VM is native-only).
#[cfg(target_arch = "wasm32")]
pub struct ScriptHost { pub errors: Vec<String> }
#[cfg(target_arch = "wasm32")]
impl ScriptHost {
    pub fn new(_source: &str, _seed: u64) -> Result<Self, String> { Err("scripts do not run in the browser build".into()) }
    pub fn call(&mut self, _hook: &str, _snap: &Snapshot, _arg: Option<&str>) -> Vec<Command> { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hooks_queue_commands_and_read_the_snapshot() {
        let mut h = ScriptHost::new("function on_tick(s) if s.tick == 3 then sailor.spawn_pickup(s.x, 1.0, s.z, 5) sailor.shake(0.25) end end", 1).unwrap();
        assert!(h.call("on_tick", &Snapshot { tick: 2, ..Default::default() }, None).is_empty());
        let cmds = h.call("on_tick", &Snapshot { tick: 3, player: [2.0, 0.0, -4.0], ..Default::default() }, None);
        assert_eq!(cmds, vec![Command::SpawnPickup { pos: [2.0, 1.0, -4.0], value: 5 }, Command::Shake(0.25)]);
        assert!(h.errors.is_empty());
    }
    #[test]
    fn runaway_loop_is_stopped_by_the_budget_and_host_survives() {
        let mut h = ScriptHost::new("function on_tick(s) while true do end end function on_event(s, e) sailor.log(e) end", 1).unwrap();
        assert!(h.call("on_tick", &Snapshot::default(), None).is_empty());
        assert!(h.errors[0].contains("budget"), "{:?}", h.errors);
        assert_eq!(h.call("on_event", &Snapshot::default(), Some("Jumped")), vec![Command::Log("Jumped".into())]);
    }
    #[test]
    fn sandbox_has_no_file_os_or_network_access() {
        let mut h = ScriptHost::new("function on_tick(s) if io or os or require or dofile or loadfile or load or loadstring or debug then sailor.log('LEAK') end end", 1).unwrap();
        assert!(h.call("on_tick", &Snapshot::default(), None).is_empty(), "{:?}", h.errors);
    }
    #[test]
    fn script_random_is_seeded_and_repeatable() {
        let src = "function on_tick(s) sailor.log(tostring(sailor.rand())) end";
        let run = |seed| { let mut h = ScriptHost::new(src, seed).unwrap(); (0..3).map(|_| h.call("on_tick", &Snapshot::default(), None)).collect::<Vec<_>>() };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
    }
    #[test]
    fn bad_channel_is_reported_not_fatal() {
        let mut h = ScriptHost::new("function on_tick(s) sailor.emit('smell','x','y') end", 1).unwrap();
        assert!(h.call("on_tick", &Snapshot::default(), None).is_empty());
        assert!(h.errors[0].contains("unknown channel"));
    }
    #[test]
    fn syntax_error_fails_at_load() { assert!(ScriptHost::new("function (", 1).is_err()); }
}
