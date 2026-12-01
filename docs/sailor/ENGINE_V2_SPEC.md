# Sailor Engine v2: the great change - design spec

Dec 1, 2026 · @Dave

## The decision

The Rust/wgpu Sailor Engine becomes the only place games run, and Claude authors for it directly. Godot, the three.js Studio path and any Claude-written engine code get no new features from today and are deleted only after the cutover gates in section 14 pass.

This follows what the repo already says in `docs/sailor/NATIVE_ENGINE_MIGRATION.md`, and fixes the contradiction in `engine/AGENTS.md`, which still calls Godot "Sailor's only game engine for new work." That line gets replaced.

|  | Today | After this change |
| --- | --- | --- |
| What Claude writes | One big `GameProject v1` file: 16 component types, 15 rule actions, one player | A Sailor Project: typed data, sandboxed scripts and kit settings, edited by small patches |
| What runs the game | Godot 4 runtime (3,287 lines of GDScript, about 74% football) | Sailor Engine, one runtime for web, phone and desktop |
| Web renderer | WebGL 2, Godot Compatibility mode, hardcoded in `compile-godot.js` | WebGPU with compute shaders; capability-matched, same look on every device |
| Physics | Godot bodies; the Rust sim has its own box and sphere colliders | Rapier through the deterministic core already proven in `sailor_core` |
| Gameplay systems | A 71-line player controller, 65-line NPCs, football hand-written | Kits: tested systems with data settings, each with its own judge |
| Quality check | Boots in Chromium, no errors, screenshot review | Judge per kit plus reference-image comparison plus bots that play |
| Edits | Resubmit the whole project | Patch operations on named entities and files |

**What stays during the change.** Published and private Godot games keep playing until each is rebuilt on the new runtime. The creator app, credits, billing, checkpoints, leases, ownership checks and the Railway worker contract stay as they are. Nothing legacy is rewritten, only frozen.

**What "perfect" means in this spec.** Every capability is a kit with a written contract, a passing judge scenario and a reference game. If it has no judge it is not counted as done.

## How the pieces fit

&#91;embedded content: architecture · 4 layers, 1 feedback loop\]

Claude only ever changes the project; the engine is the one thing that runs it, and the judge's findings go straight back to Claude until the game passes.

## Engine core rebuild

The hardcoded `Sim::step` is replaced by a component registry, a deterministic system scheduler and one Rapier world, keeping the fixed 1/60 s clock and the state-hash gate.

**What the code does today (read from the repo)**

- `ecs.rs` (112 lines) has six fixed storages: transforms, velocities, colliders, bodies, renderables, players. Adding a component means editing Rust.
- `Sim::step` in `sim.rs` runs NPC brains, player movement, stamina, health, footsteps and collisions in one function. Health and stamina are single fields on `Sim`, so there is exactly one player.
- Collisions use the engine's own box and sphere tests. Rapier is in `Cargo.toml` but is only used in `articulate/physics.rs` for character joints.
- Game events are a fixed enum of six: PickedUp, ZoneEntered, GuardAlert, Caught, Jumped, Footstep.
- `sailor-platform/crates/sailor_core` already has what the game sim lacks: a Rapier world, ChaCha8 RNG, an event bus and a 10,000-tick hash gate that passes.

**The rebuild, in order**

1. **Component registry** (`registry.rs`, new). Every component is declared once with a name, Rust type, default, JSON schema, whether it enters the state hash and whether it replicates online. The Sailor Project schema in section 4 is generated from this registry, so the engine and the contract cannot drift apart. Script-defined data uses a typed dynamic component.
2. **Entities** get stable string names plus the existing generational handle, a parent/child hierarchy with transform propagation, prefabs, tags and layers.
3. **System scheduler** (`systems/`, new). Fixed phase order: input, script-before, navigation and AI, controllers, kit steps, physics, contacts to events, script-after, animation, audio events, render extraction. Each system declares what it reads and writes. It runs single-threaded first; threading is allowed only if the state hash stays identical.
4. **Events** become `{name, source, target, data}` with built-in engine events, so scripts and rules can use any name. The six-variant enum goes away.
5. **One physics world.** `sailor_core`'s Rapier world becomes `physics.rs` in the engine. It provides the character controller, sensors for triggers, raycast, shape-cast and overlap queries (exposed to scripts), and joints for vehicles. The box and sphere solver in `sim.rs` is deleted.
6. **Per-entity state.** Health, stamina, inventory and score become components, so any number of players and NPCs can have them.
7. **Save, load and replay.** Snapshots cover every registered component. A replay is the seed plus the input stream, and its hash is the proof the judge and online play both rely on.
8. **Render extraction** keeps the existing `DrawItem` contract, so the roughly 28,000-line character stack (skinning, hair, skin, faces) keeps rendering untouched.

**Gates for this section**

- The current demo, rebuilt on the registry, produces a byte-identical replay twice.
- Native and WASM builds produce the same hash after 10,000 ticks. Rapier needs its cross-platform determinism option for this; I have not verified that it holds on WASM, so this is the first spike.

## Sailor Project v2: the contract Claude writes

A game becomes a folder of small, validated files that the engine loads directly, so Claude never writes engine code and edits touch only what changed.

**What carries over from `GameProject v1`** (`engine/src/project/schema.js`): asset provenance (library, generated, upload, foundry, with sha256), the ten Style DNA presets, the `path: message` validation errors that Claude already learns to fix, and the rule that raw engine code is rejected.

**Folder layout**

