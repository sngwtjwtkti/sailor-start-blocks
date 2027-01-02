//! Browser player. JavaScript owns the frame loop and input; Rust owns the sim and the renderer.
//! `start(canvas, gameJson)` -> Player; call `frame(dtSeconds)` from requestAnimationFrame.
use crate::*;
use glam::Vec2;
use std::collections::HashSet;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" { #[wasm_bindgen(js_name = __sailorReport)] fn js_report(s: &str); }
/// Sends a diagnostic line to the hosting page (shown on screen when something goes wrong).
pub fn report(s: &str) { js_report(s); }

#[wasm_bindgen]
pub struct Player {
    audio: sound::Audio, said: Vec<String>, heard: std::collections::HashMap<ecs::EntityId, String>, renderer: renderer::Renderer, clock: sim::Clock, sim: sim::Sim, project: game::Project, plants: Vec<terrain::Plant>,
    fx: gamefx::GameFx, fx_edge: gamefx::FxInput, follow: camera::FollowCamera, talk: dialogue::Dialogue, keys: HashSet<String>, dash_held: bool, stick: Option<(f32, f32)>, frames: u32,
}


/// Load a Sailor game and attach it to a canvas. Rejects with a JSON list of problems if the game is invalid.
/// Hands the player a `.motion` file (captured movement) it fetched, before `start`.
#[wasm_bindgen]
pub fn provide_motion(name: &str, bytes: &[u8]) -> Result<(), JsValue> { actormotion::provide(name, bytes).map(|_| ()).map_err(|e| JsValue::from_str(&e)) }
/// Hands the player a `.prop` file (scanned model) it fetched, before `start`.
#[wasm_bindgen]
pub fn provide_prop(name: &str, bytes: &[u8]) -> Result<(), JsValue> { crate::prop::provide(name, bytes).map(|_| ()).map_err(|e| JsValue::from_str(&e)) }
/// Every file this game draws with, as JSON [["actor","ava"],["motion","human"],["prop","oak"]...]: fetch these and hand them over before `start`.
#[wasm_bindgen]
pub fn files_needed(game_json: &str) -> String { crate::stage::files_needed(game_json) }
/// Hands the player an `.actor` file it fetched, before `start`. `name` is what the game calls it in `player.character`.
#[wasm_bindgen]
pub fn provide_actor(name: &str, bytes: &[u8]) -> Result<(), JsValue> { actor::provide(name, bytes).map(|_| ()).map_err(|e| JsValue::from_str(&e)) }

#[wasm_bindgen]
/// `overrides` is "KEY=VALUE;KEY=VALUE" engine settings that replace the phone-safe preset (for testing).
pub async fn start(canvas: web_sys::HtmlCanvasElement, game_json: String, overrides: String) -> Result<Player, JsValue> {
    // A computer gets the full picture, the same one the native engine draws. A phone gets a safe preset: the full one (grass by the million, SSAO, subsurface, GI) can crash a phone GPU.
    let desktop = overrides.split(';').any(|kv| kv.trim() == "DEVICE=desktop");
    if !desktop { for (k, v) in [("SAILOR_QUALITY", "low"), ("SAILOR_RENDER_SCALE", "0.5"), ("SAILOR_SSAO", "0"), ("SAILOR_SSS", "0"), ("SAILOR_REFRACTION", "0"), ("SAILOR_GI", "0"), ("SAILOR_GRASS_MAX_TILES", "12")] { envx::set(k, v); } }
    for kv in overrides.split(';') { if let Some((k, v)) = kv.split_once('=') { envx::set(k.trim(), v.trim()); } }
    console_error_panic_hook::set_once();
    std::panic::set_hook(Box::new(|info| { report(&format!("PANIC: {info}")); }));
    let (s, project, _) = gamerules::load(&game_json).map_err(|issues| JsValue::from_str(&serde_json::to_string(&issues).unwrap_or_default()))?;
    // The game's own models and its actor must be on the list before the renderer uploads meshes (this was missing: custom models never showed in the browser).
    let plants = stage::set(&project, if desktop { scenedir::DeviceClass::Desktop } else { scenedir::DeviceClass::Phone });
    let renderer = renderer::Renderer::from_canvas(canvas).await.map_err(|e| JsValue::from_str(&e))?;
    let mut follow = camera::FollowCamera::new(glam::Vec3::ZERO);
    stage::frame(&project, &mut follow);
    Ok(Player { audio: sound::Audio::new(&project), said: vec![], heard: Default::default(), renderer, clock: sim::Clock::new(), sim: s, project, plants, fx: gamefx::GameFx::new(), fx_edge: Default::default(), talk: Default::default(), follow, keys: HashSet::new(), dash_held: false, stick: None, frames: 0 })
}

