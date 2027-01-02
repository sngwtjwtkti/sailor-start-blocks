//! The Sailor project contract (v1): a whole game as plain JSON data. Claude writes this file, the engine runs it.
//! Everything a game needs is data: the arena, the player, templates for things, where they start, spawners,
//! rules (trigger → condition → actions), state machines, win/lose and what the HUD says.
//! `Project::from_json` parses AND validates, returning errors written so the author can fix the file and retry.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const CONTRACT_VERSION: u32 = 1;
pub const MAX_ENTITIES: usize = 400;
/// Open worlds hold more, because only what is near the player is simulated.
pub const MAX_OPEN_ENTITIES: usize = 3000;
impl World { pub fn max_things(&self) -> usize { if self.open { MAX_OPEN_ENTITIES } else { MAX_ENTITIES } } }
pub const MAX_RULES: usize = 300;

fn d_true() -> bool { true }
fn d_one() -> f32 { 1.0 }
fn d_color() -> [f32; 4] { [0.9, 0.9, 0.9, 1.0] }
fn d_half() -> [f32; 3] { [0.5, 0.5, 0.5] }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Contract version. Must be 1.
    pub sailor: u32,
    pub name: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub seed: u64,
    #[serde(default)] pub world: World,
    pub player: PlayerSpec,
    /// Named numbers. `score`, `health` and `time` are built in and need no declaration.
    #[serde(default)] pub vars: BTreeMap<String, f64>,
    #[serde(default)] pub templates: BTreeMap<String, Template>,
    #[serde(default)] pub objects: Vec<Placement>,
    #[serde(default)] pub spawners: Vec<Spawner>,
    #[serde(default)] pub rules: Vec<Rule>,
    #[serde(default)] pub machines: BTreeMap<String, Machine>,
    /// Real code for what rules cannot say: one string, or a list of lines. See gamescript.rs for the functions it can use.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub script: Option<Source>,
    /// End the game as a win the moment this becomes true.
    #[serde(default)] pub win_when: Option<Cond>,
    /// End the game as a loss the moment this becomes true.
    #[serde(default)] pub lose_when: Option<Cond>,
    /// Lose when this many seconds have passed.
    #[serde(default)] pub time_limit: Option<f32>,
    /// Lines in the top-left panel. Text may contain {var}, {#tag} (live count of a tag), {time}, {score}, {health}.
    #[serde(default)] pub hud: Vec<HudLine>,
    /// Bottom-centre objective: the first line whose condition holds.
    #[serde(default)] pub objective: Vec<HudLine>,
    /// How the built-in autoplayer plays this game (used by playtest to prove the game can be won).
    #[serde(default)] pub bot: Option<BotSpec>,
    /// Translations: key -> locale -> text. Use `@key` inside any HUD/message text; every key needs an "en" entry.
    #[serde(default)] pub strings: BTreeMap<String, BTreeMap<String, String>>,
    /// Data-driven character animation (clips, blend trees, state machine). Absent = built-in locomotion.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub animation: Option<crate::animdata::AnimSpec>,
    /// Presentation: which UI look (uipack::look_ids), whether to open with the splash screen, and the loading-screen tips. Absent = plain default UI.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ui: Option<UiSpec>,
    /// In-game shop (real-money purchases), rewarded ads and interstitials. Absent = the game has none.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub monetization: Option<crate::monetize::Monetization>,
    /// The landscape around the arena: biome, lighting mood, density and focal point. Absent = the default landscape.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub environment: Option<crate::environment::EnvSpec>,
    /// Music (`calm`, `adventure` or `none`) and how loud wind, sea and birds are. Effects are always on.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sound: Option<crate::sound::SoundSpec>,
    /// Shape recipes: named custom objects (buildings, robots, ice spires...) that templates can use with `model`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub models: BTreeMap<String, crate::sdfmodel::ModelSpec>,
    /// A style pack from the asset library (`street_realistic`, `toy_cartoon`...): dresses every library asset and sets the ground, light and air unless `environment` is given.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub style: Option<String>,
    /// Library assets to place (skateboard, ramp, rail, bench...). Each is built from parts that the style pack dresses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub assets: Vec<crate::assetlib::AssetUse>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Source { Text(String), Lines(Vec<String>) }
impl Source { pub fn text(&self) -> String { match self { Self::Text(t) => t.clone(), Self::Lines(l) => l.join("\n") } } }

