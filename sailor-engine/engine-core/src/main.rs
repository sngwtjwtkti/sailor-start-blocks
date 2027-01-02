//! Sailor Engine — window, input, fixed-step simulation and rendering.
//! `cargo run` opens the playable demo; `cargo run -- --screenshot out.png` renders headless.

use engine_core::*;
use glam::Vec2;
use std::{collections::HashSet, sync::Arc, time::Instant};
use winit::{application::ApplicationHandler, event::{ElementState, WindowEvent}, event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey}, window::{Window, WindowId}};

struct App { dash_held: bool, window: Option<Arc<Window>>, renderer: Option<renderer::Renderer>, clock: sim::Clock, sim: sim::Sim, project: Option<game::Project>, plants: Vec<terrain::Plant>,
    fx: gamefx::GameFx, fx_edge: gamefx::FxInput, talk: dialogue::Dialogue, follow: camera::FollowCamera, keys: HashSet<KeyCode>, last: Instant, mixer: audio::Mixer<audio::NullSink> }

impl App {
    /// Desktop dev build has no payment or ad network: purchases and ads are refused unless SAILOR_DEV_PURCHASES is set (then they succeed, for testing).
    fn pump_host(&mut self) {
        use monetize::{HostEvent, HostMsg};
        let Some(mut g) = self.sim.game.take() else { return };
        let dev = std::env::var("SAILOR_DEV_PURCHASES").is_ok();
        for m in g.drain_outbox() { let ev = match m { HostMsg::Buy { item } => Some(if dev { HostEvent::Purchased { item } } else { HostEvent::PurchaseFailed { item } }), HostMsg::Ad { kind, id } if kind == "rewarded" => Some(HostEvent::AdDone { id, ok: dev }), _ => None };
            if let Some(ev) = ev { g.host_event(&mut self.sim, ev); } }
        self.sim.game = Some(g);
    }
    fn gather_input(&mut self, dt: f32) {
        let k = |c: &[KeyCode]| c.iter().any(|c| self.keys.contains(c));
        let x = k(&[KeyCode::KeyD, KeyCode::ArrowRight]) as i32 - k(&[KeyCode::KeyA, KeyCode::ArrowLeft]) as i32;
        let y = k(&[KeyCode::KeyW, KeyCode::ArrowUp]) as i32 - k(&[KeyCode::KeyS, KeyCode::ArrowDown]) as i32;
        let yaw = k(&[KeyCode::KeyE]) as i32 - k(&[KeyCode::KeyQ]) as i32;
        if self.follow.turnable() { self.follow.yaw += yaw as f32 * 2.2 * dt; }
        let i = &mut self.sim.input;
        i.move_input = Vec2::new(x as f32, y as f32);
        i.guard = k(&[KeyCode::KeyC]); i.sprint = k(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        i.jump_released = !k(&[KeyCode::Space]); if k(&[KeyCode::KeyX]) && !self.dash_held { i.dash_queued = true; } self.dash_held = k(&[KeyCode::KeyX]);
        i.cam_yaw = self.follow.yaw;
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        let w = Arc::new(el.create_window(Window::default_attributes().with_title("Sailor Engine")).expect("window"));
        self.renderer = Some(renderer::Renderer::new(w.clone()));
        w.request_redraw();
        self.window = Some(w);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => if let Some(r) = &mut self.renderer { r.resize(s.width, s.height) },
            WindowEvent::KeyboardInput { event, .. } => if let PhysicalKey::Code(c) = event.physical_key {
                if event.state == ElementState::Pressed {
                    if c == KeyCode::Space && !event.repeat { self.sim.input.jump_queued = true; }
                    if c == KeyCode::KeyT && !event.repeat { self.sim.time_scale = if self.sim.time_scale < 1.0 { 1.0 } else { 0.25 }; }
                    let shop_open = self.sim.game.as_ref().is_some_and(|g| g.shop_open);
                    if let Some(g) = self.sim.game.as_mut() {
                        if c == KeyCode::Tab && !event.repeat { g.toggle_shop(); }
                        else if g.shop_open { match c { KeyCode::ArrowUp => g.shop_nav(-1), KeyCode::ArrowDown => g.shop_nav(1), KeyCode::Enter if !event.repeat => g.shop_select(), _ => {} } }
                    }
                    if c == KeyCode::Escape { if shop_open { if let Some(g) = self.sim.game.as_mut() { g.toggle_shop(); } } else { el.exit(); } }
                    if c == KeyCode::KeyV && !event.repeat { self.fx_edge.toggle_car = true; }
                    if c == KeyCode::KeyB && !event.repeat { self.fx_edge.smash = true; }
                    if c == KeyCode::KeyF && !event.repeat { self.sim.pending_actions.push("action".into()); }
                    if c == KeyCode::KeyG && !event.repeat { self.sim.pending_actions.push("action2".into()); }
                    if c == KeyCode::KeyR && !event.repeat { if let Some(p) = &self.project { self.sim = gamerules::instantiate(p.clone()); } }
                    self.keys.insert(c);
                } else { self.keys.remove(&c); }
            },
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last).as_secs_f64();
                self.last = now;
                if self.sim.game.as_ref().is_some_and(|g| g.shop_open) { self.sim.time_scale = 0.0; } else if self.sim.time_scale == 0.0 { self.sim.time_scale = 1.0; }
                self.gather_input(dt as f32);
                let drive = { let k = |c: KeyCode| self.keys.contains(&c) as i32 as f32; (k(KeyCode::KeyW) + k(KeyCode::ArrowUp), k(KeyCode::KeyS) + k(KeyCode::ArrowDown), k(KeyCode::KeyA) + k(KeyCode::ArrowLeft), k(KeyCode::KeyD) + k(KeyCode::ArrowRight)) };
                for _ in 0..self.clock.advance(dt) {
                    if self.fx.driving { self.sim.input.move_input = Vec2::ZERO; }
                    self.sim.step();
                    let mut fi = self.fx_edge; fi.throttle = drive.0.min(1.0); fi.brake = drive.1.min(1.0); fi.steer = drive.2.min(1.0) - drive.3.min(1.0); self.fx_edge = Default::default();
                    if let Some(r) = &mut self.renderer { self.fx.step(&mut self.sim, &mut r.scene.vfx, fi); }
                    self.mixer.cues(self.sim.new_events()); self.mixer.render(sim::STEP);
                }
                self.pump_host();
                if let Some(r) = &mut self.renderer {
                    self.follow.drive(&self.sim, dt as f32); let focus = match (self.fx.driving, self.fx.car_pos()) { (true, Some(c)) => c, _ => self.sim.player_pos() }; let vel = if self.fx.driving { self.fx.car_velocity() } else { self.sim.player_velocity() }; self.follow.update_moving(focus, vel, dt as f32, &mut r.camera);
                    self.talk.update(&self.sim, dt as f32, &mut r.camera); r.camera.eye += self.sim.shake_offset();
                    let t = self.clock.ticks as f32 * sim::STEP as f32; r.scene.time = t; r.scene.lights = self.sim.lights(t);
                    let mut items = self.sim.draw_list(); if self.fx.ragdolled() || self.fx.driving { items.retain(|d| d.mesh_id != 3); } items.extend(self.fx.items(&self.sim)); items.extend(terrain::scenery(&self.plants, t));
                    if self.follow.fade { let head = self.sim.player_pos() + glam::Vec3::Y; perspective::fade_occluders(&mut items, r.camera.eye, head, &self.follow.obstacles, perspective::FADE_ALPHA); }
                    let seen = r.camera.view_proj(); r.render(&items, &hud::HudState::from_sim(&self.sim).seen(seen));
                }
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            _ => {}
        }
    }
}

fn camera_mode(m: game::CameraMode) -> camera::Mode {
    match m { game::CameraMode::Follow => camera::Mode::Follow, game::CameraMode::TopDown => camera::Mode::TopDown, game::CameraMode::Side => camera::Mode::Side, game::CameraMode::Isometric => camera::Mode::Isometric, game::CameraMode::FirstPerson => camera::Mode::FirstPerson, game::CameraMode::Fixed => camera::Mode::Fixed }
}

