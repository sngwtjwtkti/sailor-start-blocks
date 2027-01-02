//! One way to set the stage for a game. Desktop, headless captures and the browser all call this before they build the renderer, so a game's models,
//! actor, ground, air, light and plants are the same everywhere. (The browser used to skip every one of these.)
use crate::{environment, game::Project, perspective, renderer, scenedir, terrain::{self, Plant}};

/// Applies everything `p` says about how its world looks and returns the plants to draw.
pub fn set(p: &Project, class: scenedir::DeviceClass) -> Vec<Plant> {
    let cam = &p.player.camera;
    renderer::set_blur(cam.dof.unwrap_or(0.0), cam.motion_blur.unwrap_or(0.0));
    terrain::set_sea(p.world.sea.filter(|_| p.world.open)); renderer::set_models(crate::actor::game_meshes(p)); renderer::set_actors_only(p.player.character.as_deref().is_some_and(|n| crate::actor::load(n).is_ok()));
    environment::set_weather(p.environment.as_ref());
    if let Some(e) = &p.environment {
        renderer::set_air(e.air); renderer::set_ground(e.ground.as_ref()); renderer::set_wild(e.plants);
        renderer::set_forest_floor(e.biome.floor()); environment::apply_time_of_day(e);
    }
    environment::set_indoors(crate::building::indoors(p)); renderer::set_paved(paved(p)); open_world(p); if p.world.open { renderer::set_wild(p.environment.as_ref().is_none_or(|e| e.plants)); return vec![]; } // plants come with the terrain tiles
    let mut plants = scenedir::for_project(p, class).unwrap_or_else(terrain::scatter); plants.extend(ground_cover(p, class)); plants
}
/// Points the follow camera the way the game asks, with the obstacles it must see around.
pub fn frame(p: &Project, follow: &mut crate::camera::FollowCamera) { follow.configure(&perspective::resolve(&p.player.camera), perspective::occluders(p)); if !p.world.houses.is_empty() { follow.pull_in = true; } follow.assist = p.player.character.is_some(); if let Some(d) = p.player.camera.pitch { follow.pitch = d.clamp(3.0, 80.0).to_radians(); } }

/// Tufts, flowers, ferns and pebbles on the ground around the play area, in natural clumps. Purely visual; nothing grows where the game put something.
fn ground_cover(p: &Project, class: scenedir::DeviceClass) -> Vec<Plant> {
    let Some(e) = p.environment.as_ref().filter(|e| e.plants) else { return vec![] }; let [hx, hz] = p.world.half; let (cell, far) = (1.5f32, 20.0f32);
    let max = match class { scenedir::DeviceClass::Phone => 260, scenedir::DeviceClass::Laptop => 1100, scenedir::DeviceClass::Desktop => 2400 };
    let taken: Vec<[f32; 3]> = p.objects.iter().flat_map(|o| (0..o.count).map(move |k| [o.at[0] + o.spacing * k as f32, o.at[2], 1.4])).chain(p.world.obstacles.iter().map(|o| [o.at[0], o.at[2], o.half[0].max(o.half[2]) + 0.4])).collect();
    let (nx, nz) = (((hx + far) / cell) as i32, ((hz + far) / cell) as i32); let mut out = vec![];
    for j in -nz..=nz { for i in -nx..=nx {
        let h = |k: u32| terrain::hash(i, j, e.seed as u32 ^ k); let (x, z) = ((i as f32 + h(201)) * cell, (j as f32 + h(203)) * cell); let inside = x.abs() < hx && z.abs() < hz;
        let clump = terrain::noise(x * 0.16, z * 0.16, 207); let want = ((clump - 0.35) * 1.8).clamp(0.02, 0.85) * e.density * if inside { if e.ground.is_some() { 0.0 } else { 0.55 } } else { 1.0 };
        if h(211) > want || taken.iter().any(|t| (x - t[0]).hypot(z - t[1]) < t[2]) { continue; }
        let y = if inside { terrain::FLOOR } else { terrain::height(x, z) }; if y < terrain::WATER_LEVEL + 0.3 { continue; }
        out.push((h(213), Plant { pos: glam::Vec3::new(x, y, z), scale: 0.7 + 0.7 * h(217), kind: 5, tint: h(219) }));
    } }
    if out.len() > max { out.sort_by(|a, b| a.0.total_cmp(&b.0)); out.truncate(max); } out.into_iter().map(|x| x.1).collect()
}