- `sailor.project.json`: id, title, platforms, start scene, Style DNA, minimum engine version, kits used.
- `scenes/<id>.json`: named entities with parent, prefab and component values; world settings.
- `prefabs/<id>.json`: reusable entity templates (a car, an enemy, a coin).
- `scripts/<name>.luau`: game logic (section 5).
- `kits/<kit>.json`: tuning for each kit, such as vehicle handling or weapon stats.
- `data/<table>.json`: items, enemies, levels, dialogue, any table the scripts read.
- `ui/<screen>.json`: menus and HUD.
- `assets.json`: every asset with source, licence and hash; untagged assets are rejected, as `sailor_safety` already enforces.
- `playtests/<name>.json`: scenarios the judge runs for this game, written by Claude (a goal, a start state, a bot script).

**Component groups** (each is registered in the engine, section 3)

| Group | Components |
| --- | --- |
| Space | transform, parent, bounds, layer, tag, prefab |
| Look | mesh, skinned\_mesh, material, character, light, decal, particles, trail, sky, water, terrain, foliage |
| Physics | body, collider, trigger, joint, character\_controller, vehicle, projectile |
| Gameplay | health, damage, team, inventory, pickup, weapon, ability, stats, status\_effect, interactable, checkpoint, objective |
| AI | brain, perception, nav\_agent, crowd\_member, spawner |
| Camera and input | camera\_rig, input\_map, control\_scheme |
| UI and audio | ui\_screen, ui\_widget, hud\_bind, sound\_emitter, music\_state, listener |
| Online | replicated, owner, interest |
| Meta | script, timer, save\_slot, shop\_item |

**Rules and scripts are one path.** Simple `when / if / do` rules (an upgrade of the v1 rules) are compiled to the same script form at load time, so there is one way logic runs, one debugger and one determinism guarantee.

**Edits are patches, not resubmits.** Operations: `add_entity`, `set_component`, `remove_component`, `move_entity`, `delete_entity`, `add_asset`, `write_file`, `edit_file` (search and replace inside one file). A batch is atomic, returns the new project hash and a diff, and is validated before it is applied. One file stays small enough for a single Claude answer; the project has no size limit. Claude reads through a file index and opens only what it needs, as the legacy open-game builder already does with its `// @file` index.

**Versioning.** The engine reports which project versions it supports and returns the existing `UpgradeRequired` result from `sailor_patcher` when a project is newer.

**Migration from v1.** A deterministic converter maps the 16 v1 components and 15 actions to v2, lifts the one-player limit, and turns `stadium.match` into configuration for the ball-sports kit. A converted game must pass a replay and screenshot parity check before it moves.

## Scripting

Novel mechanics run as sandboxed, deterministic scripts inside the engine, and the choice of script language is settled by a bake-off because the obvious choice has a problem on the web.

**Why scripts at all.** Kits cover known systems (driving, shooting, platforming). A new idea such as "every coin flips gravity" needs logic Claude writes. Scripts call kit and engine functions; they never touch rendering or the OS.