fn headless(path: &str) {
    let mut cam_spec: Option<(game::CameraSpec, Vec<(glam::Vec3, glam::Vec3)>)> = None; let mut env_plants: Option<Vec<terrain::Plant>> = None;
    let mut s = match std::env::args().skip_while(|a| a != "--load-scene").nth(1) {
        Some(f) => scene::SceneSpec::from_json(&std::fs::read_to_string(&f).expect("read scene")).and_then(|x| x.instantiate())
            .unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) }),
        None => game_from_args().map(|g| { cam_spec = Some((g.1.player.camera, perspective::occluders(&g.1))); env_plants = Some(stage::set(&g.1, scenedir::DeviceClass::from_env())); g.0 }).unwrap_or_else(sim::Sim::demo),
    };
    let mut cam = camera::Camera::new(16.0 / 9.0);
    let mut follow = camera::FollowCamera::new(s.player_pos());
    follow.yaw = 0.6;
    if let Some((c, obs)) = cam_spec { follow.configure(&perspective::resolve(&c), obs); }
    let mut mixer = audio::Mixer::new(audio::CaptureSink::default());
    let ticks = std::env::args().skip_while(|s| s != "--ticks").nth(1).and_then(|s| s.parse().ok()).unwrap_or(85);
    for i in 0..ticks {
        s.input.cam_yaw = follow.yaw;
        s.input.move_input = if s.car.is_some() { Vec2::new(0.45 * (i as f32 * 0.035).sin(), 1.0) } else if i < 110 { Vec2::new(0.0, 1.0) } else { Vec2::ZERO };
        if i == 70 && s.car.is_none() { s.input.jump_queued = true; }
        s.step(); mixer.cues(s.new_events()); mixer.render(sim::STEP);
        if let Some(c) = s.car { follow.chase(c.heading, sim::STEP as f32); }
        follow.update(s.player_pos(), sim::STEP as f32, &mut cam);
    }
    // SAILOR_CAM="ex,ey,ez,tx,ty,tz" overrides the screenshot camera (used to inspect distant terrain).
    if let Ok(v) = std::env::var("SAILOR_CAM") { let n: Vec<f32> = v.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if n.len() == 6 { cam.eye = glam::Vec3::new(n[0], n[1], n[2]); cam.target = glam::Vec3::new(n[3], n[4], n[5]); } }
    // SAILOR_SHOT="forward,side,up,look_up" (metres): frame the player from in front (+forward) or behind, whichever way they face.
    if let Ok(v) = std::env::var("SAILOR_SHOT") { let n: Vec<f32> = v.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if n.len() == 4 { let (g, f) = (s.player_pos() - glam::Vec3::Y * 0.9, s.player_forward()); let side = f.cross(glam::Vec3::Y).normalize_or_zero(); cam.eye = g + f * n[0] + side * n[1] + glam::Vec3::Y * n[2]; cam.target = g + glam::Vec3::Y * n[3]; } }
    if let Some(out) = std::env::args().skip_while(|a| a != "--save-scene").nth(1) {
        let mut spec = scene::SceneSpec::capture(&s);
        if let Some(f) = std::env::args().skip_while(|a| a != "--economy").nth(1) {
            match monetization::Economy::restore(&std::fs::read_to_string(&f).expect("read economy")) {
                Ok(e) => spec = spec.with_economy(&e),
                Err(e) => { eprintln!("economy rejected: {e:?}"); std::process::exit(1) }
            }
        }
        std::fs::write(&out, spec.to_json()).expect("write scene");
        println!("saved scene {out}");
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--audio-out").nth(1) {
        std::fs::write(&out, audio::wav_bytes(&mixer.sink.samples)).expect("write wav");
        println!("saved audio {out} ({} cues, {:.2} s)", mixer.played.len(), mixer.sink.samples.len() as f32 / audio::SAMPLE_RATE as f32);
    }
    if let Some(dir) = std::env::args().skip_while(|a| a != "--export-bundle").nth(1) {
        let target = std::env::args().skip_while(|a| a != "--target").nth(1).map(|t| export::Target::parse(&t).unwrap_or_else(|| {
            eprintln!("unknown target {t}; use desktop, web or mobile"); std::process::exit(2) })).unwrap_or(export::Target::Desktop);
        let mut files = vec![
            ("scene.json".to_string(), "scene".to_string(), scene::SceneSpec::capture(&s).to_json().into_bytes()),
            ("audio/session.wav".to_string(), "audio".to_string(), audio::wav_bytes(&mixer.sink.samples)),
        ];
        // --economy <file>: a verified economy snapshot travels with the build (rejected if its ledger doesn't replay).
        if let Some(f) = std::env::args().skip_while(|a| a != "--economy").nth(1) {
            let json = std::fs::read_to_string(&f).expect("read economy");
            if let Err(e) = monetization::Economy::restore(&json) { eprintln!("economy rejected: {e:?}"); std::process::exit(1) }
            files.push(("economy.json".into(), "economy".into(), json.into_bytes()));
        }
        if let Some(glb) = std::env::var_os("SAILOR_GLB") {
            let p = std::path::PathBuf::from(glb);
            match std::fs::read(&p) {
                Ok(b) => files.push((format!("assets/{}", p.file_name().unwrap().to_string_lossy()), "model".into(), b)),
                Err(e) => eprintln!("SAILOR_GLB not bundled: {e}"),
            }
        }
        match export::write(std::path::Path::new(&dir), export::BundleInput { target, files }).and_then(|_| export::verify(std::path::Path::new(&dir))) {
            Ok(m) => println!("exported {} files to {dir} ({:?}, bundle {})", m.files.len(), m.target, &m.bundle_sha256[..16]),
            Err(e) => { eprintln!("export failed: {e}"); std::process::exit(1) }
        }
    }
    if std::env::args().any(|a| a == "--look-at-asset") {
        cam.target = glam::Vec3::new(-10.0, 1.0, -10.0); cam.eye = cam.target + glam::Vec3::new(7.5, 4.0, 8.5);
    }
    let hud = hud::HudState::from_sim(&s);
    println!("hud {hud:?}");
    println!("score {} events {:?} active chunks {} drawn {}", s.score, s.events, s.streamer.active_count(), s.draw_list().len());
    if std::env::args().any(|a| a == "--view-world") {
        cam.eye = glam::Vec3::new(4.0, 7.5, 30.0); cam.target = glam::Vec3::new(36.0, -1.0, 2.0);
    }
    if std::env::args().any(|a| a == "--view-lights") {
        cam.eye = glam::Vec3::new(-1.0, 4.5, -3.5); cam.target = glam::Vec3::new(-4.0, 0.6, -12.5);
    }
    if std::env::args().any(|a| a == "--view-lake") {
        let (lx, lz, lr) = terrain::LAKE;
        cam.target = glam::Vec3::new(lx, terrain::WATER_LEVEL, lz); cam.eye = cam.target + glam::Vec3::new(-lr * 0.9, 3.0, lr * 0.9);
    }
    let inspect = std::env::args().any(|a| a == "--pose-inspect");
    if inspect {
        // Rig inspection: the player waves (cross-faded clip), looks at the camera and shows its skeleton.
        if let Some(p) = s.player { if let Some(rig) = s.rigs.get_mut(p) {
            rig.play_overlay(Some(rigging::Clip::wave()), 0.3);
            rig.look_target = Some(glam::Vec3::new(1.6, 1.9, 2.8));
            for _ in 0..50 { rig.step(sim::STEP as f32, 0.0, true, 0.0); }
            println!("pose overlay {:?}", rig.overlay.current_name());
        } }
        let at = s.player_pos(); cam.target = at + glam::Vec3::Y * 0.3; cam.eye = at + glam::Vec3::new(1.6, 1.2, 2.8);
    }
    let face_inspect = std::env::var("SAILOR_FACE").is_ok() || std::env::args().any(|a| a == "--face-inspect");
    if face_inspect && std::env::var("SAILOR_BACKDROP").is_err() { std::env::set_var("SAILOR_BACKDROP", "forest"); }
    if face_inspect && std::env::var("SAILOR_SUPERSAMPLE").is_err() { std::env::set_var("SAILOR_SUPERSAMPLE", "2"); }
    let assets = face_inspect || std::env::args().any(|a| a == "--asset-inspect");
    let t = ticks as f32 * sim::STEP as f32;
    let mut items = s.draw_list();
    if follow.fade { perspective::fade_occluders(&mut items, cam.eye, s.player_pos() + glam::Vec3::Y, &follow.obstacles, perspective::FADE_ALPHA); }
    // SAILOR_FX_DEMO=1: catch, smash a block and summon the car in the headless run, then draw their live bodies.
    if std::env::var_os("SAILOR_FX_DEMO").is_some() {
        let mut fx = gamefx::GameFx::new(); let mut vfx = particles::ParticleSystem::new(3); let pp = s.player_pos(); let f = s.player_forward();
        s.spawn_box(pp + f * 4.0 + glam::Vec3::Y * 0.3, glam::Vec3::splat(0.8), ecs::BodyType::Static, [0.8, 0.4, 0.3, 1.0]);
        let mut fi = gamefx::FxInput { toggle_car: true, ..Default::default() }; s.events.clear(); s.tick_from = 0; fx.step(&mut s, &mut vfx, fi);
        fi = gamefx::FxInput { throttle: 0.7, ..Default::default() }; for _ in 0..70 { fx.step(&mut s, &mut vfx, fi); }
        fx.step(&mut s, &mut vfx, gamefx::FxInput { smash: true, ..Default::default() }); s.events.push(ai::GameEvent::Caught); fx.step(&mut s, &mut vfx, Default::default()); s.events.clear();
        for _ in 0..20 { fx.step(&mut s, &mut vfx, Default::default()); }
        items = s.draw_list(); items.retain(|d| d.mesh_id != 3); items.extend(fx.items(&s));
        if let Some(c) = fx.car_pos() { cam.target = c; cam.eye = c + glam::Vec3::new(-7.0, 3.5, -8.0); }
    }
    if assets {
        // Studio close-up: sculpted character beside generated boulders, a bevelled block and a foliage crown.
        let at = s.player_pos(); let g = at - glam::Vec3::Y * 0.9;
        cam.target = at + glam::Vec3::new(0.6, 0.0, 0.0); cam.eye = at + glam::Vec3::new(0.6, 1.5, -5.2); // front three-quarter: the face looks at the lens
        if face_inspect { // Portrait: frame the face from the front three-quarter, whichever way the player ended up facing.
            let f = s.player_forward(); let side = f.cross(glam::Vec3::Y).normalize_or_zero();
            let eye_y = character::eye_parameters_for(&character::CharacterParams::selected())[0];
            cam.target = at + glam::Vec3::Y * (eye_y - 0.9 - 0.045); cam.eye = cam.target + f * 0.58 + side * 0.12 + glam::Vec3::Y * 0.02;
            // SAILOR_FRAME=body pulls back to the whole figure: body, garments and hair in one frame.
            if std::env::var("SAILOR_FRAME").as_deref() == Ok("body") { cam.target = at + glam::Vec3::Y * -0.05; cam.eye = cam.target + f * 3.1 + side * 0.9 + glam::Vec3::Y * 0.25; } }
        let d = |m: u32, mat: u32, x: f32, z: f32, s: glam::Vec3, ry: f32, c: [f32; 4]| sim::DrawItem { mesh_id: m, material_id: mat, color: c, skin: vec![],
            model: glam::Mat4::from_scale_rotation_translation(s, glam::Quat::from_rotation_y(ry + std::f32::consts::PI), g + glam::Vec3::new(x, 0.0, -z)) };
        items.push(d(terrain::ROCK_MESH, terrain::TERRAIN_MATERIAL, 1.4, -0.4, glam::Vec3::new(1.1, 0.8, 0.9), 0.4, [1.0; 4]));
        items.push(d(terrain::ROCK_MESH, terrain::TERRAIN_MATERIAL, 0.7, 0.7, glam::Vec3::splat(0.45), 2.0, [1.0; 4]));
        items.push(d(0, crate::material::METAL_MATERIAL, -1.1, -0.6, glam::Vec3::new(0.8, 0.8, 0.8), 0.3, [1.0, 0.97, 0.92, 1.0]));
        items.push(d(terrain::CANOPY_MESH, crate::material::LEAF_MATERIAL, 2.3, -1.8, glam::Vec3::new(1.3, 1.9, 1.3), 0.0, [0.42, 0.68, 0.30, 1.0]));
        // Generated non-humanoid forms: a seeded creature, a car assembled from a body and four wheels, a stone arch.
        use crate::mesh_gen::{ARCH_MESH, CREATURE_MESH, GLASS_MESH, INTERIOR_MESH, MYTHIC_MESH, VEHICLE_MESH, WHEEL_MESH};
        items.push(d(CREATURE_MESH, crate::material::BARK_MATERIAL, -0.75, 0.5, glam::Vec3::splat(0.9), 0.9, [0.75, 0.52, 0.34, 1.0]));
        let car = glam::Mat4::from_scale_rotation_translation(glam::Vec3::splat(0.55), glam::Quat::from_rotation_y(-0.6 + std::f32::consts::PI), g + glam::Vec3::new(-2.0, 0.0, -1.0));
        items.push(sim::DrawItem { mesh_id: VEHICLE_MESH, material_id: crate::material::METAL_MATERIAL, color: [0.75, 0.12, 0.1, 1.0], skin: vec![], model: car });
        for (x, z) in [(-0.85f32, -1.25f32), (0.85, -1.25), (-0.85, 1.3), (0.85, 1.3)] {
            items.push(sim::DrawItem { mesh_id: WHEEL_MESH, material_id: crate::material::BARK_MATERIAL, color: [0.12, 0.12, 0.13, 1.0], skin: vec![],
                model: car * glam::Mat4::from_translation(glam::Vec3::new(x, 0.36, z)) }); }
        items.push(sim::DrawItem { mesh_id: INTERIOR_MESH, material_id: crate::material::BARK_MATERIAL, color: [0.2, 0.17, 0.15, 1.0], skin: vec![], model: car });
        items.push(sim::DrawItem { mesh_id: GLASS_MESH, material_id: crate::material::METAL_MATERIAL, color: [0.3, 0.5, 0.62, 0.38], skin: vec![], model: car }); // see-through tinted glass over the seats and wheel
        items.push(d(MYTHIC_MESH, crate::material::BARK_MATERIAL, 2.1, 0.9, glam::Vec3::splat(0.9), -0.7, [0.36, 0.5, 0.62, 1.0]));
        items.push(d(ARCH_MESH, crate::material::BARK_MATERIAL, 0.2, -3.2, glam::Vec3::splat(0.9), 0.0, [0.78, 0.74, 0.68, 1.0]));
    }
    if inspect { items.extend(s.skeleton_debug()); }
    let mut lights = if std::env::var("SAILOR_LIGHTS").as_deref() == Ok("0") { vec![] } else { s.lights(t) };
    if face_inspect {
        let player_model=s.player.and_then(|p|s.ecs.transforms.get(p)).map(|t|glam::Mat4::from_rotation_translation(t.rotation,t.position-glam::Vec3::Y*0.9));
        items.retain(|d|d.mesh_id==renderer::HUMANOID_MESH && Some(d.model)==player_model);
        // Portrait wardrobe colour follows the character: warm brown dress for stylized, white top for realistic.
        let realism = character::CharacterParams::selected().realism;
        for d in &mut items { d.color = [0.30 + 0.55 * realism, 0.17 + 0.68 * realism, 0.09 + 0.73 * realism, 1.0]; }
        lights = vec![lighting::LocalLight::point(cam.eye+glam::Vec3::new(-0.5,0.4,0.0),glam::Vec3::new(1.0,0.89,0.78),0.6,3.0),
            lighting::LocalLight::point(cam.eye+glam::Vec3::new(0.6,0.1,0.0),glam::Vec3::new(0.75,0.85,1.0),0.4,3.0),
            lighting::LocalLight::point(cam.target-glam::Vec3::new(0.0,-0.3,0.5),glam::Vec3::new(1.0,0.90,0.75),0.8,2.0)];
    } else { items.extend(terrain::scenery(&env_plants.take().unwrap_or_else(terrain::scatter), t)); }
    let overlay = if face_inspect { vec![] } else { hud.layout(1280,720) };
    match renderer::screenshot(path, 1280, 720, &cam, &items, &overlay, t, &lights) {
        Ok(a) => println!("saved {path} using {a}"),
        Err(e) => { eprintln!("screenshot failed: {e}"); std::process::exit(1); }
    }
}

/// `--film <out.rgba> --game g.json [--size WxH] [--fps 30] [--seconds 8] [--acts "0 walk; 2 run; 4 jump; 5 act; 6 turn; 7 stop"] [--nohud]`: plays the game through the real
/// runtime and writes raw RGBA frames (pipe to ffmpeg). Without --acts the game's own autoplayer plays. SAILOR_SHOT="forward,side,up,look_up" films from a fixed offset in world axes.
fn film(out: &str) {
    use std::io::Write;
    let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1); let fail = |e: String| -> ! { eprintln!("film: {e}"); std::process::exit(1) };
    let (mut s, p) = game_from_args().unwrap_or_else(|| fail("--game is required".into())); let plants = stage::set(&p, scenedir::DeviceClass::from_env());
    let (w, h) = arg("--size").and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))).unwrap_or((960, 540));
    let fps: u32 = arg("--fps").and_then(|v| v.parse().ok()).unwrap_or(30); let secs: f32 = arg("--seconds").and_then(|v| v.parse().ok()).unwrap_or(8.0); let skip: f32 = arg("--from").and_then(|v| v.parse().ok()).unwrap_or(0.0); let hud_on = !std::env::args().any(|a| a == "--nohud");
    let acts: Option<Vec<(f32, String)>> = arg("--acts").map(|v| v.split(';').filter_map(|x| { let (t, a) = x.trim().split_once(' ')?; Some((t.parse().ok()?, a.trim().to_string())) }).collect());
    let mut ears = arg("--audio").map(|f| (f, sound::Audio::new(&p), Vec::<f32>::new())); let mut talk = dialogue::Dialogue::default(); let mut follow = camera::FollowCamera::new(s.player_pos()); stage::frame(&p, &mut follow); let mut cam = camera::Camera::new(w as f32 / h as f32); let mut fx = gamefx::GameFx::new();
    let mut off = renderer::Offscreen::new(w, h).unwrap_or_else(|e| fail(e)); let mut f = std::io::BufWriter::new(std::fs::File::create(out).unwrap_or_else(|e| fail(e.to_string())));
    let (mut dir, mut pace, mut bot) = (Vec2::ZERO, 1.0f32, gamerules::Bot::new(&p)); let mut next = 0usize; let shot: Option<Vec<f32>> = std::env::var("SAILOR_SHOT").ok().map(|v| v.split(',').filter_map(|p| p.trim().parse().ok()).collect::<Vec<f32>>()).filter(|n| n.len() == 4);
    let every = (60 / fps.max(1)).max(1); let mut heading = 0.0f32; let mut focus = s.player_pos(); let mut n = 0;
    for tick in 0..((secs + skip) * 60.0) as u32 { let t = tick as f32 / 60.0;
        match &acts { Some(a) => { while a.get(next).is_some_and(|x| x.0 <= t) { match a[next].1.as_str() { "walk" => { dir = Vec2::new(0.0, 1.0); pace = 0.45; } "run" => { dir = Vec2::new(0.0, 1.0); pace = 1.0; } "stop" => dir = Vec2::ZERO, "jump" => s.input.jump_queued = true, "act" => s.pending_actions.push("action".into()),
                    "roll" => s.pending_actions.push("action2".into()), "guard" => s.input.guard = true, "lower" => s.input.guard = false, "port" => dir.x = -1.0, "starboard" => dir.x = 1.0, "midships" => dir.x = 0.0, "left" => heading += 1.3, "right" => heading -= 1.3, "turn" => heading += std::f32::consts::PI, o => eprintln!("unknown act {o}") } next += 1; }
                s.input.cam_yaw = heading; s.input.move_input = dir * pace; }
            None => bot.drive(&mut s) }
        s.step(); fx.step(&mut s, off.vfx(), Default::default());
        if let Some((_, a, out)) = &mut ears { a.tick(&s, cam.eye, cam.target, 1.0 / 60.0); let b = a.render(sound::RATE as usize / 60); if t >= skip { out.extend(b); } }
        focus = focus.lerp(s.player_pos(), 0.2);
        follow.drive(&s, 1.0 / 60.0);
        follow.update_moving(s.player_pos(), s.player_velocity(), 1.0 / 60.0, &mut cam); talk.update(&s, 1.0 / 60.0, &mut cam);
        if tick % every == 0 && t >= skip {
            if let Some(n) = &shot { let g = focus - glam::Vec3::Y * 0.9; cam.eye = g + glam::Vec3::new(n[1], n[2], n[0]); cam.target = g + glam::Vec3::Y * n[3]; cam.eye.y = cam.eye.y.max(terrain::height(cam.eye.x, cam.eye.z) + 0.3); }
            let mut items = s.draw_list(); items.extend(fx.items(&s)); items.extend(terrain::scenery(&plants, t)); let lights = s.lights(t); let hud = if hud_on { hud::HudState::from_sim(&s).seen(cam.view_proj()).layout(w, h) } else { vec![] };
            let px = off.frame(&cam, &items, &hud, t, &lights).unwrap_or_else(|e| fail(e)); f.write_all(&px).unwrap_or_else(|e| fail(e.to_string())); n += 1; }
    }
    if let Some((f, _, out)) = &ears { std::fs::write(f, sound::wav(out)).unwrap_or_else(|e| eprintln!("{f}: {e}")); }
    println!("film: {n} frames {w}x{h} at {fps} fps on {}", off.adapter);
}

/// Render the judged platformer run at several moments: `--platformer-shot <prefix>` writes <prefix>-<tick>.png.
fn platformer_shots(prefix: &str) {
    let run = judge::play(-0.1, 3600);
    for tick in [0usize, 60, 100, 150, 200, 270] {
        let mut s = platformer::level();
        for f in run.rec.frames.iter().take(tick) { f.apply(&mut s.input); s.step(); }
        let p = s.player_pos(); let mut cam = camera::Camera::new(16.0 / 9.0);
        cam.target = glam::Vec3::new(p.x + 2.5, p.y + 0.2, 0.0); cam.eye = cam.target + glam::Vec3::new(-1.5, 2.2, 9.5);
        let items = s.draw_list(); let hud = hud::HudState::from_sim(&s).layout(1280, 720);
        let t = tick as f32 * sim::STEP as f32; let lights = s.lights(t);
        match renderer::screenshot(&format!("{prefix}-{tick}.png"), 1280, 720, &cam, &items, &hud, t, &lights) { Ok(a) => println!("tick {tick}: saved using {a}"), Err(e) => { eprintln!("screenshot failed: {e}"); std::process::exit(1); } }
    }
}

