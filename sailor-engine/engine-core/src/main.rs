//! Sailor Engine — window, input, fixed-step simulation and rendering.
//! `cargo run` opens the playable demo; `cargo run -- --screenshot out.png` renders headless.
mod ai;
mod audio;
#[cfg_attr(not(test), allow(dead_code))]
mod bot_qa;
mod hud;
mod animation;
mod rigging;
#[allow(dead_code)]
mod asset_loader;
mod export;
#[allow(dead_code)]
mod monetization;
mod scene;
mod streaming;
mod material;
mod mesh;
mod mesh_gen;
mod character;
mod character_shading;
mod character_topology;
mod character_groom;
mod subsurface;
mod face_cage;
mod face_loops;
mod facs;
mod facial_channels;
mod character_anatomy;
mod character_face_rig;
mod skin_micro;
mod cloth;
mod body_plan;
mod wardrobe;
mod camera;
#[allow(dead_code)] // public ECS API, partly unused by the demo yet
mod ecs;
mod renderer;
mod sim;
mod terrain;
mod lighting;
mod dcc;
mod canon;
mod forge;
mod retopo;
mod articulate;
mod motion;
mod rig;

use glam::Vec2;
use std::{collections::HashSet, sync::Arc, time::Instant};
use winit::{application::ApplicationHandler, event::{ElementState, WindowEvent}, event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey}, window::{Window, WindowId}};

struct App { window: Option<Arc<Window>>, renderer: Option<renderer::Renderer>, clock: sim::Clock, sim: sim::Sim, plants: Vec<terrain::Plant>,
    follow: camera::FollowCamera, keys: HashSet<KeyCode>, last: Instant, mixer: audio::Mixer<audio::NullSink> }

impl App {
    fn gather_input(&mut self, dt: f32) {
        let k = |c: &[KeyCode]| c.iter().any(|c| self.keys.contains(c));
        let x = k(&[KeyCode::KeyD, KeyCode::ArrowRight]) as i32 - k(&[KeyCode::KeyA, KeyCode::ArrowLeft]) as i32;
        let y = k(&[KeyCode::KeyW, KeyCode::ArrowUp]) as i32 - k(&[KeyCode::KeyS, KeyCode::ArrowDown]) as i32;
        let yaw = k(&[KeyCode::KeyE]) as i32 - k(&[KeyCode::KeyQ]) as i32;
        self.follow.yaw += yaw as f32 * 2.2 * dt;
        let i = &mut self.sim.input;
        i.move_input = Vec2::new(x as f32, y as f32);
        i.sprint = k(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]);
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
                    if c == KeyCode::Escape { el.exit(); }
                    self.keys.insert(c);
                } else { self.keys.remove(&c); }
            },
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last).as_secs_f64();
                self.last = now;
                self.gather_input(dt as f32);
                for _ in 0..self.clock.advance(dt) { self.sim.step(); self.mixer.consume(&self.sim.events); self.mixer.render(sim::STEP); }
                if let Some(r) = &mut self.renderer {
                    self.follow.update(self.sim.player_pos(), dt as f32, &mut r.camera);
                    let t = self.clock.ticks as f32 * sim::STEP as f32; r.scene.time = t; r.scene.lights = self.sim.lights(t);
                    let mut items = self.sim.draw_list(); items.extend(terrain::scenery(&self.plants, t));
                    r.render(&items, &hud::HudState::from_sim(&self.sim));
                }
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            _ => {}
        }
    }
}

fn headless(path: &str) {
    let mut s = match std::env::args().skip_while(|a| a != "--load-scene").nth(1) {
        Some(f) => scene::SceneSpec::from_json(&std::fs::read_to_string(&f).expect("read scene")).and_then(|x| x.instantiate())
            .unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) }),
        None => sim::Sim::demo(),
    };
    let mut cam = camera::Camera::new(16.0 / 9.0);
    let mut follow = camera::FollowCamera::new(s.player_pos());
    follow.yaw = 0.6;
    let mut mixer = audio::Mixer::new(audio::CaptureSink::default());
    let ticks = std::env::args().skip_while(|s| s != "--ticks").nth(1).and_then(|s| s.parse().ok()).unwrap_or(85);
    for i in 0..ticks {
        s.input.cam_yaw = follow.yaw;
        s.input.move_input = if i < 110 { Vec2::new(0.0, 1.0) } else { Vec2::ZERO };
        if i == 70 { s.input.jump_queued = true; }
        s.step(); mixer.consume(&s.events); mixer.render(sim::STEP);
        follow.update(s.player_pos(), sim::STEP as f32, &mut cam);
    }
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
    } else { items.extend(terrain::scenery(&terrain::scatter(), t)); }
    let overlay = if face_inspect { vec![] } else { hud.layout(1280,720) };
    match renderer::screenshot(path, 1280, 720, &cam, &items, &overlay, t, &lights) {
        Ok(a) => println!("saved {path} using {a}"),
        Err(e) => { eprintln!("screenshot failed: {e}"); std::process::exit(1); }
    }
}