/// The actor, motion and prop files a game draws with, as a JSON list of [kind, name]. Reads the raw text, so it works before any of them is loaded.
pub fn files_needed(game_json: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(game_json).unwrap_or_default(); let mut out: Vec<[String; 2]> = vec![]; let mut add = |k: &str, n: &str| { let e = [k.to_string(), n.to_string()]; if !out.contains(&e) { out.push(e); } };
    let t = v["templates"].as_object().cloned().unwrap_or_default(); let people: Vec<String> = std::iter::once(&v["player"]["character"]).chain(t.values().map(|t| &t["character"])).filter_map(|c| c.as_str().map(String::from)).collect();
    if !people.is_empty() { add("motion", "human"); } for p in &people { add("actor", p); } for p in t.values().filter_map(|t| t["prop"].as_str()).chain(v["player"]["vehicle"]["prop"].as_str()) { add("prop", p); }
    for f in std::iter::once(&v["player"]["fight"]).chain(t.values().map(|t| &t["fight"])) { if let Ok(f) = serde_json::from_value::<crate::combat::FightSpec>(f.clone()) { for n in f.props() { add("prop", n); } } }
    if let Some(n) = v["player"]["holds"].as_str() { add("prop", n); }
    if let Ok(e) = serde_json::from_value::<environment::EnvSpec>(v["environment"].clone()) { add("prop", crate::prop::ground_of(e.biome)); if e.plants { for k in 0..6 { for (n, _) in crate::prop::flora(e.biome, k) { add("prop", n); } } } }
    serde_json::to_string(&out).unwrap_or_default()
}

/// Tells the terrain, the plants and the physics that this game is an open world (or is not), and where nothing may grow. Called for every game that starts, drawn or not,
/// so a playtest on a server bumps into the same trees the player sees.
pub fn open_world(p: &Project) {
    terrain::set_sea(p.world.sea.filter(|_| p.world.open)); terrain::set_open(p.world.open); { let (pads, paths) = if p.world.open && p.world.sea.is_none() { p.world.land() } else { (vec![], vec![]) }; terrain::set_land(&pads, paths); } if !p.world.open { return; }
    let size = |n: &str| p.templates.get(n).map_or(1.5, |t| t.prop.as_deref().and_then(|q| crate::prop::load(q).ok()).map_or(t.size[0].max(t.size[2]), |q| { let s = q.solid() * t.scale.unwrap_or(1.0); s.x.max(s.z) }) + 0.8);
    let mut clear: Vec<[f32; 3]> = p.objects.iter().flat_map(|o| (0..o.count).map(move |k| (o, k))).map(|(o, k)| [o.at[0] + o.spacing * k as f32, o.at[2], size(&o.template)]).collect();
    clear.extend(p.world.obstacles.iter().map(|o| [o.at[0], o.at[2], o.half[0].max(o.half[2]) + 1.0])); clear.extend(p.world.houses.iter().flat_map(|h| h.rooms()).map(|(a, b)| [(a.x + b.x) * 0.5, (a.z + b.z) * 0.5, a.distance(b) * 0.5 + 1.0])); clear.push([p.player.start[0], p.player.start[2], 5.0]);
    let wild = p.environment.as_ref().is_none_or(|e| e.plants); crate::vegetation::set_open(clear, if wild { p.environment.as_ref().map_or(1.0, |e| e.density) } else { 0.0 }); crate::prop::set_biome(p.environment.as_ref().filter(|e| e.plants).map(|e| e.biome));
}

/// Everything solid the game laid on the ground, as rectangles: roads and squares, and the footprints of buildings and blocks.
fn paved(p: &Project) -> Vec<[f32; 4]> {
    let mut v: Vec<[f32; 4]> = p.world.houses.iter().flat_map(|h| h.rooms()).map(|(a, b)| [(a.x + b.x) * 0.5, (a.z + b.z) * 0.5, (b.x - a.x) * 0.5 + 0.5, (b.z - a.z) * 0.5 + 0.5]).chain(p.world.obstacles.iter().map(|o| [o.at[0], o.at[2], o.half[0], o.half[2]])).collect();
    for o in &p.objects { let Some(t) = p.templates.get(&o.template) else { continue }; if t.physics != Some(crate::game::Physics::Static) { continue; }
        let s = match t.prop.as_deref().and_then(|n| crate::prop::load(n).ok()) { Some(q) => q.solid() * t.scale.unwrap_or(1.0), None => glam::Vec3::from_array(t.size) }; let s = glam::Vec3::from_array(o.turned(s.into())); if s.x * s.z < 1.2 { continue; }
        for k in 0..o.count { v.push([o.at[0] + o.spacing * k as f32, o.at[2], s.x, s.z]); } }
    v
}