/// `look` is one of the ten built-in UI looks; `splash` shows the splash screen for `splash_seconds` (1..6) when the game starts.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UiSpec {
    #[serde(default = "d_look")] pub look: String,
    #[serde(default)] pub splash: bool,
    #[serde(default)] pub splash_title: Option<String>,
    #[serde(default)] pub splash_subtitle: Option<String>,
    #[serde(default = "d_splash_secs")] pub splash_seconds: f32,
    /// Up to 8 short tips shown on the loading screen.
    #[serde(default)] pub tips: Vec<String>,
}
fn d_look() -> String { "toon".into() }
fn d_splash_secs() -> f32 { 2.8 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
    /// Half-size of the arena on x and z, in metres. Max 60.
    #[serde(default = "d_world_half")] pub half: [f32; 2],
    #[serde(default = "d_true")] pub walls: bool,
    /// An open landscape of hills, woods and a lake instead of a flat arena: no walls, `half` up to 1000 m, up to 3000 things. Every y is measured from the ground at that spot.
    #[serde(default)] pub open: bool,
    /// With `open`: a sea full of islands instead of hills. The number is how rough it is, 0 (glassy) to 1 (storm). Things with `floats` and ships ride the waves.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sea: Option<f32>,
    #[serde(default = "d_gravity")] pub gravity: f32,
    #[serde(default)] pub obstacles: Vec<Obstacle>,
    /// Houses you can walk into, drawn as floor plans (building.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub houses: Vec<crate::building::HouseSpec>,
    /// Open worlds: places (x, z, radius) where the land is level, for a camp or a yard. Houses level their own ground.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub flat: Vec<[f32; 3]>,
    /// Open worlds: paths worn into the grass, as points to walk through.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub paths: Vec<PathSpec>,
}
fn d_world_half() -> [f32; 2] { [20.0, 20.0] }
fn d_gravity() -> f32 { -20.0 }
impl Default for World { fn default() -> Self { Self { half: d_world_half(), walls: true, open: false, sea: None, gravity: d_gravity(), obstacles: vec![], houses: vec![], flat: vec![], paths: vec![] } } }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathSpec { pub points: Vec<[f32; 2]>, /// Metres across.
    #[serde(default = "d_path")] pub width: f32 }
fn d_path() -> f32 { 2.2 }
impl World {
    /// (level places, path pieces as x0, z0, x1, z1, half width). Corners are rounded off, so a few points make a path that bends like a real one.
    pub fn land(&self) -> (Vec<[f32; 3]>, Vec<[f32; 5]>) {
        let mut pads = self.flat.clone(); for h in &self.houses { let r = h.rooms(); if r.is_empty() { continue; } let (a, b) = r.iter().fold((glam::Vec3::MAX, glam::Vec3::MIN), |m, x| (m.0.min(x.0), m.1.max(x.1))); pads.push([h.at[0], h.at[2], a.distance(b) * 0.5 + 1.5]); }
        let mut v = vec![]; for p in &self.paths { let mut q = p.points.clone(); for _ in 0..if p.points.len() > 6 { 1 } else { 2 } { if q.len() < 3 || q.len() > 40 { break; } let mut o = vec![q[0]]; for w in q.windows(2) { let m = |t: f32| [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]; o.push(m(0.25)); o.push(m(0.75)); } o.push(*q.last().unwrap()); q = o; } for w in q.windows(2) { v.push([w[0][0], w[0][1], w[1][0], w[1][1], p.width * 0.5]); } while v.len() % 8 != 0 { let z = *v.last().unwrap(); v.push([z[2], z[3], z[2] + 0.01, z[3], z[4]]); } } v.truncate(96); (pads, v)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Obstacle { pub at: [f32; 3], pub half: [f32; 3], #[serde(default = "d_color")] pub color: [f32; 4] }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerSpec {
    pub start: [f32; 3],
    #[serde(default = "d_speed")] pub speed: f32,
    #[serde(default = "d_jump")] pub jump: f32,
    /// 1..=100.
    #[serde(default = "d_health")] pub health: f32,
    /// Show the health and stamina bars.
    #[serde(default = "d_true")] pub show_vitals: bool,
    /// Extra jumps in mid-air (0 = none, at most 3).
    #[serde(default)] pub air_jumps: u32,
    /// Dash burst (press X). Off when absent.
    #[serde(default)] pub dash: Option<DashSpec>,
    /// A cape that hangs from the player's shoulders (needs `character`): `size` is its width and length, for example [0.62, 1.05].
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cape: Option<crate::gamecloth::ClothSpec>,
    /// How the camera follows the player.
    #[serde(default)] pub camera: CameraSpec,
    /// A game-ready actor to play as (`ava`...): realistic body, sewn clothes, hair and shoes, moved by the built-in animation. Absent = the built-in character.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub character: Option<String>,
    /// A lamp carried in the right hand (needs `character`): `lantern` or `oil_lamp`. It hangs, swings along and lights the way.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub holds: Option<String>,
    /// Fight hand to hand (needs `character`): F cuts and chains combos, G rolls out of the way, C held raises the guard; raised at the last moment it parries. Opponents need `fight` too.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fight: Option<crate::combat::FightSpec>,
    /// Drive a vehicle instead of walking: up/down = throttle/brake, left/right = steer, sprint = drift.
    #[serde(default)] pub vehicle: Option<VehicleSpec>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum VehicleKind { #[default] Sportscar, Pickup, Taxi, /// Needs `world.sea` and `prop`: the hull you sail.
    Ship }
/// Arcade car. max_speed 8..28 m/s, accel 4..40, turn 0.8..4 rad/s, grip 1..20 (how fast sideways slip dies; drift lowers it).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VehicleSpec {
    /// Ship only: the scanned hull (pinnace, ship, galleon, warship) and how deep its lowest point sits under water, in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub prop: Option<String>, #[serde(default, skip_serializing_if = "Option::is_none")] pub draft: Option<f32>,
    #[serde(default)] pub kind: VehicleKind,
    #[serde(default = "d_car_color")] pub color: [f32; 4],
    #[serde(default = "d_car_max")] pub max_speed: f32,
    #[serde(default = "d_car_accel")] pub accel: f32,
    #[serde(default = "d_car_turn")] pub turn: f32,
    #[serde(default = "d_car_grip")] pub grip: f32,
}
fn d_car_color() -> [f32; 4] { [0.91, 0.2, 0.17, 1.0] }
fn d_car_max() -> f32 { 17.0 }
fn d_car_accel() -> f32 { 14.0 }
fn d_car_turn() -> f32 { 2.3 }
fn d_car_grip() -> f32 { 7.0 }

/// One piece of a multi-part model. `at` is relative to the thing's feet and heading (forward is -z); `size` is half-extents (a sphere part is an ellipsoid with these radii).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Part {
    #[serde(default = "d_shape")] pub shape: Shape,
    pub at: [f32; 3],
    #[serde(default = "d_half")] pub size: [f32; 3],
    #[serde(default = "d_color")] pub color: [f32; 4],
    /// Swing about the x axis in radians while the thing moves (arms, legs, tails).
    #[serde(default)] pub swing: f32,
}
/// The thing throws `template` at the player every `every` seconds while within `range`, aimed with lead.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Throw { pub template: String, pub every: f32, pub range: f32, #[serde(default = "d_throw_speed")] pub speed: f32,
    /// Aim error in radians, 0..0.6 (default 0.12): how often a thrown projectile misses a moving target.
    #[serde(default = "d_throw_spread")] pub spread: f32 }
fn d_throw_speed() -> f32 { 14.0 }
fn d_throw_spread() -> f32 { 0.12 }
/// speed 8..40 m/s, secs 0.05..0.6, cooldown 0..5 s.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DashSpec { pub speed: f32, pub secs: f32, #[serde(default)] pub cooldown: f32 }
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CameraMode { #[default] Follow, TopDown, Side, Isometric, FirstPerson, Fixed }
/// `distance` in metres (3..30, default per mode); the player can still turn Follow and FirstPerson with the arrow keys.
/// `preset` (side_scroller, top_down, isometric, third_person, first_person, fixed_cam, racing_chase) sets mode, lens, occlusion and movement lock
/// together and replaces `mode`; every other field then overrides one part of the preset: `projection` (perspective|orthographic), `fov` (20..110 deg),
/// `dof` / `motion_blur` (0..1, default 0 = sharp), `at` (fixed camera position), `lock` (none|x|z: the player cannot leave that plane), `occlusion` (none|pull_in|fade).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct CameraSpec {
    #[serde(default)] pub mode: CameraMode, #[serde(default)] pub distance: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub preset: Option<crate::perspective::Preset>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub projection: Option<crate::perspective::Projection>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fov: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub at: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub lock: Option<crate::perspective::LockAxis>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub occlusion: Option<crate::perspective::Occlusion>,
    /// Degrees the camera looks down: 24 by default, 8 = low and dramatic, 60 = nearly a map.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub pitch: Option<f32>,
    /// Depth-of-field and camera-motion-blur strength, 0 (off, the default: a sharp image) to 1 (full). Blur is a choice, not a default.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dof: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub motion_blur: Option<f32>,
}
fn d_speed() -> f32 { 6.0 }
fn d_jump() -> f32 { 8.5 }
fn d_health() -> f32 { 100.0 }

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Shape { Box, Sphere }

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Surface { Plain, Metal, Rock, Leaf, Glossy, Concrete, Wood, Rubber, Paint, Asphalt, Brick, Plaster, Tile, Paving, Gravel, Marble, Planks, Stone }
impl Surface { pub fn material(self) -> u32 { use crate::material::*; match self { Surface::Plain => 1, Surface::Metal => METAL_MATERIAL, Surface::Rock => BARK_MATERIAL, Surface::Leaf => LEAF_MATERIAL, Surface::Glossy => GLOSSY_MATERIAL, Surface::Concrete => CONCRETE_MATERIAL, Surface::Wood => WOOD_MATERIAL, Surface::Rubber => RUBBER_MATERIAL, Surface::Paint => PAINT_MATERIAL, Surface::Asphalt => SCAN_MATERIAL, Surface::Brick => SCAN_MATERIAL + 1, Surface::Plaster => SCAN_MATERIAL + 9, Surface::Tile => SCAN_MATERIAL + 12, Surface::Paving => SCAN_MATERIAL + 13, Surface::Gravel => SCAN_MATERIAL + 14, Surface::Marble => SCAN_MATERIAL + 15, Surface::Planks => SCAN_MATERIAL + 6, Surface::Stone => SCAN_MATERIAL + 11 } } }

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Physics { Static, Dynamic }

impl Template {
    /// A plain scenery object: no behaviour, no rules, no collision. Library assets are built from these.
    pub fn decor() -> Template { Template { fight: None, lamp: 0.0, burns: 0.0, shape: Shape::Box, size: [0.5; 3], color: [1.0; 4], tags: vec![], model: None, prop: None, floats: None, cloth: None, scale: None, character: None, surface: None, glow: 0.0, behavior: Behavior::Static, physics: None, body: None, reach: None, spin: 0.0, bob: 0.0, health: None, lifetime: None, on_touch: vec![], on_spawn: vec![], on_expire: vec![], on_death: vec![], parts: vec![], throws: None } }
    /// Moves on its own and can hurt: guards, chasers, wanderers, patrols.
    pub fn behavior_is_hostile(&self) -> bool { matches!(self.behavior, Behavior::Chase { .. } | Behavior::Patrol { .. } | Behavior::Wander { .. }) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    #[serde(default = "d_shape")] pub shape: Shape,
    /// Half-extents (a sphere uses the first number as its radius).
    #[serde(default = "d_half")] pub size: [f32; 3],
    #[serde(default = "d_color")] pub color: [f32; 4],
    /// Names used by rules, conditions and the HUD to find things.
    #[serde(default)] pub tags: Vec<String>,
    /// Draw this named shape recipe (from `models`) instead of a box/sphere. Collision uses the recipe's own bounds (size is ignored);
    /// a placement's y is the ground point under the model.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub model: Option<String>,
    /// Draw this thing as a person: an actor name (`ava`...), moved by captured human motion as its behaviour moves it. Use a box about 0.35 x 0.86 x 0.35 as its hit volume.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub character: Option<String>,
    /// Armed opponent: needs `character`, `health` and a `chase` behaviour. Circles the player, takes turns attacking, guards, staggers and falls.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fight: Option<crate::combat::FightSpec>,
    /// Draw a scanned real-world model: oil_barrel, crate, oak, covered_car... (list in prop.rs `BUILT_IN`). It collides as its own shape (`size` is ignored) and a placement's y is the ground under it.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub prop: Option<String>,
    /// Simulated cloth: a flag (a pole is drawn down to the ground) or a curtain/banner. The placement is the top of the held edge, so y is its height above the ground.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cloth: Option<crate::gamecloth::ClothSpec>,
    /// Rides the waves of `world.sea`, its lowest point this many metres under water. It turns its nose where it goes; its y is ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub floats: Option<f32>,
    /// Size multiplier for `prop`, 0.1 to 10.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub scale: Option<f32>,
    /// What the surface is made of. Default: the plain look of the shape.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub surface: Option<Surface>,
    /// Light the object gives off (neon, screens, lava): 0 = none, 1 = bright, up to 20 = blinding. Only the colour tint is used, so pick a vivid colour.
    #[serde(default)] pub glow: f32,
    /// A lamp: how bright it shines (1 = street lamp, 0.3 = table lamp). Lights its surroundings from near its top; the colour is `color`, warm white when that is left plain.
    #[serde(default, skip_serializing_if = "is_zero")] pub lamp: f32,
    /// On fire: flames, smoke, sparks and a flickering light from its top. 0.3 = torch, 1 = camp fire, 3 = bonfire.
    #[serde(default, skip_serializing_if = "is_zero")] pub burns: f32,
    #[serde(default)] pub behavior: Behavior,
    /// Omit for a ghost (you walk through it; rules still see touches). "static" = solid wall, "dynamic" = pushable physics prop.
    #[serde(default)] pub physics: Option<Physics>,
    /// Weight, grip, bounce, ropes and hinges, and whether it shatters. Works with `"physics": "dynamic"` (and `breaks` also with "static").
    #[serde(default, skip_serializing_if = "Option::is_none")] pub body: Option<crate::physworld::BodySpec>,
    /// Extra reach for touch detection around the shape.
    #[serde(default)] pub reach: Option<f32>,
    #[serde(default)] pub spin: f32,
    #[serde(default)] pub bob: f32,
    /// Visible model made of parts; when present the base shape is only the hit volume and is not drawn.
    #[serde(default)] pub parts: Vec<Part>,
    #[serde(default)] pub throws: Option<Throw>,
    #[serde(default)] pub health: Option<f32>,
    /// Seconds until it disappears on its own (fires `on_expire`).
    #[serde(default)] pub lifetime: Option<f32>,
    /// Actions run when the player touches it. `self` is this thing.
    #[serde(default)] pub on_touch: Vec<Action>,
    #[serde(default)] pub on_spawn: Vec<Action>,
    #[serde(default)] pub on_expire: Vec<Action>,
    /// Actions when it is removed by damage (health reaching 0). `self` is the dying thing.
    #[serde(default)] pub on_death: Vec<Action>,
}
fn d_shape() -> Shape { Shape::Sphere }

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Behavior {
    #[default] Static,
    /// Walk between points (absolute positions), looping.
    Patrol { points: Vec<[f32; 3]>, speed: f32 },
    /// Hunt the player when within `sight` metres; otherwise patrol `patrol` (or stand still).
    Chase { speed: f32, #[serde(default = "d_sight")] sight: f32, #[serde(default)] patrol: Vec<[f32; 3]> },
    Wander { speed: f32, #[serde(default = "d_wander")] radius: f32 },
    /// Run away from the player when within `sight` metres.
    Flee { speed: f32, #[serde(default = "d_sight")] sight: f32 },
    /// Fly in a straight line; removed (fires on_expire) when it reaches the arena wall.
    Projectile { velocity: [f32; 3] },
    Orbit { center: [f32; 3], radius: f32, speed: f32 },
    /// Drop straight down; removed (fires on_expire) on landing.
    Fall { speed: f32 },
}
fn d_sight() -> f32 { 12.0 }
fn d_wander() -> f32 { 4.0 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement { pub template: String, pub at: [f32; 3], #[serde(default = "d_count")] pub count: u32, /// Spread copies along +x by this spacing.
    #[serde(default = "d_one")] pub spacing: f32, /// Turned about the vertical, in degrees. Things that block the way should use 0, 90, 180 or 270.
    #[serde(default, skip_serializing_if = "is_zero")] pub turn: f32 }
fn is_zero(x: &f32) -> bool { *x == 0.0 }
impl Placement {
    /// Half-extents after the turn, as a box that lines up with the world.
    pub fn turned(&self, h: [f32; 3]) -> [f32; 3] { if self.turn == 0.0 { return h; } let (s, c) = self.turn.to_radians().sin_cos(); let (s, c) = (s.abs(), c.abs()); [h[0] * c + h[2] * s, h[1], h[0] * s + h[2] * c] }
}
fn d_count() -> u32 { 1 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spawner {
    pub template: String,
    pub every: f32,
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// Never more than this many of the template alive at once.
    #[serde(default = "d_max_alive")] pub max_alive: u32,
    /// Total spawned over the game; omit for unlimited.
    #[serde(default)] pub total: Option<u32>,
    /// Only while this holds.
    #[serde(default, rename = "if")] pub cond: Option<Cond>,
    /// Only while this machine state is active ("machine.state").
    #[serde(default)] pub state: Option<String>,
    /// Keep at least this far from the player.
    #[serde(default)] pub avoid_player: f32,
    /// Spawn within this many metres (x/z) of the player instead of anywhere in min..max (y still comes from min..max). 2..60. For falling hazards and ambushes.
    #[serde(default)] pub near_player: Option<f32>,
}
fn d_max_alive() -> u32 { 10 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    #[serde(default)] pub id: Option<String>,
    pub when: Trigger,
    #[serde(default, rename = "if")] pub cond: Option<Cond>,
    #[serde(rename = "do")] pub actions: Vec<Action>,
    /// Fire at most once per game.
    #[serde(default)] pub once: bool,
    /// Minimum seconds between firings.
    #[serde(default)] pub cooldown: f32,
    /// Only while this machine state is active ("machine.state").
    #[serde(default)] pub state: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case", deny_unknown_fields)]
pub enum Trigger {
    /// Once, when the game starts.
    Start,
    /// Repeating timer.
    Every { seconds: f32 },
    /// When two things begin touching. `a` and `b` are "player", "tag:name" or "template:name". Inside the actions `self` is a and `other` is b.
    Touch { a: String, b: String },
    /// When a timer started with the `timer` action runs out.
    Timer { name: String },
    /// When a condition turns from false to true.
    Becomes { cond: Cond },
    /// When an event is emitted (`emit` action). Built-ins: "jump", "action", "action2" (F and G keys).
    Event { name: String },
    /// When a machine enters a state.
    Enter { machine: String, state: String },
    /// When something carrying this tag is removed. Position of the removed thing is available as `self`.
    Removed { tag: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Val { Num(f64), Var(String) }

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Op { #[serde(rename = "==")] Eq, #[serde(rename = "!=")] Ne, #[serde(rename = ">")] Gt, #[serde(rename = ">=")] Ge, #[serde(rename = "<")] Lt, #[serde(rename = "<=")] Le }
impl Op { pub fn test(self, a: f64, b: f64) -> bool { match self { Op::Eq => (a - b).abs() < 1e-9, Op::Ne => (a - b).abs() >= 1e-9, Op::Gt => a > b, Op::Ge => a >= b, Op::Lt => a < b, Op::Le => a <= b } } }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "test", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cond {
    Var { name: String, op: Op, value: Val },
    /// Live count of things with a tag.
    Count { tag: String, op: Op, value: Val },
    Health { op: Op, value: f32 },
    Score { op: Op, value: f32 },
    /// Seconds since the game started.
    Time { op: Op, value: f32 },
    State { machine: String, is: String },
    /// The player is within `within` metres of something with this tag.
    Near { tag: String, within: f32 },
    /// The player's ground speed in m/s (a car being driven, or a runner).
    Speed { op: Op, value: f32 },
    All { of: Vec<Cond> },
    Any { of: Vec<Cond> },
    Not { of: Box<Cond> },
    /// Deterministic dice roll, 0..1.
    Chance { p: f32 },
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Pos {
    /// Exact point.
    #[serde(default)] pub at: Option<[f32; 3]>,
    /// Random point inside this box [min, max].
    #[serde(default)] pub area: Option<[[f32; 3]; 2]>,
    /// Random point on a ring around the player: [min distance, max distance].
    #[serde(default)] pub ring: Option<[f32; 2]>,
    /// Offset from `self` (default when nothing else is given: on top of `self`).
    #[serde(default)] pub offset: Option<[f32; 3]>,
    /// Offset ahead of the player's facing, in metres.
    #[serde(default)] pub ahead: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Set { var: String, value: Val },
    Add { var: String, value: Val },
    /// Random number in [min, max] into a var.
    Random { var: String, min: f64, max: f64 },
    Spawn { template: String, #[serde(default)] pos: Pos, #[serde(default = "d_count")] count: u32,
            /// Fly this fast in the direction the player faces (for shots).
            #[serde(default)] aim: Option<f32> },
    /// "self", "other", "tag:name" or "template:name".
    Despawn { target: String },
    DamagePlayer { amount: f32 },
    HealPlayer { amount: f32 },
    /// Damage a thing: "self", "other" or "tag:name".
    Damage { target: String, amount: f32 },
    /// Melee: damage the nearest thing with this tag within `range` of the player.
    Hit { tag: String, range: f32, amount: f32 },
    Win { #[serde(default)] message: String },
    Lose { #[serde(default)] message: String },
    Goto { machine: String, state: String },
    /// Start (or restart) a named countdown.
    Timer { name: String, seconds: f32 },
    CancelTimer { name: String },
    /// On-screen banner for a few seconds. Text may use {var}.
    Message { text: String, #[serde(default = "d_msg_secs")] seconds: f32 },
    /// Raise a named event that Event triggers and state transitions can react to.
    Emit { name: String },
    Teleport { to: [f32; 3] },
    PushPlayer { velocity: [f32; 3] },
    Shake { amount: f32 },
    /// A blast: throws loose things, hurts everything with health inside `radius` (less with distance), breaks what can break, and shoves the player.
    Explode { #[serde(default)] pos: Pos, radius: f32, #[serde(default = "d_push")] push: f32, #[serde(default)] damage: f32 },
    /// Throw a loose thing: "self", "other", "tag:name" or "template:name". m/s; `away` adds speed directly away from the player.
    Push { target: String, #[serde(default)] velocity: [f32; 3], #[serde(default)] away: f32 },
    /// Feedback cue for audio/visual/ui channels: channel is "sound", "visual", "ui" or "motion".
    Cue { channel: String, name: String },
    /// Fire an animation trigger (declared in `animation.transitions`), for example an attack or emote.
    Animate { trigger: String },
    SetColor { target: String, color: [f32; 4] },
    If { cond: Cond, then: Vec<Action>, #[serde(default, rename = "else")] otherwise: Vec<Action> },
    Repeat { times: u32, actions: Vec<Action> },
    /// Open the shop screen (needs `monetization`).
    OpenShop,
    /// Offer a rewarded ad by id (needs `monetization.rewarded`). The reward runs only after the whole ad is watched.
    ShowRewarded { ad: String },
    /// Ask for an interstitial ad now (respects `min_gap`).
    ShowInterstitial,
}
fn d_push() -> f32 { 12.0 }
fn d_msg_secs() -> f32 { 2.5 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine { pub initial: String, pub states: BTreeMap<String, State> }

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default)] pub on_enter: Vec<Action>,
    #[serde(default)] pub on_exit: Vec<Action>,
    /// Move to another state after this many seconds in this one.
    #[serde(default)] pub after: Option<After>,
    #[serde(default)] pub transitions: Vec<Transition>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct After { pub seconds: f32, pub to: String }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition { pub event: String, pub to: String, #[serde(default, rename = "if")] pub cond: Option<Cond> }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HudLine { pub text: String, #[serde(default, rename = "if")] pub cond: Option<Cond> }

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct BotSpec {
    /// Tags to walk toward, in priority order (the first tag that has anything alive wins).
    #[serde(default)] pub seek: Vec<String>,
    /// Tags to steer around.
    #[serde(default)] pub avoid: Vec<String>,
    /// Tags to fight: walk to them and press the action key.
    #[serde(default)] pub fight: Vec<String>,
    /// Where to stand when nothing else applies.
    #[serde(default)] pub goal: Option<[f32; 3]>,
    /// Seconds the playtest may run before it gives up.
    #[serde(default)] pub give_up: Option<f32>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Issue { pub severity: &'static str, pub path: String, pub message: String }
impl Issue { pub fn err(path: impl Into<String>, m: impl Into<String>) -> Self { Self { severity: "error", path: path.into(), message: m.into() } }
             pub fn warn(path: impl Into<String>, m: impl Into<String>) -> Self { Self { severity: "warning", path: path.into(), message: m.into() } } }

pub const BUILTIN_VARS: [&str; 3] = ["score", "health", "time"];

impl Project {
    /// Parse and validate. On failure every problem is listed with a path and a plain-English fix.
    pub fn from_json(text: &str) -> Result<(Project, Vec<Issue>), Vec<Issue>> {
        let mut p: Project = serde_json::from_str(text).map_err(|e| vec![Issue::err(format!("line {} column {}", e.line(), e.column()), format!("{e}. Check spelling of field names and that every value has the right type; see SAILOR_PROJECT_CONTRACT.md"))])?;
        crate::assetlib::expand(&mut p)?;
        let issues = p.validate();
        if issues.iter().any(|i| i.severity == "error") { Err(issues) } else { Ok((p, issues)) }
    }

    pub fn validate(&self) -> Vec<Issue> {
        let mut v: Vec<Issue> = vec![];
        let fin = |x: f32| x.is_finite();
        if self.sailor != CONTRACT_VERSION { v.push(Issue::err("sailor", format!("contract version must be {CONTRACT_VERSION}, got {}", self.sailor))); }
        if self.name.trim().is_empty() { v.push(Issue::err("name", "the game needs a name")); }
        if let Some(u) = &self.ui {
            if !crate::uipack::look_ids().contains(&u.look.as_str()) { v.push(Issue::err("ui.look", format!("unknown look \"{}\"; use one of {}", u.look, crate::uipack::look_ids().join(", ")))); }
            if !(1.0..=6.0).contains(&u.splash_seconds) { v.push(Issue::err("ui.splash_seconds", "splash_seconds must be 1..6")); }
            if u.tips.len() > 8 || u.tips.iter().any(|t| t.chars().count() > 80) { v.push(Issue::err("ui.tips", "at most 8 tips, each up to 80 characters")); }
            for (k, t) in [("splash_title", &u.splash_title), ("splash_subtitle", &u.splash_subtitle)] { if t.as_ref().is_some_and(|t| t.chars().count() > 40) { v.push(Issue::err(format!("ui.{k}"), "up to 40 characters")); } }
        }
        let [hx, hz] = self.world.half;
        if self.world.open { if !(20.0..=1000.0).contains(&hx) || !(20.0..=1000.0).contains(&hz) { v.push(Issue::err("world.half", "an open world must be between 20 and 1000 metres from the centre to its edge, on both axes")); } }
        else if !(4.0..=60.0).contains(&hx) || !(4.0..=60.0).contains(&hz) { v.push(Issue::err("world.half", "arena half-size must be between 4 and 60 metres on both axes")); }
        if !(-60.0..=-1.0).contains(&self.world.gravity) { v.push(Issue::err("world.gravity", "gravity must be a negative number between -60 and -1")); }
        for (i, o) in self.world.obstacles.iter().enumerate() {
            if o.half.iter().any(|h| !fin(*h) || *h <= 0.0) { v.push(Issue::err(format!("world.obstacles[{i}].half"), "half-sizes must be positive numbers")); }
        }
        for (i, h) in self.world.houses.iter().enumerate() { for m in h.issues() { v.push(Issue::err(format!("world.houses[{i}]"), m)); } } if self.world.houses.len() > 12 { v.push(Issue::err("world.houses", "at most 12 houses")); }
        if !self.world.open && !(self.world.flat.is_empty() && self.world.paths.is_empty()) { v.push(Issue::err("world.paths", "`flat` and `paths` shape the land of an open world; set `open` to true")); }
        if self.world.flat.len() > 12 || self.world.flat.iter().any(|p| !p.iter().all(|x| x.is_finite()) || !(2.0..=60.0).contains(&p[2])) { v.push(Issue::err("world.flat", "at most 12 places of [x, z, radius], radius 2 to 60")); }
        if self.world.paths.len() > 6 || self.world.paths.iter().any(|p| !(2..=12).contains(&p.points.len()) || !(0.6..=8.0).contains(&p.width) || !p.points.iter().flatten().all(|x| x.is_finite())) { v.push(Issue::err("world.paths", "at most 6 paths of 2 to 12 points, 0.6 to 8 m wide")); }
        let inside = |p: [f32; 3]| p[0].abs() <= hx && p[2].abs() <= hz && fin(p[1]);
        if !inside(self.player.start) { v.push(Issue::err("player.start", "player must start inside the arena")); }
        if !(1.0..=100.0).contains(&self.player.health) { v.push(Issue::err("player.health", "health must be between 1 and 100")); }
        if let Some(a) = &self.animation { if let Err(es) = crate::animdata::build(a) { for e in es { let (path, msg) = e.split_once(": ").map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or(("animation".into(), e.clone())); v.push(Issue::err(path, msg)); } } }
        let pieces = self.player.cape.is_some() as u32 + self.objects.iter().filter(|o| self.templates.get(&o.template).is_some_and(|t| t.cloth.is_some())).map(|o| o.count).sum::<u32>(); if pieces > crate::gamecloth::MAX_PIECES as u32 { v.push(Issue::err("objects", format!("{pieces} pieces of simulated cloth; the limit is {}", crate::gamecloth::MAX_PIECES))); }
        if self.player.cape.is_some() && self.player.character.is_none() { v.push(Issue::err("player.cape", "a cape needs `player.character`")); }
        if self.player.air_jumps > 3 { v.push(Issue::err("player.air_jumps", "air_jumps must be 0 to 3")); }
        if let Some(d) = self.player.dash { if !(8.0..=40.0).contains(&d.speed) || !(0.05..=0.6).contains(&d.secs) || !(0.0..=5.0).contains(&d.cooldown) { v.push(Issue::err("player.dash", "dash needs speed 8..40, secs 0.05..0.6, cooldown 0..5")); } }
        if let Some(d) = self.player.camera.distance { if !(3.0..=30.0).contains(&d) && !(self.world.sea.is_some() && (3.0..=90.0).contains(&d)) { v.push(Issue::err("player.camera.distance", "camera distance must be 3 to 30 metres")); } }
        for (path, x) in [("player.camera.dof", self.player.camera.dof), ("player.camera.motion_blur", self.player.camera.motion_blur)] { if let Some(x) = x { if !(0.0..=1.0).contains(&x) { v.push(Issue::err(path, "blur strength must be 0 to 1 (0 = sharp, the default)")); } } }
        if let Some(e) = &self.environment { for (path, msg) in e.issues() { v.push(Issue::err(path, msg)); } }
        if let Some(f) = self.player.camera.pitch { if !(3.0..=80.0).contains(&f) { v.push(Issue::err("player.camera.pitch", "pitch must be 3 to 80 degrees")); } }
        if let Some(f) = self.player.camera.fov { if !(20.0..=110.0).contains(&f) { v.push(Issue::err("player.camera.fov", "fov must be 20 to 110 degrees")); } }
        if let Some(a) = self.player.camera.at { let [wx, wz] = self.world.half; if !a.iter().all(|x| x.is_finite()) || a[0].abs() > wx * 3.0 || a[2].abs() > wz * 3.0 || !(0.5..=80.0).contains(&a[1]) { v.push(Issue::err("player.camera.at", "camera position must be within 3x the arena and 0.5 to 80 m high")); } }
        if !(1.0..=20.0).contains(&self.player.speed) { v.push(Issue::err("player.speed", "speed must be between 1 and 20")); }
        if let Some(c) = &self.player.vehicle {
            if !(8.0..=28.0).contains(&c.max_speed) || !(4.0..=40.0).contains(&c.accel) || !(0.8..=4.0).contains(&c.turn) || !(1.0..=20.0).contains(&c.grip) { v.push(Issue::err("player.vehicle", "vehicle needs max_speed 8..28, accel 4..40, turn 0.8..4, grip 1..20")); }
            if c.color.iter().any(|x| !fin(*x)) { v.push(Issue::err("player.vehicle.color", "color must be four numbers")); }
        }
        let owned_names: Vec<String> = self.monetization.iter().flat_map(|m| m.shop.iter().map(|i| format!("owned_{}", i.id))).collect();
        let vars: BTreeSet<&str> = self.vars.keys().map(String::as_str).chain(BUILTIN_VARS).chain(owned_names.iter().map(String::as_str)).collect();
        let script = self.script.as_ref().map(|s| s.text()).unwrap_or_default(); // a script can hand out tags of its own: tag(thing, "dark")
        let given = script.split("tag(").skip(1).filter_map(|c| { let inside = c.split(')').next()?; let mut q = inside.split('"'); q.next()?; q.next() });
        let tags: BTreeSet<&str> = self.templates.values().flat_map(|t| t.tags.iter().map(String::as_str)).chain(given).collect();
        let ad_ids: BTreeSet<&str> = self.monetization.iter().flat_map(|m| m.rewarded.iter().map(|r| r.id.as_str())).collect();
        let ctx = Ctx { ads: &ad_ids, monet: self.monetization.is_some(), strings: &self.strings, vars: &vars, tags: &tags, templates: &self.templates, machines: &self.machines, animation: &self.animation };
        for (name, m) in &self.models { for s in m.issues() { v.push(Issue::err(format!("models.{name}"), s)); } }
        if self.models.len() > 96 { v.push(Issue::err("models", "at most 96 models per game")); }
        if let Some(n) = &self.player.character { if let Err(e) = crate::actor::load(n) { v.push(Issue::err("player.character", format!("{e}. Built-in actors: {}", crate::actor::BUILT_IN.join(", ")))); } }
        if let Some(n) = &self.player.holds { if !matches!(n.as_str(), "lantern" | "oil_lamp") || self.player.character.is_none() || self.player.fight.is_some() { v.push(Issue::err("player.holds", "a person without a weapon can hold `lantern` or `oil_lamp`")); } }
        let mut armed = |path: String, f: &Option<crate::combat::FightSpec>, body: bool| if let Some(f) = f { if f.props().is_empty() { v.push(Issue::err(format!("{path}.fight.weapon"), format!("unknown weapon '{}'. Weapons: {}", f.weapon, crate::combat::weapon_names().join(", ")))); } if !(0.0..=1.0).contains(&f.skill) || !(0.0..=100.0).contains(&f.damage) { v.push(Issue::err(format!("{path}.fight"), "skill must be 0 to 1 and damage 0 to 100")); } if !body { v.push(Issue::err(format!("{path}.fight"), "a fighter needs a `character` (and, as an opponent, `health` and a `chase` behaviour)")); } };
        armed("player".into(), &self.player.fight, self.player.character.is_some()); for (n, t) in &self.templates { armed(format!("templates.{n}"), &t.fight, t.character.is_some() && t.health.is_some() && matches!(t.behavior, Behavior::Chase { .. })); }
        for (name, t) in &self.templates {
            let p = format!("templates.{name}");
            if let Some(m) = &t.model { if !self.models.contains_key(m) { v.push(Issue::err(format!("{p}.model"), format!("unknown model '{m}'. Defined models: {}", names(self.models.keys())))); } }
            if let Some(c) = &t.cloth { if c.size.iter().any(|s| !(0.2..=8.0).contains(s)) { v.push(Issue::err(format!("{p}.cloth.size"), "cloth width and height must be 0.2 to 8 metres")); } if c.kind == crate::gamecloth::Kind::Cape { v.push(Issue::err(format!("{p}.cloth.kind"), "capes belong on the player (`player.cape`); use flag or curtain here")); } }
            if let Some(n) = &t.prop { if let Err(e) = crate::prop::load(n) { v.push(Issue::err(format!("{p}.prop"), format!("{e}. Built-in props: {}", crate::prop::BUILT_IN.join(", ")))); } if t.scale.is_some_and(|s| !(0.1..=10.0).contains(&s)) { v.push(Issue::err(format!("{p}.scale"), "scale must be 0.1 to 10")); } if t.model.is_some() { v.push(Issue::err(format!("{p}.prop"), "use either prop or model, not both")); } }
            if let Some(n) = &t.character { if let Err(e) = crate::actor::load(n) { v.push(Issue::err(format!("{p}.character"), format!("{e}. Built-in actors: {}", crate::actor::BUILT_IN.join(", ")))); } }
            if !(fin(t.glow) && (0.0..=20.0).contains(&t.glow)) { v.push(Issue::err(format!("{p}.glow"), "glow must be 0 to 20")); }
            if t.size.iter().any(|s| !fin(*s) || *s <= 0.0 || *s > 20.0) { v.push(Issue::err(format!("{p}.size"), "size must be positive numbers up to 20")); }
            if t.tags.is_empty() && t.cloth.is_none() && t.on_touch.is_empty() && t.behavior_is_static() && t.physics.is_none() { v.push(Issue::warn(&p, "has no tags, no on_touch and does nothing: nothing can refer to it")); }
            if t.parts.len() > 16 { v.push(Issue::err(format!("{p}.parts"), "at most 16 parts per template")); }
            for (pi, pt) in t.parts.iter().enumerate() { if pt.size.iter().chain(pt.at.iter()).any(|s| !fin(*s)) || pt.size.iter().any(|s| *s <= 0.0 || *s > 10.0) { v.push(Issue::err(format!("{p}.parts[{pi}]"), "part size must be positive numbers up to 10 and positions finite")); } }
            if let Some(th) = &t.throws {
                if !self.templates.contains_key(&th.template) { v.push(Issue::err(format!("{p}.throws.template"), format!("unknown template '{}'. Defined templates: {}", th.template, names(self.templates.keys())))); }
                if !(0.5..=20.0).contains(&th.every) || !(3.0..=80.0).contains(&th.range) || !(4.0..=40.0).contains(&th.speed) || !(0.0..=0.6).contains(&th.spread) { v.push(Issue::err(format!("{p}.throws"), "throws needs every 0.5..20 s, range 3..80 m, speed 4..40 m/s, spread 0..0.6 rad")); }
            }
            match &t.behavior {
                Behavior::Patrol { points, speed } => { if points.len() < 2 { v.push(Issue::err(format!("{p}.behavior.points"), "patrol needs at least 2 points")); } speed_check(&mut v, &p, *speed); }
                Behavior::Chase { speed, .. } | Behavior::Wander { speed, .. } | Behavior::Flee { speed, .. } | Behavior::Fall { speed } => speed_check(&mut v, &p, *speed),
                Behavior::Orbit { radius, speed, .. } => { speed_check(&mut v, &p, *speed); if *radius <= 0.0 { v.push(Issue::err(format!("{p}.behavior.radius"), "radius must be positive")); } }
                _ => {}
            }
            for (field, list) in [("on_touch", &t.on_touch), ("on_spawn", &t.on_spawn), ("on_expire", &t.on_expire), ("on_death", &t.on_death)] { ctx.actions(&mut v, &format!("{p}.{field}"), list, 0); }
            if !t.on_death.is_empty() && t.health.is_none() { v.push(Issue::warn(format!("{p}.on_death"), "on_death only runs when health reaches 0; give the template a health value")); }
        }
        let mut total = 0usize;
        for (i, o) in self.objects.iter().enumerate() {
            let p = format!("objects[{i}]");
            if !self.templates.contains_key(&o.template) { v.push(Issue::err(format!("{p}.template"), format!("unknown template '{}'. Defined templates: {}", o.template, names(self.templates.keys())))); }
            if !inside(o.at) && self.templates.get(&o.template).is_none_or(|t| t.physics != Some(Physics::Static)) { v.push(Issue::warn(format!("{p}.at"), "placed outside the arena")); }
            if o.count == 0 || o.count > 100 { v.push(Issue::err(format!("{p}.count"), "count must be 1 to 100")); }
            total += o.count as usize;
        }
        if total > self.world.max_things() { v.push(Issue::err("objects", format!("{total} things placed; the limit is {}", self.world.max_things()))); }
        for (i, s) in self.spawners.iter().enumerate() {
            let p = format!("spawners[{i}]");
            if !self.templates.contains_key(&s.template) { v.push(Issue::err(format!("{p}.template"), format!("unknown template '{}'. Defined templates: {}", s.template, names(self.templates.keys())))); }
            if !(s.every.is_finite() && s.every >= 0.1) { v.push(Issue::err(format!("{p}.every"), "spawn interval must be at least 0.1 seconds")); }
            if s.max_alive == 0 || s.max_alive > 200 { v.push(Issue::err(format!("{p}.max_alive"), "max_alive must be 1 to 200")); }
            if (0..3).any(|k| s.min[k] > s.max[k]) { v.push(Issue::err(format!("{p}.min"), "min must be <= max on every axis")); }
            if let Some(c) = &s.cond { ctx.cond(&mut v, &format!("{p}.if"), c); }
            if let Some(st) = &s.state { ctx.state_ref(&mut v, &format!("{p}.state"), st); }
        }
        if self.rules.len() > MAX_RULES { v.push(Issue::err("rules", format!("{} rules; the limit is {MAX_RULES}", self.rules.len()))); }
        let mut win_path = self.win_when.is_some();
        if let Some(s) = &self.script { let t = s.text(); match crate::gamescript::Script::new(&t, self.seed) { Ok(_) => win_path |= t.contains("win("), Err(e) => v.push(Issue::err("script", e)) } }
        let mut timers: BTreeSet<&str> = BTreeSet::new();
        let mut events: BTreeSet<String> = ["jump", "action", "action2", "dash"].iter().map(|s| s.to_string()).collect();
        let mut ends = false;
        for (i, r) in self.rules.iter().enumerate() {
            let p = format!("rules[{i}]");
            match &r.when {
                Trigger::Every { seconds } => if !(seconds.is_finite() && *seconds >= 0.05) { v.push(Issue::err(format!("{p}.when.seconds"), "interval must be at least 0.05 seconds")); },
                Trigger::Touch { a, b } => { for (k, s) in [("a", a), ("b", b)] { if let Err(m) = check_selector(s, &ctx, true) { v.push(Issue::err(format!("{p}.when.{k}"), m)); } } }
                Trigger::Becomes { cond } => ctx.cond(&mut v, &format!("{p}.when.cond"), cond),
                Trigger::Enter { machine, state } => ctx.state_ref(&mut v, &format!("{p}.when"), &format!("{machine}.{state}")),
                Trigger::Removed { tag } => if !tags.contains(tag.as_str()) { v.push(Issue::err(format!("{p}.when.tag"), format!("no template has the tag '{tag}'. Tags in use: {}", names(tags.iter())))); },
                _ => {}
            }
            if let Some(c) = &r.cond { ctx.cond(&mut v, &format!("{p}.if"), c); }
            if let Some(st) = &r.state { ctx.state_ref(&mut v, &format!("{p}.state"), st); }
            ctx.actions(&mut v, &format!("{p}.do"), &r.actions, 0);
            if r.actions.is_empty() { v.push(Issue::warn(format!("{p}.do"), "rule has no actions")); }
            collect(&r.actions, &mut timers, &mut events, &mut ends, &mut win_path);
        }
        for (t, tt) in &self.templates { let _ = t; collect(&tt.on_touch, &mut timers, &mut events, &mut ends, &mut win_path); collect(&tt.on_death, &mut timers, &mut events, &mut ends, &mut win_path); collect(&tt.on_expire, &mut timers, &mut events, &mut ends, &mut win_path); collect(&tt.on_spawn, &mut timers, &mut events, &mut ends, &mut win_path); }
        if let Some(mo) = &self.monetization {
            v.extend(crate::monetize::validate(mo));
            for (i, it) in mo.shop.iter().enumerate() { ctx.actions(&mut v, &format!("monetization.shop[{i}].grants"), &it.grants, 0); }
            for (i, r) in mo.rewarded.iter().enumerate() { ctx.actions(&mut v, &format!("monetization.rewarded[{i}].reward"), &r.reward, 0); }
        }
        for (mn, m) in &self.machines {
            let p = format!("machines.{mn}");
            if !m.states.contains_key(&m.initial) { v.push(Issue::err(format!("{p}.initial"), format!("initial state '{}' is not in states: {}", m.initial, names(m.states.keys())))); }
            for (sn, s) in &m.states {
                let sp = format!("{p}.states.{sn}");
                ctx.actions(&mut v, &format!("{sp}.on_enter"), &s.on_enter, 0); ctx.actions(&mut v, &format!("{sp}.on_exit"), &s.on_exit, 0);
                collect(&s.on_enter, &mut timers, &mut events, &mut ends, &mut win_path); collect(&s.on_exit, &mut timers, &mut events, &mut ends, &mut win_path);
                if let Some(a) = &s.after { if !m.states.contains_key(&a.to) { v.push(Issue::err(format!("{sp}.after.to"), format!("unknown state '{}'", a.to))); } if !(a.seconds.is_finite() && a.seconds > 0.0) { v.push(Issue::err(format!("{sp}.after.seconds"), "must be positive")); } }
                for (ti, t) in s.transitions.iter().enumerate() {
                    if !m.states.contains_key(&t.to) { v.push(Issue::err(format!("{sp}.transitions[{ti}].to"), format!("unknown state '{}'", t.to))); }
                    if let Some(c) = &t.cond { ctx.cond(&mut v, &format!("{sp}.transitions[{ti}].if"), c); }
                }
            }
        }
        // Dangling references: things that wait for events/timers nobody raises are almost always typos.
        for (i, r) in self.rules.iter().enumerate() {
            match &r.when {
                Trigger::Timer { name } if !timers.contains(name.as_str()) => v.push(Issue::err(format!("rules[{i}].when.name"), format!("no action ever starts a timer named '{name}'"))),
                Trigger::Event { name } if !events.contains(name) => v.push(Issue::err(format!("rules[{i}].when.name"), format!("no action ever emits an event named '{name}' (built-ins: jump, dash, action, action2)"))),
                _ => {}
            }
        }
        for m in self.machines.values() { for s in m.states.values() { for t in &s.transitions { if !events.contains(&t.event) { v.push(Issue::err("machines", format!("a transition waits for event '{}' but nothing emits it", t.event))); } } } }
        if let Some(c) = &self.win_when { ctx.cond(&mut v, "win_when", c); }
        if let Some(c) = &self.lose_when { ctx.cond(&mut v, "lose_when", c); }
        for (key, tr) in &self.strings { if !tr.contains_key("en") { v.push(Issue::err(format!("strings.{key}"), "every string needs an \"en\" entry (the fallback language)")); } }
        for (k, lines) in [("hud", &self.hud), ("objective", &self.objective)] { for (i, l) in lines.iter().enumerate() {
            for key in string_keys(&l.text) { if !self.strings.contains_key(&key) { v.push(Issue::err(format!("{k}[{i}].text"), format!("@{key} is not in `strings`. Defined: {}", names(self.strings.keys())))); } }
            if let Some(c) = &l.cond { ctx.cond(&mut v, &format!("{k}[{i}].if"), c); }
            for name in placeholders(&l.text) { if !(vars.contains(name.as_str()) || name == "time" || name.strip_prefix('#').is_some_and(|t| tags.contains(t))) { v.push(Issue::err(format!("{k}[{i}].text"), format!("{{{name}}} is not a declared var or a tag count (use {{#tag}}). Vars: {}", names(vars.iter())))); } }
        } }
        if !win_path { v.push(Issue::err("win_when", "the game can never be won: add a `win_when` condition or a rule with a `win` action")); }
        let _ = ends; // health reaching 0 always loses, so every game can be lost
        if self.hud.is_empty() && self.objective.is_empty() { v.push(Issue::warn("objective", "no HUD text: the player will not know what to do")); }
        if let Some(b) = &self.bot { for (k, list) in [("seek", &b.seek), ("avoid", &b.avoid), ("fight", &b.fight)] { for t in list { if !tags.contains(t.as_str()) { v.push(Issue::err(format!("bot.{k}"), format!("no template has the tag '{t}'"))); } } } }
        v
    }
}

impl Template { fn behavior_is_static(&self) -> bool { matches!(self.behavior, Behavior::Static) && self.spin == 0.0 && self.bob == 0.0 } }
fn speed_check(v: &mut Vec<Issue>, p: &str, s: f32) { if !(s.is_finite() && (0.0..=30.0).contains(&s)) { v.push(Issue::err(format!("{p}.behavior.speed"), "speed must be 0 to 30")); } }
fn names<'a, S: AsRef<str> + 'a>(it: impl Iterator<Item = S>) -> String { let v: Vec<String> = it.map(|s| s.as_ref().to_string()).collect(); if v.is_empty() { "(none)".into() } else { v.join(", ") } }

/// `@key` tokens in a text (letters, digits, underscore).
pub fn string_keys(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect(); let mut out = vec![]; let mut i = 0;
    while i < c.len() { if c[i] == '@' { let mut j = i + 1; while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '_') { j += 1; } if j > i + 1 { out.push(c[i + 1..j].iter().collect()); } i = j; } else { i += 1; } }
    out
}

pub fn placeholders(text: &str) -> Vec<String> {
    let mut out = vec![]; let mut rest = text;
    while let Some(a) = rest.find('{') { let Some(b) = rest[a..].find('}') else { break }; out.push(rest[a + 1..a + b].to_string()); rest = &rest[a + b + 1..]; }
    out
}

struct Ctx<'a> { strings: &'a BTreeMap<String, BTreeMap<String, String>>, vars: &'a BTreeSet<&'a str>, tags: &'a BTreeSet<&'a str>, templates: &'a BTreeMap<String, Template>, machines: &'a BTreeMap<String, Machine>, animation: &'a Option<crate::animdata::AnimSpec>, ads: &'a BTreeSet<&'a str>, monet: bool }
fn check_selector(s: &str, c: &Ctx, allow_player: bool) -> Result<(), String> {
    match s {
        "player" if allow_player => Ok(()),
        "self" | "other" => Ok(()),
        _ => if let Some(t) = s.strip_prefix("tag:") { if c.tags.contains(t) { Ok(()) } else { Err(format!("no template has the tag '{t}'. Tags in use: {}", names(c.tags.iter()))) } }
             else if let Some(t) = s.strip_prefix("template:") { if c.templates.contains_key(t) { Ok(()) } else { Err(format!("unknown template '{t}'. Defined: {}", names(c.templates.keys()))) } }
             else { Err(format!("'{s}' is not a selector. Use \"player\", \"self\", \"other\", \"tag:<name>\" or \"template:<name>\"")) },
    }
}
impl Ctx<'_> {
    fn var(&self, v: &mut Vec<Issue>, path: &str, name: &str) { if !self.vars.contains(name) { v.push(Issue::err(path, format!("unknown var '{name}'. Declare it in `vars` (declared: {})", names(self.vars.iter())))); } }
    fn val(&self, v: &mut Vec<Issue>, path: &str, x: &Val) { match x { Val::Num(n) => if !n.is_finite() { v.push(Issue::err(path, "number must be finite")); }, Val::Var(n) => self.var(v, path, n.trim_start_matches('$')) } }
    fn state_ref(&self, v: &mut Vec<Issue>, path: &str, s: &str) {
        match s.split_once('.') { Some((m, st)) => match self.machines.get(m) { Some(mm) if mm.states.contains_key(st) => {}, Some(mm) => v.push(Issue::err(path, format!("machine '{m}' has no state '{st}'. States: {}", names(mm.states.keys())))), None => v.push(Issue::err(path, format!("unknown machine '{m}'. Machines: {}", names(self.machines.keys())))) },
            None => v.push(Issue::err(path, format!("'{s}' must look like machine.state"))) }
    }
    fn cond(&self, v: &mut Vec<Issue>, path: &str, c: &Cond) {
        match c {
            Cond::Var { name, value, .. } => { self.var(v, &format!("{path}.name"), name); self.val(v, &format!("{path}.value"), value); }
            Cond::Count { tag, value, .. } => { if !self.tags.contains(tag.as_str()) { v.push(Issue::err(format!("{path}.tag"), format!("no template has the tag '{tag}'. Tags in use: {}", names(self.tags.iter())))); } self.val(v, &format!("{path}.value"), value); }
            Cond::State { machine, is } => self.state_ref(v, path, &format!("{machine}.{is}")),
            Cond::Speed { value, .. } => { if !(0.0..=60.0).contains(value) { v.push(Issue::err(format!("{path}.value"), "speed must be 0 to 60 m/s")); } }
            Cond::Near { tag, within } => { if !self.tags.contains(tag.as_str()) { v.push(Issue::err(format!("{path}.tag"), format!("no template has the tag '{tag}'"))); } if *within <= 0.0 { v.push(Issue::err(format!("{path}.within"), "must be positive")); } }
            Cond::All { of } | Cond::Any { of } => { if of.is_empty() { v.push(Issue::err(format!("{path}.of"), "needs at least one condition")); } for (i, x) in of.iter().enumerate() { self.cond(v, &format!("{path}.of[{i}]"), x); } }
            Cond::Not { of } => self.cond(v, &format!("{path}.of"), of),
            Cond::Chance { p } => if !(0.0..=1.0).contains(p) { v.push(Issue::err(format!("{path}.p"), "probability must be 0 to 1")); },
            Cond::Health { value, .. } | Cond::Score { value, .. } | Cond::Time { value, .. } => if !value.is_finite() { v.push(Issue::err(format!("{path}.value"), "number must be finite")); },
        }
    }
    fn actions(&self, v: &mut Vec<Issue>, path: &str, list: &[Action], depth: u32) {
        if depth > 4 { v.push(Issue::err(path, "actions are nested too deeply (max 4)")); return; }
        for (i, a) in list.iter().enumerate() {
            let p = format!("{path}[{i}]");
            match a {
                Action::Set { var, value } | Action::Add { var, value } => { self.var(v, &format!("{p}.var"), var); self.val(v, &format!("{p}.value"), value); }
                Action::Random { var, min, max } => { self.var(v, &format!("{p}.var"), var); if min > max { v.push(Issue::err(&p, "min must be <= max")); } }
                Action::Spawn { template, count, aim, pos } => {
                    if !self.templates.contains_key(template) { v.push(Issue::err(format!("{p}.template"), format!("unknown template '{template}'. Defined: {}", names(self.templates.keys())))); }
                    if *count == 0 || *count > 50 { v.push(Issue::err(format!("{p}.count"), "count must be 1 to 50")); }
                    if aim.is_some_and(|a| !(0.0..=60.0).contains(&a)) { v.push(Issue::err(format!("{p}.aim"), "aim speed must be 0 to 60")); }
                    if let Some(r) = pos.ring { if r[0] > r[1] || r[0] < 0.0 { v.push(Issue::err(format!("{p}.pos.ring"), "ring is [min, max] with 0 <= min <= max")); } }
                }
                Action::Despawn { target } | Action::Damage { target, .. } | Action::SetColor { target, .. } => if let Err(m) = check_selector(target, self, false) { v.push(Issue::err(format!("{p}.target"), m)); },
                Action::Hit { tag, range, .. } => { if !self.tags.contains(tag.as_str()) { v.push(Issue::err(format!("{p}.tag"), format!("no template has the tag '{tag}'"))); } if *range <= 0.0 || *range > 20.0 { v.push(Issue::err(format!("{p}.range"), "range must be 0 to 20 metres")); } }
                Action::Goto { machine, state } => self.state_ref(v, &p, &format!("{machine}.{state}")),
                Action::Timer { seconds, .. } => if !(seconds.is_finite() && *seconds > 0.0) { v.push(Issue::err(format!("{p}.seconds"), "must be positive")); },
                Action::Message { text, .. } => for key in string_keys(text) { if !self.strings.contains_key(&key) { v.push(Issue::err(format!("{p}.text"), format!("@{key} is not in `strings`"))); } },
                Action::Animate { trigger } => match self.animation { None => v.push(Issue::err(format!("{p}.trigger"), "this game has no `animation` block, so there is nothing to animate")),
                    Some(a) => if !crate::animdata::trigger_names(a).contains(trigger.as_str()) { v.push(Issue::err(format!("{p}.trigger"), format!("no animation transition waits for '{trigger}'. Triggers: {}", crate::animdata::trigger_names(a).into_iter().collect::<Vec<_>>().join(", ")))); } },
                Action::Cue { channel, .. } if channel == "haptic" => {}
                Action::Message { text, .. } => for name in placeholders(text) { if !(self.vars.contains(name.as_str()) || name.strip_prefix('#').is_some_and(|t| self.tags.contains(t))) { v.push(Issue::err(format!("{p}.text"), format!("{{{name}}} is not a declared var or tag count"))); } },
                Action::Cue { channel, .. } => if channel != "haptic" && crate::telemetry::Channel::parse(channel).is_none() { v.push(Issue::err(format!("{p}.channel"), "channel must be sound, visual, ui, motion or haptic")); },
                Action::If { cond, then, otherwise } => { self.cond(v, &format!("{p}.cond"), cond); self.actions(v, &format!("{p}.then"), then, depth + 1); self.actions(v, &format!("{p}.else"), otherwise, depth + 1); }
                Action::Repeat { times, actions } => { if *times == 0 || *times > 20 { v.push(Issue::err(format!("{p}.times"), "times must be 1 to 20")); } self.actions(v, &format!("{p}.actions"), actions, depth + 1); }
                Action::OpenShop | Action::ShowInterstitial => if !self.monet { v.push(Issue::err(&p, "this game has no `monetization` block, so there is no shop or ads")); },
                Action::ShowRewarded { ad } => if !self.ads.contains(ad.as_str()) { v.push(Issue::err(format!("{p}.ad"), format!("no rewarded ad called '{ad}'. Defined: {}", names(self.ads.iter())))); },
                _ => {}
            }
        }
    }
}
/// Gather which timers get started, which events get emitted, and whether the game can end in a win/loss through actions.
fn collect<'a>(list: &'a [Action], timers: &mut BTreeSet<&'a str>, events: &mut BTreeSet<String>, ends: &mut bool, wins: &mut bool) {
    for a in list { match a {
        Action::Timer { name, .. } => { timers.insert(name); }
        Action::Emit { name } => { events.insert(name.clone()); }
        Action::Win { .. } => { *wins = true; *ends = true; }
        Action::Lose { .. } => { *ends = true; }
        Action::If { then, otherwise, .. } => { collect(then, timers, events, ends, wins); collect(otherwise, timers, events, ends, wins); }
        Action::Repeat { actions, .. } => collect(actions, timers, events, ends, wins),
        _ => {}
    } }
}

#[cfg(test)]
mod contract_tests {
    const DOC: &str = include_str!("../SAILOR_PROJECT_CONTRACT.md");
    /// The contract is what a model reads before it writes a game: its example has to load and be winnable, and every name it lists has to exist.
    #[test] fn the_realistic_example_loads_and_the_bot_wins_it() {
        let a = DOC.find("```json realistic-example").unwrap() + 25; let src = &DOC[a..a + DOC[a..].find("```").unwrap()]; let (p, w) = super::Project::from_json(src).unwrap_or_else(|e| panic!("{e:?}")); assert!(w.len() < 4, "{w:?}");
        let r = crate::gamerules::playtest(&p, 90.0); assert_eq!(r.outcome, "won", "after {} s with {} health", r.seconds, r.health);
    }
    #[test] fn every_prop_actor_and_weapon_is_listed() { for n in crate::prop::BUILT_IN.iter().copied().chain(crate::combat::weapon_names()) { assert!(DOC.contains(n), "the contract does not mention the prop {n}"); } for n in crate::actor::BUILT_IN { assert!(DOC.contains(&n.to_uppercase()), "{n}"); } }
    #[test] fn every_script_function_it_names_exists() {
        let src = include_str!("gamescript.rs"); let part = &DOC[DOC.find("Read: `").unwrap()..DOC.find("`say` puts").unwrap()];
        let names: Vec<&str> = part.split('(').filter_map(|c| c.rsplit(|ch: char| !(ch.is_ascii_lowercase() || ch == '_')).next()).filter(|n| n.len() > 1).collect(); assert!(names.len() > 50, "{}", names.len());
        for n in names { assert!(src.contains(&format!("\"{n}\"")), "the contract names a function the engine does not have: {n}()"); }
    }
}