fn forge_character_cli(args: &[String]) -> bool {
    let Some(i) = args.iter().position(|a| a == "--forge-prompt") else { return false; };
    let Some(prompt) = args.get(i + 1).filter(|p| !p.trim().is_empty()) else {
        eprintln!("--forge-prompt requires a non-empty prompt"); std::process::exit(2);
    };
    let arg = |key: &str| args.iter().position(|a| a == key).and_then(|i| args.get(i + 1));
    let out = arg("--forge-out").map(String::as_str).unwrap_or("character.bundle.json");
    let cells = arg("--cells").and_then(|v| v.parse::<u32>().ok()).unwrap_or(96);
    if !(32..=128).contains(&cells) { eprintln!("--cells must be between 32 and 128"); std::process::exit(2); }
    let actions: Vec<String> = args.iter().enumerate()
        .filter(|(_, a)| a.as_str() == "--action")
        .filter_map(|(i, _)| args.get(i + 1).cloned()).collect();
    let actions = if actions.is_empty() { vec!["idle, breathing for 2s".to_string()] } else { actions };
    if actions.len() > 6 || actions.iter().any(|a| a.trim().is_empty() || a.chars().count() > 200) {
        eprintln!("provide 1–6 actions, each 1–200 characters"); std::process::exit(2);
    }

    let quality = forge::routes::Quality { cells, cage_cells: 20 };
    let mut forged = match forge::assemble::forge(prompt, quality) {
        Ok(value) => value,
        Err(error) => { eprintln!("character forge failed: {error}"); std::process::exit(1); }
    };
    let retopo = match retopo::retopologize(&mut forged, retopo::RetopoQuality::default(), true) {
        Ok(value) => value,
        Err(error) => { eprintln!("retopology failed: {error}"); std::process::exit(1); }
    };
    let articulation = match articulate::articulate(&mut forged, articulate::ArticulationQuality::default()) {
        Ok(value) => value,
        Err(error) => { eprintln!("articulation failed: {error}"); std::process::exit(1); }
    };
    let control = match rig::compile_and_install(&mut forged) {
        Ok(value) => value,
        Err(error) => { eprintln!("control-rig compilation failed: {error}"); std::process::exit(1); }
    };

    let mut motion_outputs = Vec::new();
    for action_text in actions {
        let spec = motion::action::compile(&action_text);
        if !spec.unknown.is_empty() || spec.phases.is_empty() {
            eprintln!("unsupported motion request '{}': {:?}", action_text, spec.unknown);
            std::process::exit(2);
        }
        let map = match motion::rigmap::RigMap::analyze(&control) {
            Ok(value) => value,
            Err(error) => { eprintln!("rig conditioning failed: {error}"); std::process::exit(1); }
        };
        let movement = match motion::synth::synthesize(&control, &map, &spec, 30.0) {
            Ok(value) => value,
            Err(error) => { eprintln!("motion synthesis failed: {error}"); std::process::exit(1); }
        };
        let values = rig::bake::bake(&control, &movement.poses, rig::eval::BakeMode::Ik);
        let curves = rig::bake::reduce(&control, &values, 0.001);
        let clip = rig::export::Clip { fps: movement.fps, frames: &movement.poses, values: &values };
        let mesh = forged.bundle.mesh.as_ref().expect("validated production mesh");
        let skin = forged.bundle.articulation.as_ref().expect("articulated character");
        let gltf = rig::export::gltf(&control, Some((mesh, skin)), Some(&clip));
        let usda = rig::export::usda(&control, Some((mesh, skin)), Some(&clip));
        let blender = rig::export::blender(&control, Some(&clip));
        motion_outputs.push(serde_json::json!({
            "spec": spec,
            "fps": movement.fps,
            "frames": movement.poses.len(),
            "phases": movement.phases,
            "synthesis_log": movement.log,
            "baked_channels": values.first().map(|v| v.len()).unwrap_or(0),
            "reduced_curves": curves.len(),
            "reduced_keys": curves.iter().map(|c| c.keys.len()).sum::<usize>(),
            "exports": { "gltf": gltf, "usda": usda, "blender_python": blender }
        }));
    }

    let issues = [
        forged.graph.validate(),
        forged.bundle.validate(),
        forged.rig.validate(),
        canon::cross_validate(&forged.graph, &forged.bundle, &forged.rig),
    ].into_iter().flatten().map(|issue| issue.to_string()).collect::<Vec<_>>();
    if !issues.is_empty() {
        eprintln!("canonical character validation failed: {}", issues.join("; "));
        std::process::exit(1);
    }
    let production_graph = canon::production_graph::SailorProductionGraph::from_pipeline(
        &forged.graph, &forged.bundle, &forged.rig, &motion_outputs,
    );
    let production_issues = production_graph.validate();
    if !production_issues.is_empty() {
        eprintln!("production correspondence validation failed: {}", production_issues.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("; "));
        std::process::exit(1);
    }
    let report = serde_json::json!({
        "format": "sailor.character-bundle",
        "format_version": 1,
        "engine": { "name": "sailor-rust", "version": env!("CARGO_PKG_VERSION") },
        "prompt": forged.spec.prompt,
        "route": format!("{:?}", forged.route),
        "seed": forged.spec.seed,
        "spec": forged.spec,
        "hashes": {
            "graph": forged.graph.content_hash(),
            "geometry": forged.bundle.content_hash(),
            "rig": forged.rig.content_hash()
        },
        "counts": {
            "morphology_nodes": forged.graph.morphology.len(),
            "joints": forged.graph.kinematic.len(),
            "deformation_nodes": forged.graph.deformation.len(),
            "controls": forged.graph.control.len(),
            "motions": forged.graph.motion.len(),
            "vertices": forged.bundle.mesh.as_ref().map(|m| m.positions.len()).unwrap_or(0),
            "triangles": forged.bundle.mesh.as_ref().map(|m| m.indices.len() / 3).unwrap_or(0),
            "quad_faces": forged.bundle.cage.as_ref().map(|c| c.faces.len()).unwrap_or(0),
            "facial_shapes": forged.bundle.articulation.as_ref().map(|a| a.shapes.len()).unwrap_or(0),
            "pose_correctives": forged.bundle.articulation.as_ref().map(|a| a.correctives.len()).unwrap_or(0)
        },
        "stages": {
            "retopology": retopo,
            "articulation": articulation,
            "control_rig_compiled": true
        },
        "motion_exports": motion_outputs,
        "production_graph": production_graph,
        "provenance": forged.route_log,
        "graph": forged.graph,
        "geometry": forged.bundle,
        "rig": forged.rig
    });
    let bytes = serde_json::to_vec_pretty(&report).expect("serialize canonical character bundle");
    if let Err(error) = std::fs::write(out, &bytes) {
        eprintln!("could not write character bundle: {error}"); std::process::exit(1);
    }
    println!("wrote Phase 2–6 Sailor character bundle ({cells} cells, {} bytes) to {out}", bytes.len());
    true
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if forge_character_cli(&args) { return; }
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
        if crate::lighting::TimeOfDay::parse(&t).is_none() { eprintln!("--time-of-day must be day, dusk or night"); std::process::exit(2); }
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
    if let Some(i) = args.iter().position(|a| a == "--screenshot") {
        return headless(args.get(i + 1).map(String::as_str).unwrap_or("screenshot.png"));
    }
    let el = EventLoop::new().expect("event loop");
    let mut app = App { window: None, renderer: None, clock: sim::Clock::new(), sim: sim::Sim::demo(), plants: terrain::scatter(),
        follow: camera::FollowCamera::new(glam::Vec3::ZERO), keys: HashSet::new(), last: Instant::now(), mixer: audio::Mixer::new(audio::NullSink) };
    el.run_app(&mut app).expect("run");
}