/// `--game <file.json>`: load a data-driven Sailor project; invalid files print every problem as JSON and exit 2.
fn game_from_args() -> Option<(sim::Sim, game::Project)> {
    let path = std::env::args().skip_while(|a| a != "--game").nth(1)?;
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
    match gamerules::load(&text) {
        Ok((s, p, _)) => Some((s, p)),
        Err(issues) => { println!("{}", serde_json::to_string_pretty(&issues).unwrap_or_default()); std::process::exit(2) }
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--modal-gpu") {
        if let Err(error) = modal_gpu::run_cli() {
            eprintln!("Modal GPU: {error}");
            std::process::exit(2);
        }
        return;
    }
    // --validate-game <file>: print every issue as JSON (errors and warnings); exit 1 on errors.
    // --ui-sheet <icons|fonts|looks|buttons|hud|crosshairs|splash|loading> [--look id] [--t seconds] [--out file.png]: render a UI pack so it can be reviewed.
    if let Some(name) = std::env::args().skip_while(|a| a != "--ui-sheet").nth(1) {
        let arg = |f: &str| std::env::args().skip_while(|a| a != f).nth(1);
        let (look, out) = (arg("--look").unwrap_or_else(|| "toon".into()), arg("--out").unwrap_or_else(|| format!("ui-{name}.png")));
        let t: f32 = arg("--t").and_then(|v| v.parse().ok()).unwrap_or(1.5);
        let Some(v) = uipack::sheet(&name, &look, 1280, 720, t) else { eprintln!("unknown sheet {name}; try icons fonts looks buttons hud crosshairs splash loading"); std::process::exit(2) };
        match renderer::screenshot(&out, 1280, 720, &camera::Camera::new(16.0 / 9.0), &[], &v, 0.0, &[]) { Ok(a) => println!("saved {out} using {a}"), Err(e) => { eprintln!("screenshot failed: {e}"); std::process::exit(1) } }
        return;
    }
    // --files-needed <file>: the people, motions and props a page must fetch for this game, as JSON.
    if let Some(path) = std::env::args().skip_while(|a| a != "--files-needed").nth(1) { println!("{}", engine_core::stage::files_needed(&std::fs::read_to_string(path).expect("game file"))); return; }
    if let Some(path) = std::env::args().skip_while(|a| a != "--validate-game").nth(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
        let (ok, issues) = match game::Project::from_json(&text) { Ok((_, w)) => (true, w), Err(e) => (false, e) };
        println!("{}", serde_json::json!({ "ok": ok, "issues": issues }));
        std::process::exit(if ok { 0 } else { 1 });
    }
    // --shop-catalog <file>: print the game's shop as the web shop catalog JSON ({items:[{id,name,priceUsd,kind}]}) so the site can sell the same items.
    if let Some(path) = std::env::args().skip_while(|a| a != "--shop-catalog").nth(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
        match game::Project::from_json(&text) {
            Ok((p, _)) => match &p.monetization { Some(m) if !m.shop.is_empty() => { println!("{}", serde_json::to_string_pretty(&monetize::catalog(m)).unwrap_or_default()); return; } _ => { eprintln!("this game has no shop items"); std::process::exit(1); } },
            Err(e) => { println!("{}", serde_json::to_string_pretty(&e).unwrap_or_default()); std::process::exit(2); }
        }
    }
    // --face-perf "<text>" [--emotion happy] [--fps 30] [--seed 1]: bake speech + emotion + blinks + saccades into 52-channel curves (JSON).
    if let Some(text) = std::env::args().skip_while(|a| a != "--face-perf").nth(1) {
        let arg = |k: &str| std::env::args().skip_while(|a| a != k).nth(1);
        let emo = arg("--emotion").map(|e| face_perf::Emotion::parse(&e).unwrap_or_else(|| { eprintln!("unknown emotion {e}"); std::process::exit(2) })).unwrap_or(face_perf::Emotion::Neutral);
        let fps: f32 = arg("--fps").and_then(|v| v.parse().ok()).unwrap_or(30.0);
        let seed: u64 = arg("--seed").and_then(|v| v.parse().ok()).unwrap_or(1);
        println!("{}", face_perf::bake_json(&face_perf::Performance::speak(&text, emo, 0.8, seed), fps)); return;
    }
    // --accept-character <file.json> [--tier hero|mobile]: runs the pass/fail rig acceptance suite; exit 0 only if every check passes.
    if let Some(path) = std::env::args().skip_while(|a| a != "--accept-character").nth(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
        let c: char_accept::CharacterData = serde_json::from_str(&text).unwrap_or_else(|e| { eprintln!("bad character json: {e}"); std::process::exit(2) });
        let tier = if std::env::args().skip_while(|a| a != "--tier").nth(1).as_deref() == Some("mobile") { char_accept::Tier::Mobile } else { char_accept::Tier::Hero };
        let r = char_accept::accept(&c, tier); println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
        std::process::exit(if char_accept::passed(&r) { 0 } else { 1 });
    }
    // --import-ict <FaceXModel dir> [--out char.json]: loads the licence-safe ICT head into the engine's character JSON (then run --accept-character on it).
    if let Some(dir) = std::env::args().skip_while(|a| a != "--import-ict").nth(1) {
        match ict_import::load_dir(&dir) {
            Ok(c) => { let j = serde_json::to_string(&c).unwrap_or_default(); match std::env::args().skip_while(|a| a != "--out").nth(1) { Some(o) => { std::fs::write(&o, j).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(2) }); println!("wrote {o}"); } None => println!("{j}") } return; }
            Err(e) => { eprintln!("{e}"); std::process::exit(2); }
        }
    }
    // --export-body-fbx <mpfb2 dir> [--bvh clip.bvh] [--out body.fbx]: imports the CC0 body, adds twist bones, retargets an optional BVH
    // (with foot planting) and writes an ASCII FBX (cm, Y up) with skeleton, skin and animation.
    if let Some(dir) = std::env::args().skip_while(|a| a != "--export-body-fbx").nth(1) {
        let fail = |e: String| -> ! { eprintln!("{e}"); std::process::exit(2) };
        let (b0, out) = (anny_import::load_dir(&dir).unwrap_or_else(|e| fail(e)), std::env::args().skip_while(|a| a != "--out").nth(1).unwrap_or("body.fbx".into()));
        let (b, sets) = body_rig::add_twist_bones(&b0);
        let clip = std::env::args().skip_while(|a| a != "--bvh").nth(1).map(|f| {
            let src = mocap_import::parse_bvh(&std::fs::read_to_string(&f).unwrap_or_else(|e| fail(format!("{f}: {e}")))).unwrap_or_else(|e| fail(e));
            let mut rt = body_rig::retarget_to_body(&src, &b);
            let ground = b.bones.iter().find(|x| x.name == "foot_l").map_or(0.0, |x| x.head[1]);
            for p in rt.poses.iter_mut() { p.root.y += 0.0; }
            body_rig::drive_twist_all(&b, &sets, &mut rt.poses);
            let r = body_rig::plant_feet(&b, &mut rt.poses, ground, 0.05);
            eprintln!("mapped {} bones, {} unmapped, foot contact frames {}, slide {:.3} -> {:.3} m", rt.mapped, rt.unmapped_bones.len(), r.contact_frames, r.slide_before, r.slide_after);
            (rt.poses, rt.fps)
        });
        let text = fbx_export::export(&b, "SailorBody", clip.as_ref().map(|(p, f)| (p.as_slice(), *f)));
        std::fs::write(&out, text).unwrap_or_else(|e| fail(format!("{out}: {e}"))); println!("wrote {out}"); std::process::exit(0);
    }
    // --hero-render <mpfb2 dir> <generated.glb> [--out dir] [--samples N] [--pose rest|relaxed]: rigs the generated character exactly
    // like --fit-character, poses it, and renders full-body, three-quarter and face shots through the hero studio renderer.
    // --drape <mpfb2 dir> <pattern_specification.json> [--out dir] [--samples n]: sewing-pattern garment draped on the Anny body, rendered
    if let Some(dir) = std::env::args().skip_while(|a| a != "--drape").nth(1) {
        let fail = |e: String| -> ! { eprintln!("{e}"); std::process::exit(2) };
        let args: Vec<String> = std::env::args().collect(); let argv = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
        let specs: Vec<String> = args.iter().skip_while(|a| *a != "--drape").skip(2).take_while(|a| !a.starts_with("--")).cloned().collect();
        let out = argv("--out").unwrap_or("drape_out".into()); let samples: u32 = argv("--samples").and_then(|s| s.parse().ok()).unwrap_or(16);
        std::fs::create_dir_all(&out).ok();
        let b = anny_import::load_dir(&dir).unwrap_or_else(|e| fail(e));
        let raw: Vec<glam::Vec3> = b.positions.iter().map(|p| glam::Vec3::from(*p)).collect();
        let (lo, hi) = raw.iter().fold((glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN)), |(l, h), p| (l.min(*p), h.max(*p)));
        let s = 1.7199 / (hi.y - lo.y); let c = (lo + hi) * 0.5;
        let body: Vec<glam::Vec3> = raw.iter().map(|p| glam::Vec3::new((p.x - c.x) * s, (p.y - lo.y) * s, (p.z - c.z) * s)).collect();
        for side in ["upperarm_l", "upperarm_r"] { if let Some(bn) = b.bones.iter().find(|x| x.name == side) { let d = glam::Vec3::from(bn.tail) - glam::Vec3::from(bn.head);
            eprintln!("{side}: arm angle below horizontal {:.1} deg", (-d.y).atan2(d.x.abs()).to_degrees()); } }
        { let obj: String = body.iter().map(|p| format!("v {} {} {}\n", p.x, p.y, p.z)).chain(b.indices.chunks(3).map(|t| format!("f {} {} {}\n", t[0] + 1, t[1] + 1, t[2] + 1))).collect(); std::fs::write(format!("{out}/body.obj"), obj).ok(); }
        if std::env::args().any(|a| a == "--body-only") { return; }
        let col = garment::Collider::new(&body, &b.indices, 0.012);
        let (mut pos, mut uv, mut idx, mut cols, mut mats) = (body.clone(), vec![[0.0f32; 2]; body.len()], b.indices.clone(), vec![[0.42f32, 0.27, 0.19]; body.len()], vec![10.0f32; body.len()]);
        let palette = [[0.16f32, 0.11, 0.06], [0.05, 0.06, 0.045], [0.30, 0.26, 0.20]]; let fablib = fabrics::default_dir().and_then(|d| fabrics::load(&d).map_err(|e| eprintln!("fabric library: {e}")).ok());
        let fabrics: Vec<f32> = argv("--fabrics").map(|s| s.split(',').filter_map(|x| match &fablib { Some(l) => l.id(x), None => x.trim().parse().ok() }).collect()).unwrap_or_default();
        // per-garment colour as sRGB hex ("#8a1c2b,#222"), converted to linear; falls back to the built-in palette
        let hexcols: Vec<[f32; 3]> = argv("--colors").map(|s| s.split(',').filter_map(|h| { let h = h.trim().trim_start_matches('#'); if h.len() != 6 { return None; }
            let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| { let x = v as f32 / 255.0; if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } }); Some([c(0)?, c(2)?, c(4)?]) }).collect()).unwrap_or_default();
        let mut gregion: Vec<f32> = vec![];
        let mut collider_pos = body.clone(); let mut collider_idx = b.indices.clone(); let mut report = vec![];
        for (gi, sp) in specs.iter().enumerate() {
            let json = std::fs::read_to_string(sp).unwrap_or_else(|e| fail(format!("{sp}: {e}")));
            if std::env::var("SAILOR_ALLOW_UNCATALOGUED").is_err() { // the engine only dresses characters with garments that passed the gate
                let cat = std::env::var("SAILOR_CATALOG").unwrap_or(if std::path::Path::new("tools/garments/catalog.json").exists() { "tools/garments/catalog.json".into() } else { "sailor-engine/tools/garments/catalog.json".into() });
                let h = garment::spec_hash(&json);
                let ok = std::fs::read_to_string(&cat).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .map(|v| v["garments"].as_array().map_or(false, |a| a.iter().any(|g| g["spec_fnv64"] == h.as_str()))).unwrap_or(false);
                if !ok { fail(format!("{sp}: not in the garment catalog ({cat}); it has not passed the gate, so the engine refuses to dress a character with it")); }
            }
            let t0 = std::time::Instant::now();
            let mut g = garment::build(&json, 1.6, &|p| p).unwrap_or_else(|e| fail(e));
            let cached = std::env::var("SAILOR_DRAPE_CACHE").ok().and_then(|d| std::fs::read_to_string(format!("{d}/garment_{gi}.obj")).ok());
            if let Some(txt) = cached { // reuse an earlier drape (same pattern): only shading/rendering changes
                let (mut p, mut u, mut ix) = (vec![], vec![], vec![]);
                for l in txt.lines() { let s: Vec<&str> = l.split_whitespace().collect(); match s.first() { Some(&"v") => p.push(glam::Vec3::new(s[1].parse().unwrap_or(0.0), s[2].parse().unwrap_or(0.0), s[3].parse().unwrap_or(0.0))),
                    Some(&"vt") => u.push([s[1].parse().unwrap_or(0.0), s[2].parse().unwrap_or(0.0)]), Some(&"f") => for k in 1..4 { ix.push(s[k].split('/').next().unwrap_or("1").parse::<u32>().unwrap_or(1) - 1); }, _ => {} } }
                if p.len() == g.pos.len() { g.pos = p; g.uv = u; g.idx = ix; std::env::set_var("SAILOR_DRAPE_STEPS_ONCE", "0"); } }
            eprintln!("{sp}: {} panels, {} vertices, {} triangles, {} seam pairs", g.panel_names.len(), g.pos.len(), g.idx.len() / 3, g.seams.len());
            if let Ok(dir) = std::env::var("SAILOR_EXPORT_SIM") { // hand the sewn-pattern scene to an external cloth solver (libuipc on GPU)
                std::fs::create_dir_all(&dir).ok(); use std::fmt::Write as _;
                if gi == 0 { let mut o = String::new(); for p in &body { let _ = writeln!(o, "v {} {} {}", p.x, p.y, p.z); } for t in b.indices.chunks(3) { let _ = writeln!(o, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1); } std::fs::write(format!("{dir}/body.obj"), o).ok(); }
                let mut o = String::new(); for p in &g.pos { let _ = writeln!(o, "v {} {} {}", p.x, p.y, p.z); } for u in &g.uv { let _ = writeln!(o, "vt {} {}", u[0], u[1]); }
                for t in g.idx.chunks(3) { let _ = writeln!(o, "f {0}/{0} {1}/{1} {2}/{2}", t[0] + 1, t[1] + 1, t[2] + 1); } std::fs::write(format!("{dir}/garment_{gi}_rest.obj"), o).ok();
                let meta = serde_json::json!({"spec": sp, "panel_of": g.panel_of, "panels": g.panel_names, "seams": g.seams, "rest": g.rest.iter().map(|r| [r.x, r.y, r.z]).collect::<Vec<_>>()});
                std::fs::write(format!("{dir}/garment_{gi}.json"), meta.to_string()).ok();
                if gi + 1 == specs.len() { eprintln!("exported sim scene to {dir}"); std::process::exit(0); }
                continue; }
            let layer_col = garment::Collider::new(&collider_pos, &collider_idx, 0.012);
            if gi >= 2 && std::env::var("SAILOR_INFLATE").is_ok() { // outer layers start clear of the layers below: lift every vertex off the body along its normal
                let lift: f32 = std::env::var("SAILOR_INFLATE").ok().and_then(|s| s.parse().ok()).unwrap_or(0.012);
                for v in g.pos.iter_mut() { if let Some((_, n, _)) = col.query(*v, 0.5) { *v += n * lift; } } }
            let nsteps: usize = if std::env::var("SAILOR_DRAPE_STEPS_ONCE").is_ok() { std::env::remove_var("SAILOR_DRAPE_STEPS_ONCE"); 0 } else { std::env::var("SAILOR_DRAPE_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(400) };
            if nsteps == 0 && gi > 0 && std::env::var("SAILOR_RESOLVE").is_ok() { let n = garment::resolve_penetrations(&mut g, &layer_col, 0.004 + 0.002 * gi as f32); if n > 0 { eprintln!("resolved {n} vertices that sat inside the layer below"); } }
            let st = garment::drape(&mut g, if gi == 0 { &col } else { &layer_col }, 0.004 + 0.002 * gi as f32, nsteps);
            eprintln!("drape {:.1}s: seam gap max {:.2} mm mean {:.2} mm, {} body penetrations, max stretch {:.2}, {} self-collision pushes", t0.elapsed().as_secs_f32(), st.max_seam_gap_mm, st.mean_seam_gap_mm, st.body_penetration, st.max_stretch, st.self_hits);
            report.push(serde_json::json!({"spec": sp, "vertices": g.pos.len(), "seam_gap_max_mm": st.max_seam_gap_mm, "body_penetrations": st.body_penetration, "max_stretch": st.max_stretch}));
            let hem_edges = { let (_, _, _, n) = garment::hem_strips(&g, 0.015, 0.0012); n };
            if let Some(r) = report.last_mut() { r["free_edges"] = serde_json::json!(hem_edges); }
            let base = pos.len() as u32; let colr = hexcols.get(gi).copied().unwrap_or(palette[gi % palette.len()]);
            for i in 0..g.pos.len() { pos.push(g.pos[i]); uv.push(g.uv[i]); cols.push(colr); mats.push(10.0); gregion.push(*fabrics.get(gi).unwrap_or(&1.0)); }
            for t in g.idx.chunks(3) { idx.extend_from_slice(&[base + t[0], base + t[1], base + t[2]]); }
            let (hp, hu, hi, free_edges) = if std::env::var("SAILOR_NO_HEMS").is_ok() { (vec![], vec![], vec![], 0) } else { garment::hem_strips(&g, 0.015, 0.0012) };
            { let hb = pos.len() as u32; for i in 0..hp.len() { pos.push(hp[i]); uv.push(hu[i]); cols.push(colr); mats.push(10.0); gregion.push(*fabrics.get(gi).unwrap_or(&1.0)); } for &k in &hi { idx.push(hb + k); } }
            let cb = collider_pos.len() as u32; collider_pos.extend_from_slice(&g.pos); for &k in &g.idx { collider_idx.push(cb + k); }
            let obj: String = g.pos.iter().map(|p| format!("v {} {} {}\n", p.x, p.y, p.z)).chain(g.uv.iter().map(|u| format!("vt {} {}\n", u[0], u[1]))).chain(g.idx.chunks(3).map(|t| format!("f {0}/{0} {1}/{1} {2}/{2}\n", t[0] + 1, t[1] + 1, t[2] + 1))).collect();
            std::fs::write(format!("{out}/garment_{gi}.obj"), obj).ok();
        }
        std::fs::write(format!("{out}/drape.json"), serde_json::to_string_pretty(&report).unwrap_or_default()).ok();
        let mut hair_map: Option<image::RgbaImage> = None; // MakeHuman CC0 hair / brows / lashes (cards bound to the base mesh), shaded with the engine's two-lobe hair model
        let mut eye_img: Option<image::RgbaImage> = None;  // MakeHuman CC0 eyeballs with iris texture (material 11)
        if ["--mh-hair", "--mh-brows", "--mh-lashes", "--mh-eyes"].iter().any(|f| argv(f).is_some()) {
            // MakeHuman assets bind to the original MPFB2 base numbering; the body here is compacted, so rebuild that numbering (NaN = not a body vertex)
            let basev: Vec<glam::Vec3> = b.base_all.iter().map(|p| { let p = glam::Vec3::from(*p); glam::Vec3::new((p.x - c.x) * s, (p.y - lo.y) * s, (p.z - c.z) * s) }).collect(); // same normalisation as the body
            // append one proxy: returns (first vertex, vertex count, texture); mat 8 = hair-like card (strand tangent in colour), 11 = eyeball
            let mut append = |hd: &str, mat: f32| -> (usize, usize, image::RgbaImage, String) {
                let name = std::path::Path::new(hd).file_name().and_then(|s| s.to_str()).unwrap_or("proxy").to_string();
                let mc = mhclo::parse(&std::fs::read_to_string(format!("{hd}/{name}.mhclo")).unwrap_or_else(|e| fail(format!("{hd}: {e}")))).unwrap_or_else(|e| fail(e));
                let fitted = mhclo::fit(&mc, &basev).unwrap_or_else(|e| fail(e));
                let ob = mhclo::parse_obj(&std::fs::read_to_string(format!("{hd}/{}", mc.obj_file)).unwrap_or_else(|e| fail(format!("{hd}: {e}"))));
                let tex_path = ["_diffuse.png", ".png"].iter().map(|x| format!("{hd}/{name}{x}")).find(|p| std::path::Path::new(p).exists());
                let tex = match tex_path { Some(tp) => image::open(&tp).unwrap_or_else(|e| fail(format!("{tp}: {e}"))).to_rgba8(), None if mat == 11.0 => image::RgbaImage::new(1, 1), None => fail(format!("{hd}: no texture for {name}")) };
                let base = pos.len() as u32; let mut map: std::collections::HashMap<(u32, u32), u32> = Default::default(); let mut tan: Vec<glam::Vec3> = vec![];
                for tr in &ob.tris { let mut ids = [0u32; 3];
                    for k in 0..3 { let key = tr[k]; ids[k] = *map.entry(key).or_insert_with(|| { let i = pos.len() as u32; pos.push(fitted[key.0 as usize]); uv.push(ob.vt.get(key.1 as usize).copied().unwrap_or([0.0, 0.0])); cols.push([0.0, 1.0, 0.0]); mats.push(mat); gregion.push(1.0); tan.push(glam::Vec3::ZERO); i }); }
                    let (p0, p1, p2) = (pos[ids[0] as usize], pos[ids[1] as usize], pos[ids[2] as usize]); let (u0, u1, u2) = (uv[ids[0] as usize], uv[ids[1] as usize], uv[ids[2] as usize]);
                    let (e1, e2, dv1, dv2) = (p1 - p0, p2 - p0, u1[1] - u0[1], u2[1] - u0[1]); let d = e1 * dv2 - e2 * dv1; // direction in which uv.y grows (down the strand)
                    for k in 0..3 { tan[(ids[k] - base) as usize] += d; }
                    idx.extend_from_slice(&ids); }
                if mat == 8.0 { for (i, tg) in tan.iter().enumerate() { let n = tg.normalize_or_zero(); cols[base as usize + i] = if n == glam::Vec3::ZERO { [0.0, -1.0, 0.0] } else { [n.x, n.y, n.z] }; } }
                eprintln!("mh-proxy {name}: {} vertices, {} triangles", pos.len() as u32 - base, ob.tris.len());
                (base as usize, pos.len() - base as usize, tex, name) };
            let mut cards: Vec<(usize, usize, image::RgbaImage)> = vec![];
            if let Some(hd) = argv("--mh-hair") { let (b0, n, t, _) = append(&hd, 8.0); cards.push((b0, n, t)); }
            if let Some(hd) = argv("--mh-brows") { let (b0, n, t, _) = append(&hd, 8.0); cards.push((b0, n, t)); }
            if let Some(hd) = argv("--mh-lashes") { let (b0, n, t, _) = append(&hd, 8.0); cards.push((b0, n, t)); }
            if let Some(hd) = argv("--mh-eyes") {
                let (_, _, _, _) = append(&hd, 11.0);
                let col = argv("--eye-color").unwrap_or_else(|| "brown_eye".into()); let ep = format!("{}/../materials/{col}.png", hd.trim_end_matches('/'));
                eye_img = Some(image::open(&ep).unwrap_or_else(|e| fail(format!("{ep}: {e}"))).to_rgba8()); }
            if !cards.is_empty() { // one atlas for hair, brows and lashes: textures side by side, uv.x remapped
                let sz = 1024u32; let mut atlas = image::RgbaImage::new(sz * cards.len() as u32, sz);
                for (k, (b0, n, t)) in cards.iter().enumerate() {
                    let r = image::imageops::resize(t, sz, sz, image::imageops::FilterType::Triangle); image::imageops::replace(&mut atlas, &r, (k as u32 * sz) as i64, 0);
                    for i in *b0..*b0 + *n { uv[i][0] = (uv[i][0].clamp(0.0, 1.0) + k as f32) / cards.len() as f32; } }
                hair_map = Some(atlas); }
        }
        // everything above this line is pushed to the combined arrays; `region` must cover every vertex
        let mut region = vec![1.0f32; body.len()]; region.extend(gregion);
        region.resize(pos.len(), 1.0);
        let mut hm = hero_render::build_mesh_ex(&pos, &uv, &idx, &region, &mats, &cols, image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 200, 200, 255])));
        hm.hair_map = hair_map; hm.eye_map = eye_img; hm.fabrics = fablib;
        let shots = vec![
            hero_render::Shot { name: "drape_front".into(), eye: glam::Vec3::new(0.0, 1.05, 5.2), target: glam::Vec3::new(0.0, 0.88, 0.0), fov_deg: 22.0, w: 1000, h: 1250 },
            hero_render::Shot { name: "drape_three_quarter".into(), eye: glam::Vec3::new(-2.6, 1.15, 4.5), target: glam::Vec3::new(0.0, 0.88, 0.0), fov_deg: 22.0, w: 1000, h: 1250 },
            hero_render::Shot { name: "drape_back".into(), eye: glam::Vec3::new(0.0, 1.05, -5.2), target: glam::Vec3::new(0.0, 0.88, 0.0), fov_deg: 22.0, w: 1000, h: 1250 },
            hero_render::Shot { name: "drape_detail".into(), eye: glam::Vec3::new(-0.25, 1.25, 0.75), target: glam::Vec3::new(0.0, 1.15, 0.05), fov_deg: 22.0, w: 1000, h: 1000 } ];
        match hero_render::render(&hm, &shots, samples, &out) { Ok(p) => println!("{}", p.join("\n")), Err(e) => fail(e) }
        return;
    }
    if let Some(dir) = std::env::args().skip_while(|a| a != "--hero-render").nth(1) {
        let fail = |e: String| -> ! { eprintln!("{e}"); std::process::exit(2) };
        let arg = |k: &str| std::env::args().skip_while(|a| a != k).nth(1);
        let glb = std::env::args().skip_while(|a| a != "--hero-render").nth(2).unwrap_or_else(|| fail("usage: --hero-render <mpfb2 dir> <glb>".into()));
        let out = arg("--out").unwrap_or("hero_out".into()); std::fs::create_dir_all(&out).unwrap_or_else(|e| fail(e.to_string()));
        let samples: u32 = arg("--samples").and_then(|s| s.parse().ok()).unwrap_or(16);
        let body0 = anny_import::load_dir(&dir).unwrap_or_else(|e| fail(e));
        let target = char_fit::load_glb(&glb).unwrap_or_else(|e| fail(e));
        let mut tex = target.texture.clone().unwrap_or_else(|| fail("generated character has no base-colour texture".into()));
        let fit = char_fit::fit_body(&body0, &target, 12);
        let (fb, sets) = body_rig::add_twist_bones(&fit.body);
        let rig = char_fit::transfer_weights(&fb, &target);
        let mesh = anny_import::BodyData { orig_index: vec![], base_all: vec![], positions: rig.pos.iter().map(|p| p.to_array()).collect(), indices: rig.idx.clone(), bones: rig.bones.clone(), skin: rig.skin.clone() };
        let region = hero_render::skin_region(&mesh.bones, &mesh.skin);
        // --ict <FaceXModel dir>: replace the generated face with the fitted ICT head (eyes, teeth, lashes, 52-shape rig base)
        let mut skin_maps = None; let mut hair_map = None; let mut eye_map = None; let mut body_maps = None; let mut gate: Vec<(String, bool, String)> = vec![];
        let n_gen = mesh.positions.len();
        let (mut gcols, mut glum) = material_maps::vertex_lum(&rig.uv, &tex);
        { // repair the AI's baked dark smears on the torso garments (shirt blotch) before any map is derived from the texture
          let rest_t = body_rig::rest_positions(&mesh); let _ = rest_t;
          let torso: Vec<bool> = (0..rig.uv.len()).map(|i| { let mut b = (0usize, -1.0f32); for (j, w) in mesh.skin[i] { if w > b.1 { b = (j as usize, w); } } mesh.bones[b.0].name.contains("spine") }).collect();
          let fixed = material_maps::inpaint_blotches(&mut tex, &rig.uv, &rig.idx, &glum, &torso, 0.22);
          eprintln!("texture blotches repaired: {fixed} texels"); let r = material_maps::vertex_lum(&rig.uv, &tex); gcols = r.0; glum = r.1; }
        let ghw = material_maps::head_weights(&mesh.bones, &mesh.skin);
        let bare = hero_render::skin_region(&mesh.bones, &mesh.skin); let vclass = material_maps::vertex_class(&mesh.bones, &mesh.skin, &gcols, &ghw, &bare);
        let delit = material_maps::delight(&rig.pos, &rig.idx, &glum);
        let t0 = std::time::Instant::now(); let mat_map = material_maps::bake(&rig.uv, &rig.idx, &vclass, &tex, 2048);
        eprintln!("material map baked in {:.1}s", t0.elapsed().as_secs_f32()); mat_map.save(format!("{out}/material_map.png")).ok();
        let mut tone_ratio = glam::Vec3::ONE;
        let (mut mesh, uv, mats, cols, region, eyes) = match arg("--ict") {
            Some(ict_dir) => {
                let ict = head_swap::load(&ict_dir).unwrap_or_else(|e| fail(e));
                let rest0 = body_rig::rest_positions(&mesh);
                // ---- layered character: garments from the generated mesh, the real body underneath, the rigged head on its neck
                let lo = rest0.iter().fold(f32::MAX, |a, p| a.min(p.y)); let hi = rest0.iter().fold(f32::MIN, |a, p| a.max(p.y)); let upm = (hi - lo) / 1.72; eprintln!("units per metre: {upm:.3}");
                let grp = |keys: &[&str]| -> Vec<f32> { let on: Vec<bool> = mesh.bones.iter().map(|b| keys.iter().any(|k| b.name.contains(k))).collect();
                    mesh.skin.iter().map(|s| s.iter().map(|(j, w)| if on[*j as usize] { *w } else { 0.0 }).sum()).collect() };
                let hands = grp(&["hand", "index", "middle", "ring", "pinky", "thumb"]); let arms_neck = grp(&["lowerarm", "neck"]);
                let fbp: Vec<glam::Vec3> = fb.positions.iter().map(|p| glam::Vec3::from(*p)).collect(); let fbi: Vec<u32> = (0..fbp.len() as u32).collect();
                let near_body = head_swap::nearest_index(&fbp, &fbi, 0.01 * upm);
                let skin_like: Vec<bool> = gcols.iter().enumerate().map(|(i, c)| { let br = c[2] / c[0].max(1e-3);
                    let on_body = near_body(rest0[i]).map_or(false, |x| x.1 < 0.009 * upm);
                    let _ = on_body; head_swap::is_skin(*c) && (hands[i] > 0.5 || arms_neck[i] > 0.5 && (br > 0.40 || hands[i] > 0.15) || arms_neck[i] > 0.12 && br > 0.55) }).collect();
                let garment: Vec<bool> = (0..n_gen).map(|i| !skin_like[i] && ghw[i] < 0.5).collect();
                                let fore: Vec<f32> = { let a = grp(&["lowerarm"]); let b = grp(&["neck"]); a.iter().zip(&b).map(|(x, y)| x + y).collect() }; let fore_only = grp(&["lowerarm"]); let hy_b = mesh.bones.iter().find(|b| b.name == "head").map(|b| b.head[1]).unwrap_or(0.0); let hx_b = mesh.bones.iter().find(|b| b.name == "head").map(|b| b.head[0]).unwrap_or(0.0);
                let neckw = grp(&["neck"]);
                let skin_ref: [f32; 3] = { let mut v: Vec<[f32; 3]> = (0..n_gen).filter(|&i| hands[i] > 0.6 && head_swap::is_skin(gcols[i])).map(|i| gcols[i]).collect(); if v.is_empty() { [0.6, 0.4, 0.3] } else { let n = v.len(); let mut o = [0.0; 3]; for k in 0..3 { v.sort_by(|a, b| a[k].partial_cmp(&b[k]).unwrap()); o[k] = v[n / 2][k]; } o } }; eprintln!("skin reference colour {:?}", skin_ref);
                let cuff_skin = |t: &[u32]| t.iter().all(|&k| head_swap::is_skin(gcols[k as usize]) && fore[k as usize] > 0.5) || t.iter().any(|&k| fore_only[k as usize] > 0.35)
                    || t.iter().all(|&k| head_swap::is_skin(gcols[k as usize]) && neckw[k as usize] > 0.2)
                    || t.iter().all(|&k| { let p = rest0[k as usize]; let c = gcols[k as usize]; ((c[0] - skin_ref[0]).powi(2) + (c[1] - skin_ref[1]).powi(2) + (c[2] - skin_ref[2]).powi(2)).sqrt() < 0.12
                        && (p.y - hy_b) / upm > -0.36 && (p.y - hy_b) / upm < -0.06 && (p.x - hx_b).abs() < 0.055 * upm });
                let (gidx0, g_islands): (Vec<u32>, usize) = body_layer::prune_islands(&rig.idx.chunks(3).filter(|t| t.iter().all(|&k| garment[k as usize]) && !cuff_skin(t)).flatten().copied().collect::<Vec<u32>>(), &rest0, 300); let mut gidx0 = gidx0;
                if std::env::var("SAILOR_DEBUG_COMP").is_ok() { for (n, c, col, _) in body_layer::components(&gidx0, &rest0, &gcols).iter().take(40) { eprintln!("comp tris={n} centre=({:.3},{:.3},{:.3}) dy_from_head={:.3} col=({:.2},{:.2},{:.2})", c.x, c.y, c.z, (c.y - hy_b) / upm, col[0], col[1], col[2]); } }
                if std::env::var("SAILOR_DEBUG_DUMP").is_ok() { let mut s = String::new(); for tr in gidx0.chunks(3) { let c = (rest0[tr[0] as usize] + rest0[tr[1] as usize] + rest0[tr[2] as usize]) / 3.0; if (c.y - hy_b) / upm > -0.45 && (c.y - hy_b) / upm < 0.02 { let g = gcols[tr[0] as usize]; let nw = neckw[tr[0] as usize]; s += &format!("{:.4} {:.4} {:.4} {:.3} {:.3} {:.3} {:.2}\n", c.x, c.y, c.z, g[0], g[1], g[2], nw); } } std::fs::write("/tmp/neckdump.txt", s).ok(); }
                eprintln!("garment cleanup: {g_islands} triangles in floating islands removed");
                let spine_like: Vec<bool> = (0..n_gen).map(|i| { let mut b = (0usize, -1.0f32); for (j, w) in mesh.skin[i] { if w > b.1 { b = (j as usize, w); } } mesh.bones[b.0].name.contains("spine") || mesh.bones[b.0].name.contains("pelvis") }).collect();
                { // torso garments are closed solids: where the outer face is torn, the inner face shows as a black void. Drop triangles that face the body axis.
                                    let spine_b = |n: &str| n.starts_with("spine") || n == "pelvis";
                  let ax: Vec<(glam::Vec3, glam::Vec3)> = mesh.bones.iter().filter(|b| spine_b(&b.name)).map(|b| (glam::Vec3::from(b.head), glam::Vec3::from(b.tail))).collect();
                  let (h0, t0) = (ax.iter().fold(glam::Vec3::splat(f32::MAX), |a, x| a.min(x.0)), ax.iter().fold(glam::Vec3::splat(f32::MIN), |a, x| a.max(x.1)));
                  let _ = (h0, t0);
                  let axis_pt = |p: glam::Vec3| -> glam::Vec3 { let mut best = (f32::MAX, p); for (h, tl) in &ax { let ab = *tl - *h; let u = ((p - *h).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0); let q = *h + ab * u; let d = (p - q).length(); if d < best.0 { best = (d, q); } } best.1 };
                  let facing_in = |tri: &[u32]| -> f32 { let (a, b, c) = (rest0[tri[0] as usize], rest0[tri[1] as usize], rest0[tri[2] as usize]); let n = (b - a).cross(c - a).normalize_or_zero(); let ctr = (a + b + c) / 3.0; n.dot((ctr - axis_pt(ctr)).normalize_or_zero()) };
                  let torso_tris: Vec<usize> = (0..gidx0.len() / 3).filter(|&k| gidx0[k * 3..k * 3 + 3].iter().all(|&v| spine_like[v as usize])).collect();
                  let out = torso_tris.iter().filter(|&&k| facing_in(&gidx0[k * 3..k * 3 + 3]) > 0.0).count(); let flip = out * 2 < torso_tris.len();
                  let kill: std::collections::HashSet<usize> = torso_tris.iter().copied().filter(|&k| { let f = facing_in(&gidx0[k * 3..k * 3 + 3]); if flip { f > 0.5 } else { f < -0.5 } }).collect();
                  eprintln!("torso inner faces removed: {} of {} (flip={flip})", kill.len(), torso_tris.len());
                  gidx0 = gidx0.chunks(3).enumerate().filter(|(k, _)| !kill.contains(k)).flat_map(|(_, t)| t.iter().copied()).collect(); }
                let (fill, _nv) = (body_layer::fill_hole_clusters(&rest0, &gidx0, &spine_like, 20, 400, 0.20 * upm), vec![] as Vec<(glam::Vec3, usize)>);
                eprintln!("hole fill: {} triangles close torso gaps in the garments", fill.len() / 3); gidx0.extend_from_slice(&fill);
                let mut gclean = rest0.clone(); let nb = body_layer::smooth_boundary(&mut gclean, &gidx0); eprintln!("cuff/hem cleanup: {nb} boundary vertices smoothed");
                let gidx = gidx0.clone();
                let mut gn = hero_render::welded_normals(&rest0, &rig.idx);
                { // orient outward: signed volume of the generated surface
                  let vol: f32 = rig.idx.chunks(3).map(|t| rest0[t[0] as usize].dot(rest0[t[1] as usize].cross(rest0[t[2] as usize]))).sum();
                  if vol < 0.0 { for n in gn.iter_mut() { *n = -*n; } eprintln!("generated mesh winds inward: normals flipped for conforming"); } }
                let gids: Vec<u32> = (0..n_gen as u32).filter(|&i| garment[i as usize]).collect();
                let btris = body_layer::uv_tris(&dir).unwrap_or_else(|e| fail(e));
                                // fitted shape (matches the garments), natural base-body hands blended in at the wrists
                let natural = body_layer::retarget_body(&body0, &fit.body.bones);
                let hw0: Vec<f32> = { let on: Vec<bool> = fb.bones.iter().map(|b| ["hand", "index", "middle", "ring", "pinky", "thumb", "lowerarm"].iter().any(|k| b.name.contains(k))).collect();
                    fb.skin.iter().map(|s| s.iter().map(|(j, w)| if on[*j as usize] { *w } else { 0.0 }).sum()).collect() };
                // the anatomical body is kept whole: no blending toward the garment-fitted shape
                let bpos0: Vec<glam::Vec3> = { let al = body_layer::align_to_garments(&natural, &fb.bones, &fb.skin, &rest0, &garment); body_layer::smooth_displacement(&natural, &al, &fb.indices, 25) };
                let near_gen_ids: Vec<u32> = (0..n_gen as u32).collect(); let near_gen = head_swap::nearest_index(&rest0, &near_gen_ids, 0.01 * upm);
                let bgrp = |keys: &[&str]| -> Vec<f32> { let on: Vec<bool> = fb.bones.iter().map(|b| keys.iter().any(|k| b.name.contains(k))).collect();
                    fb.skin.iter().map(|s| s.iter().map(|(j, w)| if on[*j as usize] { *w } else { 0.0 }).sum()).collect() };
                let bhands = bgrp(&["hand", "index", "middle", "ring", "pinky", "thumb"]); let bhead = material_maps::head_weights(&fb.bones, &fb.skin);
                let clothed: Vec<f32> = bpos0.iter().enumerate().map(|(i, p)| { if bhands[i] > 0.5 || bhead[i] > 0.5 { return 0.0; }
                    near_gen(*p).map_or(0.0, |(j, _)| if garment[j as usize] { 1.0 } else { 0.0 }) }).collect();
                let (bfore, blegs, bfeet) = (bgrp(&["lowerarm"]), bgrp(&["thigh", "calf", "pelvis"]), bgrp(&["foot", "ball"]));
                let depth: Vec<f32> = (0..bpos0.len()).map(|i| upm * if bhands[i] > 0.02 { 0.0 } else { 0.025 * (1.0 - bfore[i]) * (1.0 - bfeet[i]) + 0.0 * bfore[i] + 0.015 * bfeet[i] + 0.0 * blegs[i] }).collect();
                let _ = (&gn, &gids, &clothed, &depth, &bfore, &blegs, &bfeet);
                let bpos_a = bpos0.clone();
                let bhw = material_maps::head_weights(&fb.bones, &fb.skin); let bneck = bgrp(&["neck"]);
                let (bpos, b_adj, b_still) = body_layer::fit_body_inside(&bpos_a, &fb.indices, &fb.bones, &fb.skin, &gclean, &gidx0, 0.004 * upm);
                let engine_garments = std::env::var("SAILOR_TRELLIS_GARMENTS").is_err();
                let (shell_pos, shell_idx, shell_src) = if engine_garments { body_layer::build_shell(&bpos, &fb.indices, &fb.bones, &fb.skin, &gclean, &gidx0, upm) } else { (vec![], vec![], vec![]) };
                let fitted_g = gclean.clone(); let gidx = if engine_garments { vec![] } else { gidx0.clone() };
                if engine_garments { // the engine owns the cloth: the invariant is clearance between the final cloth shell and the body under it, plus real coverage
                    let clothed: Vec<usize> = (0..shell_pos.len()).filter(|&i| (shell_pos[i] - bpos[i]).length() > 1e-6).collect();
                    let min_clear = clothed.iter().map(|&i| (shell_pos[i] - bpos[i]).length()).fold(f32::MAX, f32::min) / upm * 1000.0;
                    gate.push(("body_inside_garments".into(), clothed.len() > 3_000 && min_clear >= 3.9, format!("{} body vertices under engine cloth, minimum clearance {:.1} mm (AI-mesh fit: {} of {} still outside the generated garments, informational)", clothed.len(), min_clear, b_still, bpos.len())));
                } else {
                gate.push(("body_inside_garments".into(), (b_still as f32) < 0.03 * bpos.len() as f32, format!("{b_adj} body vertices compressed under cloth, {b_still} still outside"))); }
                let (mut lpos, mut luv, mut lskin, mut lreg, mut lidx) = (fitted_g.clone(), rig.uv.clone(), mesh.skin.clone(), region.clone(), if std::env::var("SAILOR_DEBUG").as_deref() == Ok("bodyonly") { vec![] } else { gidx.clone() });
                let body_base = lpos.len(); let mut dup: std::collections::HashMap<(u32, u32, u32), u32> = std::collections::HashMap::new();
                let no_body = std::env::var("SAILOR_DEBUG").as_deref() == Ok("nobody");
                for t in &btris { if no_body || t.iter().any(|c| bhw[c.0 as usize] > 0.5) { continue; }
                    for c in t { let key = (c.0, (c.1[0] * 1e6) as u32, (c.1[1] * 1e6) as u32);
                        let id = *dup.entry(key).or_insert_with(|| { lpos.push(bpos[c.0 as usize]); luv.push([c.1[0], 1.0 - c.1[1]]); lskin.push(fb.skin[c.0 as usize]); lreg.push(1.0); (lpos.len() - 1) as u32 });
                        lidx.push(id); } }
                let body_n = lpos.len() - body_base; let mut shell_cols: Vec<[f32; 3]> = vec![];
                if engine_garments { let sb = lpos.len() as u32;
                    let sh = body_layer::texture_shell(&shell_pos, &shell_idx, &(0..shell_pos.len() as u32).collect::<Vec<u32>>(), &shell_src, &gclean, &rig.uv, &gidx0, &tex);
                    for i in 0..sh.pos.len() { lpos.push(sh.pos[i]); luv.push(sh.uv[i]); lskin.push(fb.skin[sh.body_src[i] as usize]); lreg.push(region[sh.gen_src[i] as usize]); }
                    for &k in &sh.idx { lidx.push(sb + k); } shell_cols = sh.col.clone();
                    let q = body_layer::shell_quality(&sh.pos, &sh.idx, &sh.col, upm);
                    gate.push(("cloth_no_floating_shards".into(), q.shards == 0, format!("{} detached cloth fragments", q.shards)));
                    gate.push(("cloth_openings_clean".into(), q.loops >= 1 && q.loops <= 12, format!("{} open boundary loops (neck, sleeves, hems, ankles expected)", q.loops)));
                    gate.push(("cloth_no_spikes_or_degenerates".into(), q.max_edge_mm < 30.0 && q.bad_tris == 0 && q.non_manifold == 0, format!("longest cloth edge {:.1} mm, {} degenerate triangles, {} non-manifold edges", q.max_edge_mm, q.bad_tris, q.non_manifold)));
                    gate.push(("cloth_colour_not_black".into(), q.dark_frac < 0.03, format!("{:.2}% near-black cloth vertices", q.dark_frac * 100.0))); }
                eprintln!("layers: {} garment triangles kept of {}, body {} triangles / {} vertices", gidx.len() / 3, rig.idx.len() / 3, (lidx.len() - gidx.len()) / 3, body_n);
                let mut a = head_swap::assemble_layered(&lpos, &luv, &lidx, &rig.idx, n_gen, &mesh.bones, &lskin, &lreg, &tex, &ict);
                for i in body_base..body_base + body_n { a.mats[i] = 9.0; a.cols[i] = [0.0, 1.0, 0.0]; }
                if engine_garments { let sb = body_base + body_n; for i in 0..shell_cols.len() { a.mats[sb + i] = 10.0; a.cols[sb + i] = shell_cols[i]; } }
                { // the rigged ICT neck owns the neck: the body's open top rim is pulled up onto the ICT neck base and the pull fades down the chest, so skin runs unbroken from the head into the body
                  { // clean neck: drop the head model's flared lower-neck flange and loft a straight tube from the remaining boundary loop down to the chest
                    let ids: Vec<u32> = (0..a.pos.len() as u32).filter(|&i| a.mats[i as usize] == 1.0).collect();
                    let my = ids.iter().map(|&i| a.pos[i as usize].y).fold(f32::MAX, f32::min); let ycut = my + 0.03 * upm; let ybot = my - 0.0 * upm;
                    let before = a.idx.len();
                    let kept: Vec<u32> = a.idx.chunks(3).filter(|tr| !(tr.iter().all(|&k| a.mats[k as usize] == 1.0) && tr.iter().any(|&k| a.pos[k as usize].y < ycut))).flatten().copied().collect();
                    let mut ec: std::collections::HashMap<(u32, u32), u32> = Default::default();
                    for tr in kept.chunks(3) { if !tr.iter().all(|&k| a.mats[k as usize] == 1.0) { continue; } for k in 0..3 { let (x, y) = (tr[k], tr[(k + 1) % 3]); *ec.entry((x.min(y), x.max(y))).or_insert(0) += 1; } }
                    let mut bset: std::collections::BTreeSet<u32> = Default::default();
                    for ((x, y), c) in &ec { if *c == 1 && a.pos[*x as usize].y < ycut + 0.03 * upm && a.pos[*y as usize].y < ycut + 0.03 * upm { bset.insert(*x); bset.insert(*y); } }
                    if bset.len() >= 24 { let bl: Vec<u32> = bset.into_iter().collect();
                        let c = bl.iter().fold(glam::Vec3::ZERO, |s, &i| s + a.pos[i as usize]) / bl.len() as f32;
                        let angs: std::collections::HashMap<u32, f32> = bl.iter().map(|&i| (i, (a.pos[i as usize].z - c.z).atan2(a.pos[i as usize].x - c.x))).collect();
                        let mut bl = bl; bl.sort_by(|x, y| angs[x].partial_cmp(&angs[y]).unwrap());
                        let rt = bl.iter().map(|&i| (a.pos[i as usize].x - c.x).hypot(a.pos[i as usize].z - c.z)).sum::<f32>() / bl.len() as f32 * 0.98;
                        let top_y = bl.iter().map(|&i| a.pos[i as usize].y).sum::<f32>() / bl.len() as f32; let rings = 6usize; let low = ybot - 0.09 * upm;
                        let mut idx = kept.clone(); let mut prev: Vec<u32> = bl.clone();
                        for k in 1..=rings { let tk = k as f32 / rings as f32; let sm = tk * tk * (3.0 - 2.0 * tk); let y = top_y + (low - top_y) * tk; let mut cur: Vec<u32> = vec![];
                            for &i in &bl { let p = a.pos[i as usize]; let th = angs[&i]; let rk = rt * (1.0 + 0.35 * sm * sm); let tgt = glam::Vec3::new(c.x + rk * th.cos(), y, c.z + rk * th.sin());
                                let np = glam::Vec3::new(p.x, y, p.z).lerp(tgt, sm); a.pos.push(np); a.uv.push(a.uv[i as usize]); a.region.push(a.region[i as usize]); a.mats.push(1.0); a.cols.push(a.cols[i as usize]); a.skin.push(a.skin[i as usize]); cur.push((a.pos.len() - 1) as u32); }
                            let m = bl.len(); for s in 0..m { let s1 = (s + 1) % m; idx.extend_from_slice(&[prev[s], prev[s1], cur[s], prev[s1], cur[s1], cur[s]]); }
                            prev = cur; }
                        // orient outward: majority of loft triangles must face away from the axis
                        let mut out = 0i32; for tr in idx[kept.len()..].chunks(3) { let (p0, p1, p2) = (a.pos[tr[0] as usize], a.pos[tr[1] as usize], a.pos[tr[2] as usize]); let nrm = (p1 - p0).cross(p2 - p0); let mid = (p0 + p1 + p2) / 3.0; let rad = glam::Vec3::new(mid.x - c.x, 0.0, mid.z - c.z); out += if nrm.dot(rad) > 0.0 { 1 } else { -1 }; }
                        
                        if out < 0 { for tr in idx[kept.len()..].chunks_mut(3) { tr.swap(1, 2); } }
                        { // plug the small cracks left where the head model's boundary order differs from the angular order: fan-fill every small boundary loop in the neck zone
                          let mut dir: std::collections::HashMap<(u32, u32), (u32, u32, u32)> = Default::default(); let mut cnt: std::collections::HashMap<(u32, u32), u32> = Default::default();
                          for tr in idx.chunks(3) { if !tr.iter().all(|&k| a.mats[k as usize] == 1.0) { continue; } for k in 0..3 { let (x, y) = (tr[k], tr[(k + 1) % 3]); *cnt.entry((x.min(y), x.max(y))).or_insert(0) += 1; dir.insert((x, y), (x, y, 0)); } }
                          let mut next: std::collections::HashMap<u32, Vec<u32>> = Default::default();
                          for (&(x, y), _) in &dir { if cnt[&(x.min(y), x.max(y))] == 1 && a.pos[x as usize].y < ycut + 0.06 * upm && a.pos[x as usize].y > low + 0.01 * upm { next.entry(x).or_default().push(y); } }
                          let mut seen: std::collections::HashSet<u32> = Default::default(); let mut filled = 0usize;
                          let starts: Vec<u32> = next.keys().copied().collect();
                          for s in starts { if seen.contains(&s) { continue; } let mut lp = vec![s]; let mut cur = s; let mut ok = false;
                              for _ in 0..40 { let nx = match next.get(&cur).and_then(|v| v.first()) { Some(&n) => n, None => break }; if nx == s { ok = true; break; } if lp.contains(&nx) { break; } lp.push(nx); cur = nx; }
                              for v in &lp { seen.insert(*v); }
                              if ok && lp.len() >= 3 && lp.len() <= 36 { for i in 1..lp.len() - 1 { idx.extend_from_slice(&[lp[0], lp[i + 1], lp[i]]); } filled += 1; } }
                          eprintln!("neck: {filled} small cracks plugged"); }
                        a.idx = idx; eprintln!("neck: lofted a clean {}-vertex tube (radius {:.1} mm) after removing {} flange triangles", bl.len(), rt / upm * 1000.0, (before - kept.len()) / 3); } }
                  let ict_ids0: Vec<u32> = (0..a.pos.len() as u32).filter(|&i| a.mats[i as usize] == 1.0).collect();
                  let miny = ict_ids0.iter().map(|&i| a.pos[i as usize].y).fold(f32::MAX, f32::min); let cut = miny + 0.07 * upm;
                  let (b0c, b1c) = (body_base as u32, (body_base + body_n) as u32);
                  let neck_wt = |i: usize| -> f32 { a.skin[i].iter().filter(|(j, _)| fb.bones[*j as usize].name.contains("neck")).map(|(_, w)| *w).sum() };
                  let mut neck_folds: Option<(usize, usize)> = None;
                  { // collapse the ICT lower-neck flange into a straight tube: no plate, no cut edge
                    let ring: Vec<glam::Vec3> = ict_ids0.iter().map(|&i| a.pos[i as usize]).filter(|p| p.y >= cut && p.y < cut + 0.03 * upm).collect();
                    if !ring.is_empty() { let c = ring.iter().fold(glam::Vec3::ZERO, |s, p| s + *p) / ring.len() as f32;
                      let r = ring.iter().map(|p| ((p.x - c.x).powi(2) + (p.z - c.z).powi(2)).sqrt()).sum::<f32>() / ring.len() as f32;
                      let mut moved = 0;
                      for &i in &ict_ids0 { let p = a.pos[i as usize]; if p.y < cut { let (dx, dz) = (p.x - c.x, p.z - c.z); let d = (dx * dx + dz * dz).sqrt(); let rr = r * 0.97;
                          if d > rr { let s = rr / d; a.pos[i as usize].x = c.x + dx * s; a.pos[i as usize].z = c.z + dz * s; moved += 1; } } }
                      { // relax the pleats the collapse leaves: Laplacian smoothing of the lower neck, fading out toward the jaw so the face never moves
                        let mut nb: std::collections::HashMap<u32, Vec<u32>> = Default::default();
                        for tr in a.idx.chunks(3) { if tr.iter().all(|&k| a.mats[k as usize] == 1.0) { for k in 0..3 { nb.entry(tr[k]).or_default().push(tr[(k + 1) % 3]); nb.entry(tr[k]).or_default().push(tr[(k + 2) % 3]); } } }
                        let fade = |y: f32| -> f32 { ((cut + 0.02 * upm - y) / (0.02 * upm)).clamp(0.0, 1.0) };
                        for _ in 0..30 { let p0 = a.pos.clone(); for (&i, l) in &nb { let w = fade(p0[i as usize].y); if w <= 0.0 { continue; }
                            let avg = l.iter().fold(glam::Vec3::ZERO, |s, &j| s + p0[j as usize]) / l.len() as f32; a.pos[i as usize] = p0[i as usize].lerp(avg, 0.5 * w); } } }
                      { // measurable neck defect: sharp folds (pleats, wedges) between neighbouring neck triangles
                        let zone = |p: glam::Vec3| p.y < cut + 0.03 * upm;
                        let mut em: std::collections::HashMap<(u32, u32), Vec<glam::Vec3>> = Default::default();
                        for tr in a.idx.chunks(3) { if !tr.iter().all(|&k| a.mats[k as usize] == 1.0 && zone(a.pos[k as usize])) { continue; }
                            let (p0, p1, p2) = (a.pos[tr[0] as usize], a.pos[tr[1] as usize], a.pos[tr[2] as usize]); let nrm = (p1 - p0).cross(p2 - p0); if nrm.length() < 1e-12 { continue; } let nrm = nrm.normalize();
                            for k in 0..3 { let (x, y) = (tr[k], tr[(k + 1) % 3]); em.entry((x.min(y), x.max(y))).or_default().push(nrm); } }
                        let folds = em.values().filter(|v| v.len() == 2 && v[0].dot(v[1]) < 0.5).count(); let total = em.values().filter(|v| v.len() == 2).count().max(1);
                        neck_folds = Some((folds, total)); }
                      eprintln!("neck: {moved} ICT flange vertices collapsed to a tube of radius {:.1} mm", r / upm * 1000.0); } }
                  let n_before = a.idx.len();
                  let keep: Vec<u32> = a.idx.chunks(3).filter(|tr| { let is_body = tr.iter().all(|&k| k >= b0c && k < b1c); let is_ict = tr.iter().all(|&k| a.mats[k as usize] == 1.0);
                      if is_ict { return true; }
                      if is_body { return !(tr.iter().any(|&k| neck_wt(k as usize) > 0.3) && tr.iter().any(|&k| a.pos[k as usize].y > cut - 0.045 * upm)); } true }).flatten().copied().collect();
                  eprintln!("neck: cut at {cut:.3}, {} triangles (ICT flange / body neck overlap) removed", (n_before - keep.len()) / 3); a.idx = keep;
                  let ict_ids: Vec<u32> = ict_ids0.iter().copied().filter(|&i| a.pos[i as usize].y >= cut - 0.07 * upm).collect();
                  let ict_pos = a.pos.clone(); let nearx = head_swap::nearest_index(&ict_pos, &ict_ids, 0.14 * upm);
                  let (b0, b1) = (body_base as u32, (body_base + body_n) as u32);
                  let q = |p: glam::Vec3| ((p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32);
                  let mut wid: std::collections::HashMap<(i32, i32, i32), u32> = Default::default(); let mut wof = vec![0u32; a.pos.len()];
                  for i in b0..b1 { let n = wid.len() as u32; wof[i as usize] = *wid.entry(q(a.pos[i as usize])).or_insert(n); }
                  let mut ec: std::collections::HashMap<(u32, u32), u32> = Default::default();
                  for tr in a.idx.chunks(3) { if !tr.iter().all(|&k| k >= b0 && k < b1) { continue; } for k in 0..3 { let (x, y) = (wof[tr[k] as usize], wof[tr[(k + 1) % 3] as usize]); *ec.entry((x.min(y), x.max(y))).or_insert(0) += 1; } }
                  let top = (b0..b1).map(|i| a.pos[i as usize].y).fold(f32::MIN, f32::max);
                  let mut rim = vec![false; wid.len()]; let mut wpos = vec![glam::Vec3::ZERO; wid.len()]; let mut wadj: Vec<Vec<u32>> = vec![vec![]; wid.len()];
                  for i in b0..b1 { wpos[wof[i as usize] as usize] = a.pos[i as usize]; }
                  for ((x, y), n) in &ec { wadj[*x as usize].push(*y); wadj[*y as usize].push(*x); if *n == 1 && wpos[*x as usize].y > top - 0.16 * upm && wpos[*y as usize].y > top - 0.16 * upm { rim[*x as usize] = true; rim[*y as usize] = true; } }
                  let mut d = vec![glam::Vec3::ZERO; wid.len()]; let mut nrim = 0;
                  for w in 0..wid.len() { if rim[w] { if let Some((j, _)) = nearx(wpos[w]) { d[w] = ict_pos[j as usize] - wpos[w]; nrim += 1; } } }
                  for _ in 0..14 { let d0 = d.clone(); for w in 0..wid.len() { if rim[w] || wadj[w].is_empty() { continue; } d[w] = wadj[w].iter().fold(glam::Vec3::ZERO, |s, &j| s + d0[j as usize]) / wadj[w].len() as f32 * 0.88; } }
                  for i in b0..b1 { a.pos[i as usize] += d[wof[i as usize] as usize]; }
                  eprintln!("neck: {nrim} body rim vertices joined to the ICT neck base");
                  if let Some((f, tot)) = neck_folds { gate.push(("neck_smooth".into(), (f as f32) < 0.01 * tot as f32, format!("{f} sharp folds (>60 degrees) in {tot} neck edges"))); } }
                let bm = body_layer::marks(&fb.bones, &bpos0, upm);
                let bpm: Vec<glam::Vec3> = bpos0.iter().map(|p| *p / upm).collect(); let tone = a.skin_tone;
                let t1 = std::time::Instant::now();
                let bmaps = skin_maps::bake_with(&bpm, &btris, 1, 4096, tone, &move |p| skin_maps::shade_body(p, &bm, tone, 17));
                eprintln!("body skin maps baked 4096x4096 in {:.1}s", t1.elapsed().as_secs_f32());
                bmaps.albedo.save(format!("{out}/body_albedo.png")).ok(); bmaps.detail.save(format!("{out}/body_detail.png")).ok();
                gate.push(("full_body_skin_layer".into(), body_n > 9_000 && bmaps.albedo.width() >= 4096, format!("{} body vertices, {}x{} maps", body_n, bmaps.albedo.width(), bmaps.albedo.height())));
                gate.push(("generated_skin_removed".into(), gidx0.len() < rig.idx.len(), format!("{} generated skin/head triangles dropped", (rig.idx.len() - gidx0.len()) / 3)));
                body_maps = Some((bmaps.albedo, bmaps.detail));
                eprintln!("head swap: {} face points, fit rms {:.2} mm, {} generated face triangles removed", a.target_points, a.fit_rms_mm, a.removed_tris);
                a.maps.albedo.save(format!("{out}/skin_albedo.png")).ok(); a.maps.detail.save(format!("{out}/skin_detail.png")).ok();
                skin_maps = Some((a.maps.albedo.clone(), a.maps.detail.clone()));
                tone_ratio = a.tone_ratio;
                let ha = hair_cards::atlas(a.hair_color, 1024, 5); ha.save(format!("{out}/hair_atlas.png")).ok(); hair_map = Some(ha);
                let em = eye_maps::bake(glam::Vec3::new(0.16, 0.09, 0.035), 3, 1024); em.save(format!("{out}/eye_map.png")).ok(); eye_map = Some(em);
                eprintln!("hair: {} cards, skin tone ratio {:?}", a.hair_cards, a.tone_ratio);
                gate.push(("face_replaced_by_rigged_head".into(), a.removed_tris + (rig.idx.len() - gidx0.len()) / 3 > 500, format!("{} generated face triangles replaced", a.removed_tris)));
                gate.push(("head_fit_rms_under_3mm".into(), a.fit_rms_mm < 3.0, format!("{:.2} mm", a.fit_rms_mm)));
                gate.push(("face_samples_over_20k".into(), a.target_points > 20_000, format!("{}", a.target_points)));
                gate.push(("hair_cards_over_3000".into(), a.hair_cards >= 3000, format!("{}", a.hair_cards)));
                gate.push(("skin_maps_4k".into(), a.maps.albedo.width() >= 4096, format!("{}x{}", a.maps.albedo.width(), a.maps.albedo.height())));
                (anny_import::BodyData { orig_index: vec![], base_all: vec![], positions: a.pos.iter().map(|p| p.to_array()).collect(), indices: a.idx.clone(), bones: mesh.bones.clone(), skin: a.skin.clone() }, a.uv, a.mats, a.cols, a.region, a.eyes)
            }
            None => { let n = mesh.positions.len(); (mesh, rig.uv.clone(), vec![0.0; n], vec![[1.0; 3]; n], region, vec![]) }
        };
        let rest = body_rig::rest_positions(&mesh);
        let mut pose = body_rig::Pose::rest(&mesh);
        if arg("--pose").as_deref() != Some("rest") {
            let mut set = |n: &str, q: glam::Quat| if let Some(i) = body_rig::bone_index(&mesh, n) { pose.rots[i] = q; };
            set("upperarm_l", glam::Quat::from_rotation_z(-0.22)); set("upperarm_r", glam::Quat::from_rotation_z(0.22));
            set("lowerarm_l", glam::Quat::from_rotation_x(0.35)); set("lowerarm_r", glam::Quat::from_rotation_x(0.35));
            set("head", glam::Quat::from_rotation_y(0.18) * glam::Quat::from_rotation_x(-0.05));
            body_rig::drive_twist(&mesh, &sets, &mut pose);
        }
        let posed = body_rig::lbs(&mesh, &rest, &body_rig::skin_mats(&mesh, &pose));
        let studio = hero_render::to_studio(&posed, 1.72);
        {   // deformation gate: stretched edges under the showcase pose (generated body only)
            let (mut n2, mut n4, mut tot) = (0usize, 0usize, 0usize);
            for t in mesh.indices.chunks(3) { if t.iter().any(|&k| k as usize >= n_gen) { continue; }
                for k in 0..3 { let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize); let e0 = rest[a].distance(rest[b]); if e0 > 1e-5 { tot += 1; let r = posed[a].distance(posed[b]) / e0; if r > 2.0 { n2 += 1; } if r > 4.0 { n4 += 1; } } } }
            let f4 = n4 as f32 / tot.max(1) as f32;
            gate.push(("deformation_edges_over_4x_under_0.2pct".into(), f4 < 0.002, format!("{:.3}% (>2x {:.3}%)", f4 * 100.0, n2 as f32 / tot.max(1) as f32 * 100.0)));
            let bad = mesh.skin.iter().filter(|w| (w.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() > 1e-3).count();
            gate.push(("all_skin_weights_normalised".into(), bad == 0, format!("{bad} bad")));
            if arg("--ict").is_none() { gate.push(("face_replaced_by_rigged_head".into(), false, "no --ict head: raw generated face is never accepted".into())); }
        }
        mesh.positions.clear();
        // generated vertices: `skin` attribute carries the de-lighting factor, colour the skin tone transfer
        let mut region = region; let mut cols = cols;
        for i in 0..n_gen { region[i] = delit[i]; cols[i] = if bare[i] > 0.6 { tone_ratio.into() } else { [1.0; 3] }; }
        let mut hm = hero_render::build_mesh_ex(&studio, &uv, &mesh.indices, &region, &mats, &cols, tex);
        hm.skin_maps = skin_maps; hm.hair_map = hair_map; hm.eye_map = eye_map; hm.mat_map = Some(mat_map); hm.body_maps = body_maps;
        let head_y = studio.iter().map(|p| p.y).fold(0.0f32, f32::max);
        let face = if eyes.is_empty() { glam::Vec3::new(0.0, head_y - 0.13, 0.02) } else { eyes.iter().fold(glam::Vec3::ZERO, |a, &i| a + studio[i]) / eyes.len() as f32 - glam::Vec3::new(0.0, 0.03, 0.0) };
        let shots = vec![
            hero_render::Shot { name: "body_front".into(), eye: glam::Vec3::new(0.0, 1.05, 5.2), target: glam::Vec3::new(0.0, 0.88, 0.0), fov_deg: 22.0, w: 1200, h: 1500 },
            hero_render::Shot { name: "body_three_quarter".into(), eye: glam::Vec3::new(-2.6, 1.15, 4.5), target: glam::Vec3::new(0.0, 0.88, 0.0), fov_deg: 22.0, w: 1200, h: 1500 },
            hero_render::Shot { name: "face".into(), eye: face + glam::Vec3::new(-0.30, 0.03, 1.05), target: face - glam::Vec3::new(0.0, 0.04, 0.0), fov_deg: 18.0, w: 1200, h: 1500 },
            hero_render::Shot { name: "face_close".into(), eye: face + glam::Vec3::new(-0.16, 0.02, 0.52), target: face, fov_deg: 18.0, w: 1200, h: 1200 },
        ];
        match hero_render::render(&hm, &shots, samples, &out) { Ok(p) => println!("{}", p.join("\n")), Err(e) => fail(e) }
        gate.push(("material_maps".into(), hm.mat_map.is_some() && hm.eye_map.is_some() && hm.hair_map.is_some(), "material, eye and hair maps baked".into()));
        let pass = gate.iter().all(|g| g.1);
        let rep = serde_json::json!({"pass": pass, "checks": gate.iter().map(|g| serde_json::json!({"check": g.0, "pass": g.1, "value": g.2})).collect::<Vec<_>>()});
        std::fs::write(format!("{out}/quality.json"), serde_json::to_string_pretty(&rep).unwrap_or_default()).ok();
        for g in &gate { eprintln!("gate {:<44} {} {}", g.0, if g.1 { "PASS" } else { "FAIL" }, g.2); }
        if !pass { eprintln!("quality gate FAILED: this character is not accepted"); std::process::exit(1); }
        return;
    }
    // --fit-character <mpfb2 dir> <generated.glb> [--bvh clip.bvh] [--out dir]: fits the rigged base body to the generated character,
    // adds twist bones, transfers skin weights onto the generated mesh, retargets an optional clip with foot planting, and writes
    // character.fbx (+ texture.png, report.json).
    if let Some(dir) = std::env::args().skip_while(|a| a != "--fit-character").nth(1) {
        let fail = |e: String| -> ! { eprintln!("{e}"); std::process::exit(2) };
        let glb = std::env::args().skip_while(|a| a != "--fit-character").nth(2).unwrap_or_else(|| fail("usage: --fit-character <mpfb2 dir> <glb>".into()));
        let out = std::env::args().skip_while(|a| a != "--out").nth(1).unwrap_or("character_out".into());
        std::fs::create_dir_all(&out).unwrap_or_else(|e| fail(e.to_string()));
        let body0 = anny_import::load_dir(&dir).unwrap_or_else(|e| fail(e));
        let target = char_fit::load_glb(&glb).unwrap_or_else(|e| fail(e));
        let fit = char_fit::fit_body(&body0, &target, 12);
        let (fb, sets) = body_rig::add_twist_bones(&fit.body);
        let rig = char_fit::transfer_weights(&fb, &target);
        let mesh = anny_import::BodyData { orig_index: vec![], base_all: vec![], positions: rig.pos.iter().map(|p| p.to_array()).collect(), indices: rig.idx.clone(), bones: rig.bones.clone(), skin: rig.skin.clone() };
        let clip = std::env::args().skip_while(|a| a != "--bvh").nth(1).map(|f| {
            let src = mocap_import::parse_bvh(&std::fs::read_to_string(&f).unwrap_or_else(|e| fail(format!("{f}: {e}")))).unwrap_or_else(|e| fail(e));
            let mut rt = body_rig::retarget_to_body(&src, &mesh);
            body_rig::drive_twist_all(&mesh, &sets, &mut rt.poses);
            let ground = mesh.bones.iter().find(|x| x.name == "foot_l").map_or(0.0, |x| x.head[1]);
            let r = body_rig::plant_feet(&mesh, &mut rt.poses, ground, 0.05);
            eprintln!("clip: {} bones mapped, foot slide {:.3} -> {:.3} m", rt.mapped, r.slide_before, r.slide_after);
            (rt.poses, rt.fps)
        });
        if let Some(tex) = &target.texture { tex.save(format!("{out}/texture.png")).unwrap_or_else(|e| fail(e.to_string())); }
        let fbx = fbx_export::export_ex(&mesh, "Character", clip.as_ref().map(|(p, f)| (p.as_slice(), *f)), Some(&rig.uv), target.texture.as_ref().map(|_| "texture.png"));
        std::fs::write(format!("{out}/character.fbx"), &fbx).unwrap_or_else(|e| fail(e.to_string()));
        let bad = mesh.skin.iter().filter(|s| (s.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() > 1e-3).count();
        let rep = serde_json::json!({"triangles": mesh.indices.len() / 3, "vertices": mesh.positions.len(), "bones": mesh.bones.len(), "twist_bones": sets.len(),
            "fit_error_mean_m_before": fit.err_before.0, "fit_error_mean_m_after": fit.err_after.0, "fit_error_p95_m_before": fit.err_before.1, "fit_error_p95_m_after": fit.err_after.1,
            "vertices_with_bad_weights": bad, "hero_triangle_budget_ok": mesh.indices.len() / 3 <= 150_000, "fbx_valid": fbx_export::validate(&fbx).is_ok()});
        std::fs::write(format!("{out}/report.json"), serde_json::to_string_pretty(&rep).unwrap_or_default()).ok();
        println!("{}", serde_json::to_string_pretty(&rep).unwrap_or_default()); std::process::exit(if bad == 0 { 0 } else { 1 });
    }
    // --shop-test <file>: plays the game headlessly with a simulated host that buys every item and watches every ad; exit 0 only if every sale and reward changes the game and nothing breaks.
    if let Some(path) = std::env::args().skip_while(|a| a != "--shop-test").nth(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
        match game::Project::from_json(&text) {
            Ok((p, _)) => { let r = gamerules::shop_test(&p); println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default()); std::process::exit(if r.ok { 0 } else { 1 }); }
            Err(e) => { println!("{}", serde_json::to_string_pretty(&e).unwrap_or_default()); std::process::exit(2); }
        }
    }
    // --playtest-game <file> [--seconds N]: the built-in bot plays headlessly; exit 0 only when it wins.
    if let Some(path) = std::env::args().skip_while(|a| a != "--playtest-game").nth(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
        let secs: f32 = std::env::args().skip_while(|a| a != "--seconds").nth(1).and_then(|s| s.parse().ok()).unwrap_or(120.0);
        match game::Project::from_json(&text) {
            Ok((p, _)) => { let r = gamerules::playtest(&p, secs); println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default()); std::process::exit(if r.outcome == "won" { 0 } else { 1 }); }
            Err(e) => { println!("{}", serde_json::to_string_pretty(&e).unwrap_or_default()); std::process::exit(2); }
        }
    }

    // --judge-game <file> [--prompt "text"]: whole-game quality gate (3D or 2D). Exit 0 only on PASS. --json prints the full verdict.
    if let Some(path) = std::env::args().skip_while(|a| a != "--judge-game").nth(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
        let prompt = std::env::args().skip_while(|a| a != "--prompt").nth(1).unwrap_or_default();
        let j = gamejudge::judge_any(&text, &prompt);
        if std::env::args().any(|a| a == "--json") { println!("{}", serde_json::to_string_pretty(&j).unwrap_or_default()); } else { print!("{}", gamejudge::render(&j)); }
        std::process::exit(if j.pass { 0 } else { 1 });
    }
    // --vet-game <file> [--prompt "text"]: the publish gate (prompt moderation + content audit + logic limits). Exit 1 on Block, 3 on Review.
    if let Some(path) = std::env::args().skip_while(|a| a != "--vet-game").nth(1) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("cannot read {path}: {e}"); std::process::exit(2) });
        let prompt = std::env::args().skip_while(|a| a != "--prompt").nth(1).unwrap_or_default();
        let v = safety::vet(&prompt, &text);
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        std::process::exit(match v.level { safety::Level::Allow => 0, safety::Level::Block => 1, safety::Level::Review => 3 });
    }

    // ---- Sailor Project v2 command-line contract (JSON on stdout; exit 0 ok, 1 the project/patch is wrong, 2 usage or I/O) ----
    {
        let args: Vec<String> = std::env::args().collect();
        let arg = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
        let fail = |m: String| -> ! { eprintln!("{m}"); std::process::exit(2) };
        let load = |d: &str| project2::read_dir(std::path::Path::new(d)).unwrap_or_else(|e| fail(e));
        let out = |v: serde_json::Value, ok: bool| -> ! { println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()); std::process::exit(if ok { 0 } else { 1 }) };
        if args.iter().any(|a| a == "--component-schema") { out(registry::components_schema(), true); }
        if let Some(d) = arg("--tools") { tools::serve(std::path::Path::new(&d)).unwrap_or_else(|e| fail(e.to_string())); std::process::exit(0); }
        if let Some(d) = arg("--check-project") { let f = load(&d); let issues = project2::check(&f); let ok = issues.iter().all(|i| i.severity != "error"); out(serde_json::json!({ "ok": ok, "hash": project2::project_hash(&f), "issues": issues }), ok); }
        if let Some(d) = arg("--index-project") { out(serde_json::json!({ "files": project2::index(&load(&d)) }), true); }
        if let Some(d) = arg("--convert-game") { let o = arg("--out").unwrap_or_else(|| fail("--out <dir> is required".into())); let text = std::fs::read_to_string(&d).unwrap_or_else(|e| fail(format!("{d}: {e}")));
            match game::Project::from_json(&text) { Ok((p, _)) => { let f = project2::disassemble(&p); project2::write_dir(std::path::Path::new(&o), &f).unwrap_or_else(|e| fail(e)); out(serde_json::json!({ "ok": true, "files": f.len(), "hash": project2::project_hash(&f) }), true); } Err(e) => out(serde_json::json!({ "ok": false, "issues": e }), false) } }
        if let Some(d) = arg("--patch-project") { let ops_file = arg("--ops").unwrap_or_else(|| fail("--ops <file.json> is required".into())); let f = load(&d);
            let ops: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&ops_file).unwrap_or_else(|e| fail(format!("{ops_file}: {e}")))).unwrap_or_else(|e| fail(format!("ops must be a JSON array: {e}")));
            match project2::patch(&f, &ops) { Ok((g, a)) => { let dry = args.iter().any(|x| x == "--dry-run"); if !dry { for k in f.keys().filter(|k| !g.contains_key(*k)) { let _ = std::fs::remove_file(std::path::Path::new(&d).join(k)); } project2::write_dir(std::path::Path::new(&d), &g).unwrap_or_else(|e| fail(e)); } out(serde_json::json!({ "ok": true, "applied": !dry, "hash": a.hash, "diff": a.diff }), true) }
                Err(r) => out(serde_json::json!({ "ok": false, "failed_op": r.op, "issues": r.issues }), false) } }
        if let Some(d) = arg("--hash-project") { let f = load(&d); match project2::assemble(&f) { Ok(p) => { let ticks: usize = arg("--ticks").and_then(|t| t.parse().ok()).unwrap_or(1000); let seed: u64 = arg("--seed").and_then(|t| t.parse().ok()).unwrap_or(1);
                let t = statehash::run(&p, &statehash::scripted(seed, ticks), (ticks as u64 / 10).max(1)); out(serde_json::json!({ "ok": true, "project_hash": project2::project_hash(&f), "seed": seed, "trace": t }), true) } Err(e) => out(serde_json::json!({ "ok": false, "issues": e }), false) } }
        if let Some(d) = arg("--judge-project") { let f = load(&d); match project2::assemble(&f) { Ok(p) => { let j = gamejudge::judge_game(&serde_json::to_string(&p).unwrap_or_default(), &arg("--prompt").unwrap_or_default()); let pass = j.pass; out(serde_json::to_value(&j).unwrap_or_default(), pass) } Err(e) => out(serde_json::json!({ "ok": false, "issues": e }), false) } }
    }

    // --relay <bind>: run the multiplayer UDP relay (e.g. 0.0.0.0:7777) until killed.
    if let Some(bind) = std::env::args().skip_while(|a| a != "--relay").nth(1) {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Err(e) = relay::serve(&bind, stop, |a| println!("relay listening on {a}")) { eprintln!("relay failed: {e}"); std::process::exit(1); }
        return;
    }

    // --judge <game> [--out verdict.json] [--replays dir]: headless recorder + judge; exit code 1 when any check fails.
    if let Some(game) = std::env::args().skip_while(|a| a != "--judge").nth(1) {
        let (verdict, replays) = match game.as_str() {
            "platformer" => judge::judge(),
            "animation" => (judge::judge_animation(), vec![]),
            "water" => (water::judge_all(), vec![]),
            _ => { eprintln!("unknown game '{game}' (known: platformer, animation, water)"); std::process::exit(2); }
        };
        let text = serde_json::to_string_pretty(&verdict).unwrap_or_default();
        match std::env::args().skip_while(|a| a != "--out").nth(1) { Some(f) => { let _ = std::fs::write(f, &text); } None => println!("{text}") }
        if let Some(dir) = std::env::args().skip_while(|a| a != "--replays").nth(1) {
            let _ = std::fs::create_dir_all(&dir);
            for (name, rec) in replays { let _ = std::fs::write(format!("{dir}/{game}-{name}.json"), rec.to_json()); }
        }
        std::process::exit(if verdict["pass"] == true { 0 } else { 1 });
    }

    if let Some(p) = std::env::args().skip_while(|a| a != "--look-dump").nth(1) { look::dump::run(&p); return; }
    if std::env::args().any(|a| a == "--look-render") { if let Err(e) = look::run_cli() { eprintln!("look render failed: {e}"); std::process::exit(2); } return; }
    if std::env::args().any(|arg| arg == "--build-character") {
        if let Err(error) = pipeline::run_cli() {
            eprintln!("native character build failed: {error}");
            std::process::exit(2);
        }
        return;
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--sa001").nth(1) {
        let rep = appearance::sa001::run();
        for g in &rep.gates { println!("   {} {} — {}", if g.passed { "ok  " } else { "FAIL" }, g.name, g.detail); }
        std::fs::write(&out, serde_json::to_string_pretty(&rep).unwrap()).expect("write report");
        println!("SA-001: {}/{} gates passed", rep.gates.iter().filter(|g| g.passed).count(), rep.gates.len()); std::process::exit(if rep.passed { 0 } else { 1 });
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--sg006").nth(1) {
        let rep = dynamics::sg006::run();
        for g in &rep.gates { println!("   {} {} — {}", if g.passed { "ok  " } else { "FAIL" }, g.name, g.detail); }
        std::fs::write(&out, serde_json::to_string_pretty(&rep).unwrap()).expect("write report");
        println!("SG-006: {}/{} gates passed", rep.gates.iter().filter(|g| g.passed).count(), rep.gates.len()); std::process::exit(if rep.passed { 0 } else { 1 });
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--sg005").nth(1) {
        let cells = std::env::args().skip_while(|a| a != "--cells").nth(1).and_then(|c| c.parse().ok()).unwrap_or(96);
        let cq = forge::routes::Quality { cells, cage_cells: 20 }; let aq = articulate::ArticulationQuality::default();
        let mut pilots = vec![];
        for (a, p) in forge::sg001::PILOTS {
            let t = std::time::Instant::now();
            match motion::sg005::pilot(a, p, cq, aq) {
                Ok(r) => { println!("{a:?}: {}/{} gates in {:.1}s", r.gates.iter().filter(|g| g.passed).count(), r.gates.len(), t.elapsed().as_secs_f32());
                    for g in &r.gates { println!("   {} {} — {}", if g.passed { "ok  " } else { "FAIL" }, g.name, g.detail); } pilots.push(r); }
                Err(e) => { eprintln!("SG-005 {a:?} failed: {e}"); std::process::exit(2); }
            }
        }
        let rep = motion::sg005::report(pilots);
        std::fs::write(&out, serde_json::to_string_pretty(&rep).unwrap()).expect("write report");
        println!("SG-005: {}/{} gates passed", rep.gates_passed, rep.gates_total); std::process::exit(if rep.all_passed { 0 } else { 1 });
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--sg004").nth(1) {
        let cells = std::env::args().skip_while(|a| a != "--cells").nth(1).and_then(|c| c.parse().ok()).unwrap_or(96);
        let cq = forge::routes::Quality { cells, cage_cells: 20 }; let aq = articulate::ArticulationQuality::default();
        let dir = std::path::Path::new(&out).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let mut pilots = vec![];
        for (a, p) in forge::sg001::PILOTS {
            let t = std::time::Instant::now();
            match rig::sg004::pilot(a, p, cq, aq) {
                Ok((r, ex)) => {
                    println!("{a:?}: {}/{} gates in {:.1}s", r.gates.iter().filter(|g| g.passed).count(), r.gates.len(), t.elapsed().as_secs_f32());
                    for g in &r.gates { println!("   {} {} — {}", if g.passed { "ok  " } else { "FAIL" }, g.name, g.detail); }
                    let stem = format!("{a:?}").to_lowercase();
                    let _ = std::fs::write(dir.join(format!("sg004-{stem}.gltf")), &ex.gltf); let _ = std::fs::write(dir.join(format!("sg004-{stem}.usda")), &ex.usda); let _ = std::fs::write(dir.join(format!("sg004-{stem}.py")), &ex.blender);
                    pilots.push(r);
                }
                Err(e) => { eprintln!("SG-004 {a:?} failed: {e}"); std::process::exit(2); }
            }
        }
        let rep = rig::sg004::report(cells, pilots);
        std::fs::write(&out, serde_json::to_string_pretty(&rep).unwrap()).expect("write report");
        println!("SG-004: {}/{} gates passed", rep.gates_passed, rep.gates_total); std::process::exit(if rep.all_passed { 0 } else { 1 });
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--f3").nth(1) {
        let cells = std::env::args().skip_while(|a| a != "--cells").nth(1).and_then(|v| v.parse().ok()).unwrap_or(64u32);
        match articulate::f3::run(forge::routes::Quality { cells, cage_cells: (cells / 4).max(4) }) {
            Ok(rep) => {
                for c in &rep.cases { let p = c.gates.iter().filter(|g| g.passed).count(); println!("{}: {}/{}", c.label, p, c.gates.len()); for g in c.gates.iter().filter(|g| !g.passed) { println!("   FAIL {} - {}", g.name, g.detail); } }
                println!("F3: {}/{} gates passed", rep.gates_passed, rep.gates_total);
                let _ = std::fs::write(&out, serde_json::to_string_pretty(&rep).unwrap());
                std::process::exit(if rep.all_passed { 0 } else { 1 });
            }
            Err(e) => { eprintln!("F3 failed: {e}"); std::process::exit(2); }
        }
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--sg003").nth(1) {
        let cells = std::env::args().skip_while(|a| a != "--cells").nth(1).and_then(|c| c.parse().ok()).unwrap_or(96);
        let cq = forge::routes::Quality { cells, cage_cells: 20 }; let aq = articulate::ArticulationQuality::default();
        let mut pilots = vec![];
        for (a, p) in forge::sg001::PILOTS {
            let t = std::time::Instant::now();
            match articulate::sg003::pilot(a, p, cq, aq) { Ok(r) => { println!("{a:?}: {}/{} gates in {:.1}s", r.gates.iter().filter(|g| g.passed).count(), r.gates.len(), t.elapsed().as_secs_f32());
                for g in &r.gates { println!("   {} {} — {}", if g.passed { "ok  " } else { "FAIL" }, g.name, g.detail); } pilots.push(r); }
                Err(e) => { eprintln!("SG-003 {a:?} failed: {e}"); std::process::exit(2); } }
        }
        let mut rep = articulate::sg003::report(cells, pilots);
        for p in &mut rep.pilots { p.outcome.sweep.results.truncate(40); }
        std::fs::write(&out, serde_json::to_string_pretty(&rep).unwrap()).expect("write report");
        println!("SG-003: {}/{} gates passed", rep.gates_passed, rep.gates_total); std::process::exit(if rep.all_passed { 0 } else { 1 });
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--sg002").nth(1) {
        let arg = |k: &str| std::env::args().skip_while(|a| a != k).nth(1);
        let cells = arg("--cells").and_then(|c| c.parse().ok()).unwrap_or(96);
        let epe = arg("--edges").and_then(|c| c.parse().ok()).unwrap_or(180.0);
        let rq = retopo::RetopoQuality { edges_per_extent: epe, ..Default::default() }; let cq = forge::routes::Quality { cells, cage_cells: 20 };
        let dir = arg("--obj-dir");
        let mut pilots = vec![];
        for (a, p) in forge::sg001::PILOTS {
            let t = std::time::Instant::now();
            match retopo::sg002::pilot(a, p, cq, rq) { Ok(r) => { println!("{a:?}: {}/{} gates in {:.1}s", r.gates.iter().filter(|g| g.passed).count(), r.gates.len(), t.elapsed().as_secs_f32());
                for g in r.gates.iter().filter(|g| !g.passed) { println!("   FAIL {} — {}", g.name, g.detail); }
                if let Some(d) = &dir { std::fs::create_dir_all(d).unwrap(); let mut f = forge::assemble::forge(p, cq).unwrap(); retopo::retopologize(&mut f, rq, true).unwrap();
                    let c = f.bundle.cage.as_ref().unwrap(); let mut o = String::new(); for v in &c.positions { o += &format!("v {} {} {}\n", v[0], v[1], v[2]); }
                    for fc in &c.faces { o += "f"; for v in fc { o += &format!(" {}", v + 1); } o += "\n"; } std::fs::write(format!("{d}/{a:?}.obj").to_lowercase(), o).unwrap();
                    if let Some(m) = &f.bundle.detail { let _ = image::save_buffer(format!("{d}/{a:?}_normal.png").to_lowercase(), &m.normal_rgb, m.width, m.height, image::ExtendedColorType::Rgb8);
                        let _ = image::save_buffer(format!("{d}/{a:?}_ao.png").to_lowercase(), &m.ao, m.width, m.height, image::ExtendedColorType::L8); } }
                pilots.push(r); }
                Err(e) => { eprintln!("SG-002 {a:?} failed: {e}"); std::process::exit(2); } }
        }
        let total = pilots.iter().map(|p| p.gates.len()).sum(); let passed = pilots.iter().map(|p| p.gates.iter().filter(|g| g.passed).count()).sum();
        let rep = retopo::sg002::Sg002Report { benchmark: "SG-002".into(), cells, quality: rq, pilots, gates_passed: passed, gates_total: total, all_passed: passed == total, limits: retopo::sg002::run_limits() };
        let mut v = serde_json::to_value(&rep).unwrap(); if let Some(ps) = v["pilots"].as_array_mut() { for p in ps { p["outcome"]["flow"]["limbs"] = serde_json::Value::Null; } }
        std::fs::write(&out, serde_json::to_string_pretty(&v).unwrap()).expect("write report");
        println!("SG-002: {passed}/{total} gates passed"); std::process::exit(if passed == total { 0 } else { 1 });
    }
    if let Some(out) = std::env::args().skip_while(|a| a != "--sg001").nth(1) {
        let cells = std::env::args().skip_while(|a| a != "--cells").nth(1).and_then(|c| c.parse().ok()).unwrap_or(96);
        if let Some(dir) = std::env::args().skip_while(|a| a != "--obj-dir").nth(1) {
            std::fs::create_dir_all(&dir).expect("obj dir");
            for (arch, prompt) in forge::sg001::PILOTS {
                let f = forge::assemble::forge(prompt, forge::routes::Quality { cells, cage_cells: 20 }).expect("forge");
                let m = f.bundle.mesh.as_ref().unwrap();
                let mut o = String::new();
                for p in &m.positions { o += &format!("v {} {} {}\n", p[0], p[1], p[2]); }
                for t in m.indices.chunks(3) { o += &format!("f {} {} {}\n", t[0] + 1, t[1] + 1, t[2] + 1); }
                std::fs::write(format!("{dir}/{arch:?}.obj").to_lowercase(), o).expect("write obj");
            }
        }
        match forge::sg001::run(forge::routes::Quality { cells, cage_cells: 20 }) {
            Ok(r) => { std::fs::write(&out, serde_json::to_string_pretty(&r).unwrap()).expect("write report"); println!("SG-001: {}/{} gates passed", r.gates_passed, r.gates_total); std::process::exit(if r.all_passed { 0 } else { 1 }); }
            Err(e) => { eprintln!("SG-001 failed: {e}"); std::process::exit(2); }
        }
    }
    if let Some(style) = std::env::args().skip_while(|a| a != "--character-style").nth(1) {
        if character::CharacterStyle::parse(&style).is_none() { eprintln!("--character-style must be stylized or realistic"); std::process::exit(2); }
        std::env::set_var("SAILOR_CHARACTER_STYLE", style);
    }
    if let Some(e) = std::env::args().skip_while(|a| a != "--expression").nth(1) {
        if let Err(m) = character::Expression::parse(&e) { eprintln!("--expression: {m}"); std::process::exit(2); }
        std::env::set_var("SAILOR_EXPRESSION", e);
    }
    if let Some(seed) = std::env::args().skip_while(|a| a != "--character-seed").nth(1) {
        if seed.parse::<u32>().is_err() { eprintln!("--character-seed must be a whole number"); std::process::exit(2); }
        std::env::set_var("SAILOR_CHARACTER_SEED", seed);
    }
    if let Some(t) = std::env::args().skip_while(|a| a != "--time-of-day").nth(1) {
        if crate::lighting::TimeOfDay::parse(&t).is_none() { eprintln!("--time-of-day must be day, dusk, night or an hour 0-24 (e.g. 17.5)"); std::process::exit(2); }
        std::env::set_var("SAILOR_TIME_OF_DAY", t);
    }
    if let Some(s) = std::env::args().skip_while(|a|a!="--face-channels").nth(1) {
        if let Err(e)=facial_channels::Controls::parse(&s) {eprintln!("--face-channels: {e}");std::process::exit(2);}
        std::env::set_var("SAILOR_FACE_CHANNELS",s);
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--export-character") {
        let dir = args.get(i + 1).map(String::as_str).unwrap_or("character-parts");
        let params=character::CharacterParams::selected();
        // Morph targets must use a neutral rest mesh, never a pre-mixed expression exported as identity.
        let (a, g) = character::generate_controlled(&params,character::Expression::default(),&facial_channels::Controls::default());
        let path=std::path::Path::new(dir);
        let result=character::export_parts(&a,&g,&params,path).and_then(|mut files|{files.extend(character_face_rig::export(&a,&g,&params,path)?);Ok(files)});
        match result {
            Ok(files) => { for p in &a.parts { println!("{:<18} joint {:>2}  {:>7} vertices", p.name, p.joint, p.vertex_count); } println!("wrote {} files to {dir}", files.len()); return; }
            Err(e) => { eprintln!("export failed: {e}"); std::process::exit(1); }
        }
    }
    // --bake-character <out>: the default character and its corneas, pre-built for the browser player (generating them takes minutes on a phone).
    if let Some(i) = args.iter().position(|a| a == "--bake-character") {
        let out = args.get(i + 1).cloned().unwrap_or_else(|| "character.bin".into());
        let params = character::CharacterParams::selected();
        let (c, k) = character::generate_controlled(&params, character::Expression::selected(), &facial_channels::Controls::default());
        let (a, b) = (c.to_bytes(), k.to_bytes()); let mut f = (a.len() as u32).to_le_bytes().to_vec(); f.extend(a); f.extend(b);
        std::fs::write(&out, &f).expect("write"); println!("wrote {out} ({} bytes)", f.len()); return;
    }
    if let Some(i) = args.iter().position(|a| a == "--film") { return film(args.get(i + 1).map(String::as_str).unwrap_or("film.rgba")); }
    if let Some(i) = args.iter().position(|a| a == "--platformer-shot") { return platformer_shots(args.get(i + 1).map(String::as_str).unwrap_or("platformer")); }
    if let Some(i) = args.iter().position(|a| a == "--screenshot") {
        return headless(args.get(i + 1).map(String::as_str).unwrap_or("screenshot.png"));
    }
    let el = EventLoop::new().expect("event loop");
    let (first, project) = match game_from_args() { Some((s, p)) => (s, Some(p)), None => (sim::Sim::demo(), None) };
    let mut follow = camera::FollowCamera::new(glam::Vec3::ZERO);
    if let Some(p) = &project { stage::frame(p, &mut follow); }
    let plants = project.as_ref().map_or_else(terrain::scatter, |p| stage::set(p, scenedir::DeviceClass::from_env()));
    let mut app = App { dash_held: false, window: None, renderer: None, clock: sim::Clock::new(), sim: first, project, plants,
        fx: gamefx::GameFx::new(), fx_edge: Default::default(), talk: Default::default(), follow, keys: HashSet::new(), last: Instant::now(), mixer: audio::Mixer::new(audio::NullSink) };
    el.run_app(&mut app).expect("run");
}