#[wasm_bindgen]
impl Player {
    /// `code` is KeyboardEvent.code ("KeyW", "ArrowUp", "Space", "KeyF"...).
    pub fn key(&mut self, code: &str, down: bool) {
        if down {
            let fresh = self.keys.insert(code.to_string());
            if fresh {
                match code { "Space" => self.sim.input.jump_queued = true,
                    "KeyF" => self.sim.pending_actions.push("action".into()), "KeyG" => self.sim.pending_actions.push("action2".into()),
                    "KeyR" => self.restart(),
                    "Tab" => self.shop_toggle(),
                    "ArrowUp" if self.shop_open() => self.shop_nav(-1), "ArrowDown" if self.shop_open() => self.shop_nav(1),
                    "Enter" if self.shop_open() => self.shop_select(), "Escape" if self.shop_open() => self.shop_toggle(), _ => {} }
            }
        } else { self.keys.remove(code); }
    }
    /// Mouse or finger look, in radians.
    pub fn look(&mut self, right: f32, down: f32) { self.follow.look(right, down); }
    /// Touch stick: x right, y forward, both -1..1. Pass NaN to release.
    pub fn set_stick(&mut self, x: f32, y: f32) { self.stick = if x.is_finite() && y.is_finite() { Some((x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0))) } else { None }; }
    pub fn action(&mut self) { self.sim.pending_actions.push("action".into()); }
    pub fn jump(&mut self) { self.sim.input.jump_queued = true; }
    pub fn restart(&mut self) { self.sim = gamerules::instantiate(self.project.clone()); self.clock = sim::Clock::new(); }
    /// Shop and ads. The page polls `host_take()` once per frame ("" = nothing to do, else a JSON array like [{"op":"buy","item":"id"}] or [{"op":"ad","kind":"rewarded","id":"id"}])
    /// and answers with `host_apply(json)`: {"op":"purchased","item":..} | {"op":"purchase_failed","item":..} | {"op":"ad_done","id":..,"ok":true} | {"op":"restore","item":..,"times":1}.
    pub fn has_shop(&self) -> bool { self.sim.game.as_ref().is_some_and(|g| g.has_shop()) }
    pub fn shop_open(&self) -> bool { self.sim.game.as_ref().is_some_and(|g| g.shop_open) }
    pub fn shop_toggle(&mut self) { if let Some(g) = self.sim.game.as_mut() { g.toggle_shop(); } }
    pub fn shop_nav(&mut self, d: i32) { if let Some(g) = self.sim.game.as_mut() { g.shop_nav(d); } }
    pub fn shop_select(&mut self) { if let Some(g) = self.sim.game.as_mut() { g.shop_select(); } }
    pub fn host_take(&mut self) -> String { monetize::host_take(&mut self.sim) }
    pub fn host_apply(&mut self, json: &str) -> bool { monetize::host_apply(&mut self.sim, json) }
    /// The next `n` stereo samples at 44100 Hz, interleaved. The page feeds them to the speakers.
    pub fn sound(&mut self, n: u32) -> Vec<f32> { self.audio.render((n as usize).min(44_100)) }
    /// New lines people started saying since the last call, as JSON [{"who":"walt","text":"..."}]: the page can speak them aloud.
    pub fn spoken(&mut self) -> String {
        let now: Vec<(ecs::EntityId, String, String)> = self.sim.ecs.entities().filter_map(|e| { let l = self.sim.actors.get(e)?; Some((e, l.actor.name.clone(), l.features.line.as_ref()?.text.clone())) }).collect();
        for (e, who, text) in &now { if self.heard.get(e) != Some(text) { self.heard.insert(*e, text.clone()); self.said.push(format!("{{\"who\":{},\"text\":{}}}", serde_json::to_string(who).unwrap_or_default(), serde_json::to_string(text).unwrap_or_default())); } }
        self.heard.retain(|e, _| now.iter().any(|n| n.0 == *e)); if self.said.is_empty() { String::new() } else { format!("[{}]", std::mem::take(&mut self.said).join(",")) }
    }
    pub fn resize(&mut self, w: u32, h: u32) { self.renderer.resize(w, h); }
    /// "playing", "won" or "lost".
    pub fn outcome(&self) -> String {
        match self.sim.game.as_ref().map(|g| g.status) { Some(gamerules::Status::Won) => "won", Some(gamerules::Status::Lost) => "lost", _ => "playing" }.into()
    }
    /// Advance by `dt` seconds of real time and draw one frame.
    pub fn frame(&mut self, dt: f64) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.016 };
        let k = |s: &Self, c: &[&str]| c.iter().any(|c| s.keys.contains(*c));
        let mut x = k(self, &["KeyD", "ArrowRight"]) as i32 as f32 - k(self, &["KeyA", "ArrowLeft"]) as i32 as f32;
        let mut y = k(self, &["KeyW", "ArrowUp"]) as i32 as f32 - k(self, &["KeyS", "ArrowDown"]) as i32 as f32;
        if let Some((sx, sy)) = self.stick { x = sx; y = sy; }
        let yaw = k(self, &["KeyE"]) as i32 as f32 - k(self, &["KeyQ"]) as i32 as f32;
        if self.follow.turnable() { self.follow.yaw += yaw * 2.2 * dt as f32; }
        let (sprint, space, dash) = (k(self, &["ShiftLeft", "ShiftRight"]), k(self, &["Space"]), k(self, &["KeyX"]));
        let guard = k(self, &["KeyC"]); { let i = &mut self.sim.input; i.move_input = Vec2::new(x, y); i.sprint = sprint; i.guard = guard; i.jump_released = !space;
          if dash && !self.dash_held { i.dash_queued = true; } i.cam_yaw = self.follow.yaw; }
        self.dash_held = dash;
        // The shop freezes the game while it is open.
        if self.shop_open() { self.sim.time_scale = 0.0; } else if self.sim.time_scale == 0.0 { self.sim.time_scale = 1.0; }
        for _ in 0..self.clock.advance(dt) {
            self.sim.step();
            let fi = std::mem::take(&mut self.fx_edge);
            self.fx.step(&mut self.sim, &mut self.renderer.scene.vfx, fi); { let c = &self.renderer.camera; self.audio.tick(&self.sim, c.eye, c.target, sim::STEP as f32); }
        }
        let focus = self.sim.player_pos(); let vel = self.sim.player_velocity();
        if self.frames <= 3 || self.frames == 60 { report(&format!("sim f{} ticks {} player {:?} vel {:?} entities {}", self.frames, self.clock.ticks, focus, vel, self.sim.draw_list().len())); }
        self.follow.drive(&self.sim, dt as f32);
        self.follow.update_moving(focus, vel, dt as f32, &mut self.renderer.camera); self.talk.update(&self.sim, dt as f32, &mut self.renderer.camera);
        self.renderer.camera.eye += self.sim.shake_offset();
        let t = self.clock.ticks as f32 * sim::STEP as f32;
        self.renderer.scene.time = t; self.renderer.scene.lights = self.sim.lights(t);
        let mut items = self.sim.draw_list(); items.extend(self.fx.items(&self.sim)); items.extend(terrain::scenery(&self.plants, t));
        if self.follow.fade { let head = focus + glam::Vec3::Y; perspective::fade_occluders(&mut items, self.renderer.camera.eye, head, &self.follow.obstacles, perspective::FADE_ALPHA); }
        let n = items.len();
        let seen = self.renderer.camera.view_proj(); self.renderer.render(&items, &hud::HudState::from_sim(&self.sim).seen(seen));
        self.frames += 1;
        if self.frames == 2 || self.frames == 60 { let c = &self.renderer.camera; report(&format!("frame {}: {} draw items, eye {:?} target {:?} aspect {:.2} vp {:?}", self.frames, n, c.eye, c.target, c.aspect, self.renderer.scene.vp_size)); }
    }
}