**The finding.** `sailor-platform/README.md` lists Luau scripting as the plan, "not started." The Rust binding for Luau, [mlua](https://github.com/mlua-rs/mlua), supports WebAssembly only through the `wasm32-unknown-emscripten` target. A wgpu game in the browser is normally built for `wasm32-unknown-unknown`. Mixing the two is unproven. Two pure-Rust Lua ports build for `wasm32-unknown-unknown` directly ([rilua](https://docs.rs/crate/rilua/latest) and [omnilua](https://docs.rs/crate/omnilua/0.4.3)), but both describe themselves as young. I read project descriptions, not the code, so none of this is verified yet.

**Bake-off (first spike of this section)**

| Candidate | Native | Web build | Open question |
| --- | --- | --- | --- |
| Luau through mlua | Yes, with a built-in sandbox mode | Only through emscripten | Does it link with a wgpu web build? |
| Pure-Rust Lua (rilua, omnilua) | Yes | Yes, `wasm32-unknown-unknown` | Maturity, speed, maintenance |
| Rhai (pure-Rust script language) | Yes | Yes | Not checked here; speed on many scripted entities |

The winner must pass four gates: identical results native versus web over a 1,000-tick replay; working instruction and memory limits; acceptable speed with 500 scripted entities on a mid-range phone; and correct output on a fixed set of 30 mechanic prompts that Claude writes scripts for. The engine's script API stays language-neutral, so switching language later does not change any project.

**Sandbox rules, whichever language wins**

- No clock, no file or OS access. Time is the tick count; randomness is the engine's seeded ChaCha8.
- Math in anything that affects the simulation goes through one deterministic library (for example the `libm` crate), because trigonometry can differ across platforms.
- An instruction budget per script per tick and a memory cap per project. A script that exceeds either is stopped, the engine emits an event and the game continues.
- Script state lives in components, not in the VM's globals. That makes hot reload, save and load, and replay work.

**API surface** (documented once, which also generates Claude's reference): world (find, spawn, destroy, get and set components, query by tag), events (listen, emit), timers, physics queries, input, UI, audio, camera, saves, the seeded RNG, math, and online hooks.

**Errors.** A script error disables only that script, uses the same `path: message` format with line numbers, and goes back to Claude on the next round. A short ring buffer of recent script calls is kept for the judge.

**Hot reload.** Replacing a script while the game runs keeps entity state, because state is in components. This is what makes "change the game by chatting while it runs" possible.

## Runtime on web, phone and desktop

The same engine code ships as one library with three thin shells: browser, phone and desktop. Nothing in the engine is allowed to know which one it is running in except through small platform interfaces.

**What the repo has today**

- `engine-core` is a binary crate: `src/main.rs` (424 lines) holds every command-line mode, and there is no `lib.rs`. Nothing can be embedded or compiled for the browser as it stands.
- It uses wgpu 24 and winit 0.30. A newer wgpu release exists (docs.rs lists 29.x), so an upgrade is needed before the water work, which depends on newer features.
- Input is keyboard only (`KeyCode` in `main.rs`).
- Audio synthesizes cues into a `Mixer`, but the only output devices are `NullSink` and a WAV capture. There is no real speaker output.
- Saves and economy snapshots are JSON files; there is no storage interface.

**Target layout**

- `engine-core` becomes a library with no window or OS code.
- `sailor-player` is the shell: native window on desktop, canvas on the web, activity on Android.
- `sailor-cli` keeps the existing modes (character build, renders, judge) and moves out of `main.rs`.

**Platform interfaces** the engine calls and each shell implements

- Surface and resize.
- Input: all game code reads named actions from `input_map`, never raw keys. Sources are keyboard, mouse with pointer lock, touch with an on-screen joystick and buttons drawn by the engine, swipe and pinch gestures, and gamepads. Haptics go through the platform.
- Audio output: a real sink per platform (the `cpal` library has a browser backend; I have not verified it with this setup).
- Storage: files on desktop, browser storage on the web, behind one interface for saves and cloud sync.
- Assets: HTTP loading on the web with streaming and range requests; files on desktop.
- Clock and lifecycle: pause when the tab or app is hidden.

**Web delivery** mirrors what already works for Godot in `godot-publish.js`: the engine runtime is content-hashed once and shared across every game, and each game version stores only its project bundle and assets. Players download the engine once. Compression, code splitting and a first-frame budget are set per release.

**Browsers and fallback.** WebGPU availability varies by browser and operating system and must be measured on real devices, not assumed. Where it is missing, wgpu can fall back to WebGL 2, which has no compute shaders, so features that need compute (the FFT ocean, GPU particles) use baked data there instead, as in the water plan.

**Phones.** Android keeps the existing TWA packaging in `engine/src/android.js`, which wraps the web runtime and needs no separate native build at first. iOS plays in Safari; a native iOS build needs a macOS runner and signing, which are owner items.

**Desktop** uses the same code as a native binary, which is also the headless judge target.

**Order of work**

1. Upgrade wgpu and winit.
2. Split `engine-core` into library, player and CLI.
3. Build for the browser: canvas surface, asset loader, game loop.
4. Input actions, then touch and gamepad.
5. Real audio sinks.
6. Storage interface.
7. Project bundle loader (section 4).

**Gate.** One sample game from the new project format boots and plays in desktop Chrome, mobile Chrome on a mid-range Android phone and Safari on iPhone, and its replay hash matches the native build.

## Renderer

The renderer becomes a render graph over a persistent GPU scene, so any pass can be added, swapped or dropped per device without changing how a game looks.

**What `renderer.rs` does today (719 lines)**

- One forward pass into an `Rgba16Float` target with `Depth32Float`, then a tone-map pass that also does the sky, a ring-gather bloom and the portrait backdrop.
- One directional sun shadow, a 2048 map that follows the camera in a 60 m box. No cascades, no point or spot shadows.
- At most 8 local lights (`MAX_LIGHTS`), all sent in one uniform block.
- A procedural sky cube map of 32 pixels with 6 mip levels, not a convolved environment.
- A SSAO pass, no temporal anti-aliasing, no MSAA (captures are supersampled instead), no culling, no LOD, no occlusion.
- No compute shaders anywhere in the renderer.
- Meshes are fixed numeric ids (humanoid 3, creature 10, and so on) and the instance layout uses all 16 vertex attribute locations, so adding data to an instance means squeezing it into existing bits.
- Water is material layer 101 and terrain 100, drawn by the same forward shader.

**Target design**

1. **Render graph.** Passes declare inputs and outputs; the graph handles resource lifetime and ordering. This replaces the single `draw` function and is what lets a pass be dropped or replaced on a weaker device.
2. **Persistent GPU scene.** A mesh pool, a material table and an instance buffer that are updated incrementally, with meshes referenced by handle instead of a fixed id. Storage buffers where supported; a packed vertex path for WebGL 2.
3. **Materials.** Families (standard, skin, hair, water, foliage, glass, terrain) sharing one set of lighting functions. Style DNA presets map to material and post parameters, not to separate renderers.
4. **Lighting.** Cascaded sun shadows, shadows for a limited number of spot and point lights, clustered light lists replacing the 8-light cap, baked irradiance probes first and a screen-space or voxel bounce later, an atmosphere model for day and night, and volumetric fog and clouds after that.
5. **Visibility and scale.** Frustum culling, then GPU occlusion culling where compute exists, LOD chains produced by the asset pipeline, impostors for distant foliage, indirect instanced draws, and world streaming that reuses the existing chunk streamer.
6. **Anti-aliasing and upscaling.** Temporal anti-aliasing and a WGSL port of an FSR-class upscaler (MIT licensed, per the water plan).
7. **Post.** A real bloom mip chain, depth of field, motion blur, eye adaptation and colour grading driven by Style DNA.
8. **Water, terrain and effects.** The water module from the water plan plugs in as a pass group with depth and colour copies for refraction. Terrain moves from analytic noise to a streamed heightfield with splat materials. GPU particles have a CPU fallback.

**Same look on every device.** Each pass has implementations for different capabilities, all calling the same shading and colour functions. The capability probe and budget solver from the water plan choose the implementation, so a weaker device shows less detail but the same colours and mood. No quality tiers appear anywhere in settings.

**Verification.** Golden-image tests compare each pass against a reference within a tolerance. The existing `verify_hardware` check, which rejects software adapters, stays in place so a software-Vulkan capture is never mistaken for a hardware result.

**Order of work**

1. Render graph with the current passes ported across, with identical output on the existing golden captures.
2. GPU scene and handle-based meshes.
3. Cascaded shadows and clustered lights.
4. Culling, LOD and instancing.
5. Temporal anti-aliasing and upscaler.
6. Water, terrain and weather (water plan work packages).
7. Global illumination, atmosphere and volumetrics.

**Gate.** The existing character close-ups and the lake scene render identically through the new graph, then each later step passes its own reference-image comparison.

## Kits: every gameplay system, built once and tested

A kit is a Rust gameplay system with data settings, a script API, an example project and a judge scenario. Claude composes and tunes kits; scripts handle what no kit covers. Football today is 2,400 lines of hand-written GDScript; as a kit it becomes configuration for all ball sports.

**What every kit must ship**

1. A component schema registered in the engine (section 3).
2. Systems that run in the fixed scheduler and stay deterministic.
3. A script API and a short reference page for Claude.
4. One example project that uses only that kit.
5. A judge scenario with numeric pass criteria (a bot plays it; feel metrics are measured).
6. A performance budget measured on the capability probe.

| Kit | What it provides | Judge scenario | Unlocks |
| --- | --- | --- | --- |
| Character movement | Third person, first person, top-down, side-scroll; coyote time, jump buffering, slopes, climbing, swimming, gliding, dashing | A bot clears an obstacle course; jump arcs are identical across runs | Astro Bot, Horizon, Far Cry |
| Camera | Follow, orbit, shoulder, first person, isometric, broadcast, lock-on, collision avoidance, shake | The target stays in frame and the camera never clips geometry on a test route | all 3D games |
| Vehicles | Wheeled (suspension, tyre grip, drift), boats with buoyancy, aircraft, hover, bikes, mounted animals | A scripted lap stays stable and recovers from flips | GTA, Rocket League |
| Combat | Melee hit boxes, combos, blocking, hit reactions; hitscan and projectile weapons, ammo, recoil; abilities, status effects | A bot defeats dummies in an expected time; hit registration is identical on replay | Far Cry, Horizon, Fortnite |
| AI and navigation | Behaviour trees, perception, navigation mesh generation and pathfinding, steering, crowds, squads, boss patterns | Agents reach goals around obstacles; a dense crowd never deadlocks | GTA, Horizon, FIFA |
| Ball sports | Ball physics with spin, goals, rules engine, formations, player roles, referee | A full match finishes; the offside and restart rules pass a test suite | FIFA, Rocket League |
| World and streaming | Terrain, roads and splines, building and city generation, interiors, foliage scatter, streaming, day and night, weather | A long route runs with no frame hitch above budget and no visible pop-in | GTA, Horizon, Far Cry |
| Water | The water plan: ocean, rivers, floods, wakes, swimming, boats | The six water judge scenes | any game with water |
| Building and destruction | Piece snapping, structural rules, destructible props, fire spread | Build and destroy sequences give identical hashes; frame time stays in budget | Fortnite, Far Cry |
| Items, economy, progression | Inventory, crafting, XP, skill trees, loot tables, shops | Ledger replay matches every wallet (the existing economy guarantee) | most games |
| Quests and dialogue | Objective graphs, triggers, dialogue trees, cutscene timelines | Graph analysis proves every quest can finish and none can soft-lock | GTA, Horizon |
| UI | Text with proper fonts, layout, menus, HUD widgets, minimap, markers, localization, accessibility options | Screenshots at five aspect ratios with no overflow and large enough touch targets | every game |
| Audio | Spatial sound with occlusion, music states, surface footsteps, ducking | Loudness within limits, no clipping, every event has a cue | every game |
| Animation | State machines and blend trees, inverse kinematics, retargeting, ragdoll, facial animation | Foot-slide is under a threshold; transitions keep contact | all characters |
| Online | Rollback for small matches, authoritative server for large ones, lobbies, matchmaking | Two clients stay hash-identical under simulated latency | Fortnite, Rocket League |
| Cinematics and photo mode | Timelines, camera paths, subtitles | A cutscene replays identically | story games |
| Turn-based and puzzle | Grid, card, match-3, word, quiz and idle loops | Existing runner, match-3, quiz and idle games rebuilt with the same results | the legacy genres |
| 2D | Sprites, tile maps, 2D physics, 2D lighting | A 2D platformer test plays through | the many 2D games creators make |
| Saves and cloud | Slots, cloud sync, migration between versions | Save, update the project, load: state preserved | every game |
| Store hooks | In-app purchase, ads, creator payouts via the existing platform services | The existing sandbox purchase flow passes | monetized games |

**Build order, by how many reference games each unlocks.** Character movement, camera and UI first; then animation, audio and saves; then combat, AI and navigation; then vehicles and world streaming; then ball sports, building, quests and online. Water runs in parallel on its own track. Turn-based and 2D come early because Sailor's current players already make those games.

## Reference-game coverage

The engine counts as general when it can express all seven reference games below plus the four genres Sailor already ships. "Express" means a described version of the game is built, runs, and passes its judge. It does not mean matching the studio's art, content or polish.

| Game | Kits it needs | Hardest part | What Claude must be able to author |
| --- | --- | --- | --- |
| GTA-style open world | World and streaming, vehicles, AI and crowds, combat, quests, audio (radio), UI (map), saves, cinematics | City-scale content and traffic and pedestrian density | A city layout, road network, mission graphs, wanted-level rules |
| Horizon-style adventure | Character movement (climbing), combat (ranged, weak points), AI, world, water, items and crafting, quests | Large machine creatures: animation, leg inverse kinematics and weak-point damage | Creature definitions, hunting encounters, traversal routes |
| Fortnite-style battle royale | Combat, building and destruction, online, world, items, store hooks | 100-player netcode, server hosting, anti-cheat | Map, loot tables, storm schedule, building rules |
| FIFA-style sports | Ball sports, AI, animation, camera, UI, saves, items (careers) | Player animation quality and tactical AI depth; licences are not an engine problem | Teams, formations, rules, career structure |
| Rocket League-style | Vehicles, ball physics, online | Rollback netcode feel; physics determinism across devices | Arena, car tuning, match rules |
| Far Cry-style shooter | Character movement (first person), combat, AI (stealth, outposts), world, vehicles, fire in building and destruction | Weapon feel and fire spread simulation | Outposts, weapon stats, faction behaviour, map |
| Astro Bot-style platformer | Character movement, camera, animation, audio, haptics | Dozens of one-off mechanics, each polished | Per-level mechanic scripts, level layouts |
| Football (existing, 2,400 lines of Godot) | Ball sports, AI, animation, UI, saves | Matching the current match engine's behaviour | Config converted from `stadium.match` |
| Runner, match-3, quiz, idle (existing) | Turn-based and puzzle, 2D, UI, saves | Matching current level data and balance | Config converted from the legacy genre files |

**Reading it.** Character movement, camera, UI, animation and audio appear in almost every row, which is why they are built first. Online play appears in only three, so it comes late. The hardest part in most rows is content scale or polish rather than the engine, which is where the honest limit of this plan sits.

**How this table is used.** Each row becomes a reference project in the repo and a judge scenario. The hidden half of the breadth test (section 12) uses games that are not on this list.

## Content and asset pipeline

Every asset enters through one importer into one engine format with its licence and provenance attached, so a game can only contain assets the engine can trace and render correctly at any device level.

**What exists today**

- The legacy library: 72 packs, about 5,300 models (four skeleton characters with 95 clips each), 709 sounds, 85 texture maps and 4,842 UI images, from free-licence sources (Kenney, KayKit, Poly Haven, ambientCG), refreshed by `scripts/fetch-assets.js` with licence evidence checks.
- `engine/src/foundry`: AI generation behind a vault keyed by a hash of the request, so the same asset is never paid for twice. The Tripo provider only registers when a key is set.
- The TRELLIS.2 decision record: an MIT-licensed 3D generator, disabled until a checkpoint is pinned and licences are reviewed; it needs a GPU with 24 GB or more, and the worker is an untested skeleton.
- Sailor's own character generator: forge, templates, rig, face and groom, plus `--build-character` for a checksummed package.
- In the engine: glTF import with a built-in mesh fallback, deterministic export bundles with a SHA-256 per file, and the provenance ledger in `sailor_safety` that blocks untagged assets.

**One engine format (Sailor Asset Package).** glTF 2.0 with KTX2 (Basis Universal) textures, compressed meshes, a LOD chain, a simplified collision shape and a metadata record: source, licence, hash, AI-generated flag. The engine loads only this format.

**Pipeline stages**

1. **Library migration.** The 72 packs are re-ingested once through the importer. Licence evidence carries over. A search tool lets Claude find assets by meaning and tag.
2. **Hero characters** keep using Sailor's own generator, which stays the preferred path for people and animals.
3. **Generated props, vehicles and buildings.** Generator output goes through: clean-up and retopology (the existing `retopo` code), UV and texture bake, LOD, a rig through the existing articulate pipeline, then validation. Providers sit behind the foundry interface, so Tripo today and TRELLIS.2 later swap without changes elsewhere.
4. **Procedural worlds.** Terrain from a description (heightfields, erosion, biome rules), roads and cities from modular building pieces, foliage scatter with ecological rules, interiors from room graphs. These are part of the world kit.
5. **Style coherence.** Style DNA is applied at the material level and a palette-matching step recolours mixed-source assets, so a library tree and a generated house look like one game. An automatic check renders each asset in the project's style and rejects outliers.
6. **Audio.** The library's 709 sounds plus the engine's synthesized cues as a fallback. The generation provider for sound effects and music is not yet chosen.
7. **Budgets.** Triangle, texture and memory budgets are checked at bundle time. Per-device downscaling uses the same assets, so the look is unchanged.

**Provenance.** Every asset is tagged, `sailor_safety` blocks untagged ones, the SBOM crate records code dependencies, and AI-generated content is flagged for disclosure.

**Gates**

- All 5,300 library models convert to the new format with zero untagged assets.
- 100 random assets render correctly in the judge.
- A test set of 20 generated prompts passes automatic checks: watertight, within the triangle budget, rigged where required.

**Honest limit.** This pipeline gets Sailor to consistent, stylized games at scale. Photoreal, hand-polished AAA environments need content volume that no pipeline here replaces; how far generation gets is measured in section 12, not assumed.

## How Claude builds a game

Claude works through a small set of tools against the engine's command-line interface, and every step that does not need a model (validation, simulation, bot play, bundling) runs for free and deterministically.

**What exists today and must keep working** (`engine/src/claude.js`, `pipeline.js`, `AGENTS.md`)

- Every Claude response is metered at one choke point; a call starts only if the wallet covers its worst-case price; out-of-credit builds pause with a checkpoint and resume later.
- A checkpoint is saved before every call; heartbeat leases and source-hash approval stop two workers paying for the same step; a build that has passed any playtest never ends as "failed."
- The worker deploys to Railway from `/engine`. The deployed `start-build` function that feeds it is not in the repository, which `NATIVE_ENGINE_MIGRATION.md` lists as a cutover blocker.

**Tools Claude gets** (replacing `submit_project` and `read_files`)

| Tool | What it does | Costs a model call? |
| --- | --- | --- |
| `read_index` | File tree with sizes, hashes and one-line summaries | No |
| `read_files` | Open selected files | No |
| `patch_project` | Atomic patch operations (section 4), validated before applying | No |
| `write_file`, `edit_file` | Scripts and large data files | No |
| `read_kit_docs` | Reference for one kit, loaded only when needed | No |
| `search_assets`, `request_asset` | Find library assets; ask the foundry for a new one | Asset cost only |
| `check` | Schema, scripts, asset and budget validation | No |
| `playtest` | A bot runs a scenario headless; returns verdict, metrics and replay | No |
| `screenshot` | Render a chosen tick and camera | No |
| `profile` | Frame cost per system | No |

**The loop**

1. **Brief.** Claude restates the description as a design: genre, kits, win and lose conditions, content list.
2. **Scaffold.** Start from the closest kit example project; this removes most of the first-draft error.
3. **Build rounds.** Patch, then `check` (instant), then `playtest` (deterministic bot run with a verdict), then `screenshot` for an art-direction review, then fix what failed. A round that fails only on a script error costs no extra review.
4. **Finish.** Existing rule kept: after any playable result the build ships the best version with remaining issues listed, never as a failure.

**Where it runs.** Headless simulation and bot play need no GPU, so they run on ordinary worker CPUs. Screenshots use software Vulkan (the repo's `shot.sh` already does this) or a GPU worker when one exists. A browser smoke test through the existing Playwright setup loads the real web runtime and compares its replay hash with the native result, so what players get is what the judge tested.

**Engine command-line contract** for the worker: `sailor-cli check`, `judge`, `screenshot`, `bundle`. Each prints JSON, uses stable exit codes and is deterministic.

**Publish.** The bundle is the project folder plus packed assets, content-hashed. The shared runtime is stored once. Preview uses the existing owner-signed URLs. Publishing is fail-closed, as it is today: it reuses the tested bundle and never rebuilds.

**Editing after publish.** A change request becomes patch operations applied to a preview with hot reload, so a creator sees the change without a rebuild. Publishing the change reruns the judge.

**Gate (from the migration doc).** On staging with a test creator: prompt, then build, then private preview, then kill the worker mid-build and resume it, then publish, then open on a phone. Credits, ownership checks and checkpoints must behave exactly as they do on the legacy path.

## Judge and QA

The judge is how Sailor knows a game works without a person playing it. It runs in seven layers, the same ones in CI and inside every build, with thresholds that live in the repo and are never loosened to make a build pass.

**What exists today.** `bot_qa.rs` (113 lines) plays the one demo and checks its invariants every step. `engine/src/qa.js` and `godot-qa.js` boot a game in Chromium with a hard time limit per step and send screenshots to an art-director review. The character work already uses fixed numeric gates (SG-001 to SG-006) and a rule against relaxing them. A CI workflow, `sailor-engine-rust.yml`, exists.

| Layer | Checks | Runs on |
| --- | --- | --- |
| 0. Static | Schema, scripts, asset provenance, size and triangle budgets | CPU, instant |
| 1. Determinism | Replay twice gives the same state hash; native and web builds give the same hash | CPU |
| 2. Kit scenarios | The numeric tests in section 8, one set per kit | CPU, some need a render |
| 3. Game playtests | Bots play the actual game (below) | CPU |
| 4. Visual | Reference-image comparison, Style DNA match, screenshots at five aspect ratios, art-director review | Software Vulkan or GPU |
| 5. Performance | Simulation cost per system in CI; frame times and GPU timestamps on real devices | CI plus a device service |
| 6. Feel | Input-to-response delay in ticks, control consistency, camera stability, audio loudness, UI readability | CPU |

**Layer 3 bots**

- A *goal bot* tries to complete each objective using the game's own navigation.
- An *explorer bot* walks the reachable space and reports unreachable goals, places where the player falls out of the world and invalid numbers.
- A *fuzz bot* sends random and held inputs to find crashes and stuck states.
- Claude's own `playtests/*.json` scenarios, written with the game.
- A *softlock check*: no progress for a set number of ticks while the game is not paused counts as a failure.

**What the judge cannot measure.** Whether a game is fun. Proxies catch broken, not boring: both win and lose must be reachable, a competent bot's win rate must sit inside a set band (not near 0% or 100%), and the reward and difficulty curves must change over time. Real fun is only learned from players, through the existing PostHog telemetry after launch.

**Breadth test (the proof of generality).** Ten games across genres, each built from a one-sentence description by the real build loop. Five are visible and used during development; five are hidden, kept outside the repo, and swapped for new ones regularly so nothing can be tuned to them. A scoreboard records, per genre and per build date, the pass rate, cost in credits and rounds needed. The engine is called general only when the hidden games pass.

**Rules**

- Thresholds are committed with the code; a change needs a written reason in the same commit.
- Every report records the commit hash and whether the GPU was real or software, as `verify_hardware` already does.
- Real-phone speed needs a device service (Firebase Test Lab or BrowserStack; neither is checked yet), so layer 5 on phones stays "unverified" until one is connected.

## Online play

Online comes in three sizes, and the engine's deterministic, headless design makes all three possible with the same code.

**Today.** There is no netcode. `sailor-platform/README.md` lists rollback netcode as "not started" and the hosted services it names (Nakama, Edgegap, LiveKit, CockroachDB, Upstash) as not built because they need accounts. The football `lobby.gd` is a menu for kick-off and career mode, not networking.

| Size | How it works | Needs | Fits |
| --- | --- | --- | --- |
| Local | Several players on one device, split-screen where needed | The one-player limit removed (section 3); the render graph draws several views | Party games, sports |
| Small online (2 to 8) | Rollback: clients exchange only inputs, run the same deterministic sim and rewind when a late input arrives | Snapshot and restore of state, rollback-safe scripts, a relay or peer connection | Rocket League, fighting, racing, sports |
| Large online (up to about 100) | An authoritative server runs the same engine without graphics; clients predict and correct; each player only receives nearby entities | Headless server fleet, interest management, delta snapshots, lag compensation for shooting | Fortnite, Far Cry co-op, open worlds |

**Rules that make this work**

- Scripts keep state in components, so a snapshot captures everything (section 5).
- The engine never reads the clock or uses unseeded randomness in the simulation.
- The `replicated`, `owner` and `interest` components mark what is sent to whom.
- A server is the same engine binary with rendering switched off, so there is no separate server codebase to keep in step.

**Browser transport.** Browsers cannot send raw UDP. Real-time games need WebRTC data channels or WebTransport; WebSocket works but suits slower games. I know of Rust libraries for rollback and for WebRTC peer connections, but I have not checked them against this engine's versions.

**Services around the match:** lobbies, parties, matchmaking, presence, leaderboards, cloud saves and voice. The blueprint already names hosted products for these. Each needs an account, so they are owner items.

**Safety.** Chat and voice are off by default, following the existing age-gate in `sailor_safety`, with report and block tools. A school mode disables open communication entirely.

**Cost.** Peer and relay play is cheap. A dedicated server fleet costs per player-hour. Who pays (the creator, through credits, or Sailor) is a product decision I have not made; the assumption in this spec is that small matches are free and large servers are metered like credits.

**Gates**

- Two clients stay hash-identical for 10,000 ticks with 150 ms of simulated latency and packet loss.
- 100 scripted bots run on one server within the tick budget.
- A real browser pair connects through WebRTC.
- A cost-per-player-hour measurement exists before any large-online feature is offered to creators.

**Order.** After the single-player kits, local play first, then small rollback, then large servers last. Fortnite-scale play is an infrastructure and operations problem as much as a code problem.

## Migration off Godot

Godot is removed in stages, and every stage can be undone until the last one. The rules come from `AGENTS.md` and `NATIVE_ENGINE_MIGRATION.md`: never rewrite published Git history, never break a published or private game, and never mix an in-flight paid build onto the wrong worker.

**Legacy surface to freeze** (no new features, only security and bug fixes)

- Game delivery: `src/lib/godot-shell.ts`, `serve-game.server.ts`, the `/gx/` routes, the `godot.json` bundle path.
- Worker: `engine/src/godot*.js`, `project/compile-godot.js`, `project/compile-studio.js`, `library/godot/runtime/*`, `library/shared/*` (Studio) and the legacy genre files in `engine/src/genres`.
- Football's 2,400 lines of GDScript, kept running until the ball-sports kit passes parity.

**Stages**

1. **Inventory.** List every file, route and database field that mentions Godot or Studio, and mark each existing game with its engine. Nothing changes.
2. **Converter and parity harness.** The v1 to v2 converter (section 4), plus a harness that runs the old and new version of the same game and compares behaviour traces and screenshots.
3. **Shadow mode.** New builds on the new engine for internal and test accounts only, behind a per-account flag. Legacy stays the default for everyone else.
4. **New default.** New games use the new engine once the breadth test (section 12) passes a threshold written down and committed before the test is run.
5. **Existing games.** Creators are offered an upgrade with a preview and can keep the old version. Nothing converts automatically until its parity check passes.
6. **Stop new Godot generation.** The old worker path only finishes in-flight builds and replays old checkpoints.
7. **Removal.** A separate, reviewed change deletes legacy code after every gate below is evidenced.

**How both runtimes coexist.** A game's bundle path names its runtime: `godot.json` today, a new `sailor.json` for the new engine, as the existing Godot shell already works. Each build row records which engine it started on, so a paid build resumes on the worker that began it, and the existing source-hash approval keeps mismatched workers out.

**Gates before removal** (from the migration document)

| Gate | Evidence required |
| --- | --- |
| The runtime executes the project format | All reference projects and the converted legacy games load and replay identically |
| Web export and browser playtest | Pass on desktop and mobile browsers; desktop and phone outputs proven separately |
| Native worker deployed | Integrated with the queue, leases, checkpoints, billing and artifact storage |
| Private preview and publishing | Authenticated end-to-end run on staging |
| Every published and private Godot game accounted for | A compatibility plan per game and per URL |
| In-flight paid builds | Finish or resume on the right worker; none are re-run or double-charged |
| Rollback | Tested without rewriting Git history or changing production data |
| Only then | Disable new Godot generation, then delete the legacy runtime in a separate reviewed change |

**Blocker to clear first.** The deployed `start-build` source is not in the repository. Recovering it, and the deployment that feeds the worker, comes before any worker work (stage 3).

## Roadmap: phases, gates and first tasks by file

Order is by leverage: nothing else can be built until the engine is a library with a data contract, so that comes first. Each phase ends at a gate that must pass before the next phase counts as done. Durations are not given because none are measured yet; each phase gets sized after its first spike.

**Phase 0: Spikes (unverified items first)**

- Native vs WASM determinism: run the `sailor_core` 10,000-tick hash on both targets.
- Script bake-off: Luau, a pure-Rust Lua port and Rhai, each running the same 30-line gameplay script on native and WASM.
- wgpu 24 to current upgrade on a branch, with the character stack and renderer still compiling.
- Browser audio output and WebGPU coverage check.
- Gate: written results for each spike, and the scripting language chosen.

**Phase 1: Engine as a library**

- Split `engine-core` into `sailor-engine` (lib), `sailor-player` and `sailor-cli`. Start by moving `sim.rs`, `scene.rs`, `ecs.rs` and `renderer.rs` under `src/lib.rs`, leaving `main.rs` (424 lines) as a thin binary.
- Replace `ecs.rs` (112 lines, six fixed storages) with the component registry and the phase-ordered scheduler.
- Move collisions into the single Rapier world from `sailor_core`; delete the own AABB and sphere code.
- Gate: the existing demo runs unchanged on the new core, and the replay hash matches across two runs.

**Phase 2: Project v2 and scripting**

- Project loader, patch ops, schema generated from the registry, and the deterministic v1 to v2 converter.
- Script host with the chosen language, sandbox limits and the deterministic math library.
- Gate: a converted v1 project loads, plays and reproduces its replay.

**Phase 3: Runtime on every device**

- Web build of the player, input beyond the keyboard (touch, pad, mouse), real audio output, storage, content-hashed delivery.
- Gate: one project plays on desktop and phone browsers from a link.

**Phase 4: Render graph**

- Render graph, persistent GPU scene, cascaded shadows, culling and LOD, capability matching.
- Gate: the judge's visual and performance layers pass on the reference scenes.

**Phase 5: First kits (leverage order)**

- Character movement, camera, UI, animation, audio, saves; then combat, AI and navigation, vehicles, world and streaming.
- Each kit ships with schema, systems, script API, an example project, a judge scenario and a budget.
- Gate per kit: its judge scenario and the kit's example project pass.

**Phase 6: Claude on the new loop**

- Build tools, patch loop, judge layers 1 to 7, and the 10-game breadth test with the scoreboard.
- Gate: at least 8 of 10 test games pass, including the 5 hidden prompts.

**Phase 7: Remaining kits, football parity and cutover**

- Ball sports (football parity), building and destruction, items and economy, quests and dialogue, cinematics, turn-based and puzzle, 2D, store hooks, online last.
- Migration stages 4 to 7 from section 14, with the 8 gates.
- Gate: legacy surface frozen, then retired only after every migration gate passes and published games are verified.

**Parallel tracks**

- Water (WP1 to WP12 in the water plan) runs beside Phases 4 and 5 on the same renderer.
- Recovering the `start-build` source starts now and does not depend on any phase.

**First ten tasks, by file**

1. `sailor-engine/engine-core/Cargo.toml`: add the lib target and the WASM target check.
2. `sailor-platform/sailor_core`: add the native vs WASM hash test.
3. `src/ecs.rs`: replace with the registry (new `registry.rs`).
4. `src/sim.rs`: split the monolith into phase systems; move player, stamina and health to components.
5. `src/scene.rs`: load scenes from project files instead of a hardcoded scene.
6. `src/main.rs`: reduce to a binary that calls the library.
7. New `project/` module: loader, patch ops, converter.
8. New `script/` module: host, limits, API bindings.
9. `src/renderer.rs`: start the render graph without changing output.
10. New `sailor-cli`: `check`, `play --headless`, `hash` and `screenshot` for the judge.

## Risks, unverified items and owner-only items

The biggest risk is size: each kit is a large build, and the engine, worker and migration all move at once. Everything below is either unverified, a risk or something only you can unblock.

**Unverified (spikes come first, in this order)**

1. Rapier gives identical results on native and WASM builds (section 3).
2. A script language that runs identically on native and web (section 5 bake-off).
3. The wgpu and winit upgrade does not break the character and renderer code.
4. WebGPU availability and speed per browser and operating system; what the WebGL 2 fallback can and cannot do.
5. A real audio output path in the browser.
6. WebRTC and rollback libraries work with this engine's versions.
7. Claude writes correct scripts and patches for the 30 fixed mechanic prompts.
8. Football parity: the ball-sports kit matches the current 2,400-line match engine.
9. Cost in credits per finished game on the new loop, against the legacy loop.
10. Whether the missing `start-build` source can be recovered at all.

**Risks**

- **Two engines at once.** During the change, every fix may need to land twice. Mitigation: legacy is frozen, so only security and bug fixes land there.
- **Scope.** The kit list is long. Mitigation: kits ship in leverage order and each one is useful alone.
- **Quality ceiling.** Engine breadth does not give AAA content. Section 10 and the breadth test measure how far generation gets, and the claim stays at "expressible and tested."
- **Live creators.** Breaking a published game costs trust. Mitigation: the staged migration and per-game parity checks.
- **Safety and licences.** Generated content for children, AI-asset licences and kid-safe online play need review before school or open-chat features launch. Console programs add NDA-bound work.
- **Branches not on `main`.** The judge and sprint work from earlier branches (`claude/sprints-004-007`, `claude/f3-completion`, PR #2) were not in the clone I read. They need a merge decision before anything is built on top.

**Only you can unblock**

- Recover the deployed `start-build` function source and its deployment details.
- GPU worker access for baking and screenshots, and rotating the exposed Modal token.
- A real-device test service (Firebase Test Lab or BrowserStack).
- Merge or close the open branches and PR #2; rotate the keys in the committed `.env` and remove it.
- Accounts for dedicated game servers, matchmaking and voice (online play).
- Apple developer and macOS build access for native iOS; console programs for PlayStation, Xbox and Nintendo.
- The still-open items already in the roadmap: Cloudflare zone for game addresses, the Stripe publishable key, Railway redeploy of the latest worker.
