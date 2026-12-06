# Sailor Engine: where it stands vs where it is destined to be (6 Dec 2026)

Sources: repo (`sailor-engine/`, `docs/sailor/*`, `roadmap.md`), and past chats (Sailor, Sailor engine build, AAA environment and scene design, Creative projects). Counts come from the repo today. I did NOT run the build or tests in this audit; "verified" below means what the repo docs say a past session verified, almost always on software Vulkan (lavapipe), never a real GPU or phone.

## 1. The destination (what you and I defined across chats)

1. A person types a sentence; Sailor Horizon (the model) writes a game on the private Rust engine; the game plays correctly and looks and feels like a studio made it. Every time, any genre.
2. One engine, every platform: web, Android, iOS, PC, console. Ships as a link and as store apps.
3. Engine private; reached through the Horizon API and MCP. Godot and the Node worker retired only after the 8 cutover gates pass.
4. Quality is a measured test, not a feeling: blind-test preference vs real store/AAA clips (goal 40% store tier, 45% AAA slices).
5. Reference games the engine must express: GTA-style, Horizon-style, Fortnite-style, FIFA-style, Rocket League-style, Far Cry-style, Astro Bot-style, plus runner, match-3, quiz, idle, football.
6. Honest tiers: store-quality casual/stylized 3D in 12-18 months; AAA-feeling vertical slices about 30 months and $8-20M, odds I gave at 25-35%.

## 2. Size today

224 Rust files, about 39,000 lines, 793 `#[test]` functions, 235 commits touching `sailor-engine/`. Stack: wgpu 24, winit 0.30, Rapier 0.36.1 (`fem`), mlua/Luau, naga, glam, gltf. Last engine commit: 6 Dec 2026 (shape recipes, emissive lights, neon-street and Antarctica proof scenes).

## 3. Scoreboard by area

Legend: DONE = built and tested in code. PARTIAL = exists but a named piece is missing. NONE = not in repo.

### Engine core
- Library split + state-hash replays: DONE (10,000-tick replay identical on two native runs).
- Component registry (58 components): PARTIAL. Only a subset has fields and a running system; the rest are flagged `implemented: false`.
- Phase-ordered scheduler: NONE. `ecs.rs` still has fixed storages.
- Rapier in the game sim: PARTIAL. Rapier drives ragdoll only; `sim.rs` still uses its own box/sphere solver.
- Named entities with hierarchy at runtime: NONE.
- Multiple players, per-entity health/stamina: NONE (one player).
- More than one scene running: NONE.
- Scripts executing (Luau): NOT PROVEN. Dec 1 progress doc says never executed; `harness/README.md` says a Luau host is tested. These two disagree and need one reconciling test.
- Separate `sailor-player` / `sailor-cli` crates: NONE (one binary with flags).
- Native vs WASM determinism spike: NOT RUN. Only a CI job exists (`sailor-wasm-spike.yml`, `cargo check --lib`), no hash comparison.

### Runtime on devices
- Web player (canvas, asset streaming, content-hashed delivery): NONE. This blocks everything user-facing.
- Real audio output: NONE. Only `NullSink` and a WAV `CaptureSink`; no `cpal` or any device sink in `Cargo.toml`.
- Touch / gamepad: code exists (`input.rs`: VirtualStick, TouchButton, PadAxis, rebinding). Zero device evidence.
- Storage interface (files vs browser): NONE.
- Pause on tab/app hidden, lifecycle: NONE.
- Android packaging of a Rust game: NONE (existing TWA wrapper is for the web runtime that does not exist yet).
- iOS: NONE (needs macOS runner, signing: owner item).
- Console: NONE (needs console programs: owner item, NDA).
- Browser WebGPU / WebGL2 fallback coverage: NOT MEASURED.
- Real GPU verification: NONE. All captures are llvmpipe; `--require-hardware` exists and has never passed on this project's evidence.

### Rendering
- Done and tested: cascaded sun shadows (3), TAA, SSR, SSAO, GI probe grid (L1 SH), GPU compute grass, GPU particles, culling + LOD, render-scale + upscaler, DOF/motion blur/bloom/auto-exposure/grade (blur opt-in), time of day, atmosphere, water (waves, wakes, buoyancy), terrain splat, 3-tier quality.
- Render graph with swappable passes: NONE (no `RenderGraph` anywhere).
- Persistent GPU scene / handle-based meshes: NONE (meshes are fixed numeric ids; all 16 vertex attribute locations used).
- Clustered lights: NONE (hard cap `MAX_LIGHTS` = 8, no spot/point shadows).
- Volumetric fog/clouds, god rays, reflection probes, real bounce GI: NONE (only probe-grid + screen-space bounce).
- Occlusion culling, impostors, indirect draws: NONE.
- Golden-image tests per pass: NONE.
- Seen and not fixed: player model looks translucent against grass in default view (Dec 1 note, still in captures then).
- wgpu 24 to current upgrade: NOT ATTEMPTED (water plan needs newer features).

### Characters (the biggest quality gap)
- Done: SDF head generator, eyes with depth, strand hair (~3,600 fibres), skin diffusion LUT, 52 ARKit-style face channels, dentition, skeleton + dual-quaternion skinning, 13 riggable parts, IK/FABRIK, ragdoll, motion matching module, glTF mocap retarget (tested only on a synthetic Mixamo-style file).
- Your own repo says it plainly (`CHARACTER-FOUNDATIONS.md`): "not AAA yet". Skin waxy, eyelids/jaw poorly shaped, hair bundles coarse, headband floats, "realistic" preset is not photoreal, wink has an unnatural fold.
- Phase 3 retopology gates: 74/88. Joint loops 0-5 per character, eye/mouth rings 0/3, irregular vertices 11-13% vs 12% target.
- SG-003 fold rate 3.14-3.48% vs 2% target; shoulder ranges too wide; jaw opening does not expose a proper cavity.
- SG-004: toes missing; joint limits not enforced inside IK solve; Blender/USD/glTF exports never opened in the real apps.
- SG-005: learned motion priors are placeholders; transitions do not re-plant feet; obstacle steering is not a navmesh.
- Two parallel character systems (real-time renderer's `CharacterParams` vs canonical Phase 2-6 pipeline) with no unified path.
- Non-human anatomy: the identity space is human-focused; no creature/body-plan graph. Seeded diverse humans do not prove "any character".
- Facial animation from data, root motion, foot-slide correction, NPC/enemy animation (only the player rig animates from data): NONE.
- Clothing: custom 82-line PBD `cloth.rs` plus procedural `wardrobe.rs`. No pattern solver, no production sim. Replacement plan: `docs/sailor/CLOTHES-STACK.md` (GarmentCode + Jolt).

### Gameplay kits (spec lists 20; this is the scoreboard)
| Kit | State |
|---|---|
| Character movement | PARTIAL: air jumps, dash, 5 camera modes. Missing: crouch, slide, climb, swim, glide, gamepad/touch dash binding, bot support for abilities |
| Camera | PARTIAL: data-driven presets, axis lock, ortho, wall pull-in. No lock-on, broadcast, cutscene paths |
| Vehicles | PARTIAL: `vehicle.rs` raycast suspension, tyres, gearbox. NOT from data; no boats/aircraft/bikes in project format |
| Combat | NONE (no weapon, ammo, melee, hitbox, status-effect code) |
| AI and navigation | PARTIAL: behavior trees, `nav.rs` grid pathfinding. Missing: navmesh from arbitrary geometry, crowds, squads, boss patterns |
| Ball sports | NONE in Rust. Football is still ~2,400 lines of GDScript in the Godot path |
| World and streaming | PARTIAL: terrain LOD, vegetation, chunk streamer, environment director. No roads/splines, cities, interiors, ecological scatter rules |
| Water | PARTIAL: waves, wakes, flow, flood, buoyancy. Water plan WP1-WP12 not complete |
| Building and destruction | PARTIAL: Voronoi fracture. No piece snapping, structural rules, fire spread |
| Items, economy, progression | PARTIAL: ledger-verified economy. No inventory, crafting, skill trees, loot tables |
| Quests and dialogue | NONE |
| UI | PARTIAL: text, widgets, HUD, localization contracts. Not checked at 5 aspect ratios on devices |
| Audio | PARTIAL: synthesized cues + mixer. No spatial occlusion, music states, footsteps, ducking, device output |
| Animation | PARTIAL (see characters) |
| Online | PARTIAL: rollback (`netcode.rs`), relay, matchmaking code. Never run between two real clients under real latency; no server hosting; no anti-cheat proof |
| Cinematics / photo mode | NONE |
| Turn-based and puzzle (match-3, quiz, idle) | NONE in Rust (legacy runner, match-3, quiz, idle still run on the old path) |
| 2D | PARTIAL: native 2D games exist (`game2d.rs`); not benchmarked |
| Saves and cloud | PARTIAL: versioned saves, cloud sync contract; not tested across project updates on device |
| Store hooks | PARTIAL: economy and receipt verification contracts; real in-app purchase flow in Rust games NONE |

### Content and assets
- Provenance/licence tagging: DONE (`sailor_safety`).
- Library of 72 packs / ~5,300 models: exists, NOT converted to the one engine format (Sailor Asset Package: glTF + KTX2 + LOD + collision + metadata): NONE.
- TRELLIS.2 generation: disabled. Blocked by checkpoint checksums and licence review; worker untested. Modal A100 connectivity itself verified.
- Asset search tool for Claude: reports honestly "no asset library connected".
- Style-coherence recolour/outlier check: NONE.
- Audio generation provider: NOT CHOSEN.
- Procedural worlds: terrain/forest biomes yes (forest floor, trees, ferns, logs, shape recipes). Cities, roads, interiors NONE.
- Clothes: see CLOTHES-STACK.md.

### The AI loop (what actually turns a prompt into a game)
- Claude build tools (`--tools`: check, patch, playtest, screenshot, profile, search/request asset): DONE and tested against a scripted Claude.
- Worker bridge (`engine/src/native/`): DONE behind `SAILOR_NATIVE_ENGINE=1`; tested only with a scripted Claude, never real Claude calls, never credit metering/checkpoint resume around it, never staging end to end.
- Railway worker has no Rust binary in its image: BLOCKER.
- Private preview, publish, resume for native builds: NONE (no browser/phone player to preview with).
- Breadth test: 5 visible games, all arena games in one rules kit, written by Claude in a session, not by the production loop. No hidden set. Spec target is 8 of 10 including 5 hidden prompts.
- Judge: whole-game judge exists. Warnings still real (boss fight beaten by random play). No blind human-pairwise preference model (you need ~3,000 ratings). No art-director VLM judge on real frames.
- Horizon model itself: named, versioned on paper; not trained or wired.
- Legacy v1 (Godot-era GameProject) to v2 converter: NONE.

### Platform and cutover
- Legacy cutover gates met: 0 of 8 (runtime loads contract: partial; web export + browser playtest: no; native worker deployed: no; private preview + publish: no; compatibility plan for every Godot game: no; paid-build routing: no; rollback tested: no).
- Cloud runner for recording/judging (`runner/`, Dockerfile): skeleton; frame/audio capture and judge model not built.
- Device farm (Firebase Test Lab / BrowserStack): not set up.

## 4. The ordered list of what blocks "type a sentence, get a game"

1. Web player: wasm32 build of the library, canvas surface, asset loader, game loop. Gate: one sample game plays in desktop Chrome, mid-range Android Chrome and iPhone Safari with a replay hash matching native. Nothing user-facing exists until this exists.
2. Real audio sink (cpal or Web Audio) and storage interface.
3. Real GPU run: get any physical GPU or cloud GPU runner and pass `--require-hardware` on the reference scenes; first honest performance numbers on a mid Android phone.
4. Rust binary into the worker image + staging end-to-end with real Claude: prompt to build to private preview to publish to resume after kill, with metering and checkpoints intact.
5. Reconcile scripting: run one Luau gameplay script on native and WASM; decide the language.
6. Render graph + persistent GPU scene + clustered lights (spec Phase 4).
7. Characters: pass SG-002/003 gates unchanged (joint and eye/mouth loops, fold rate), unify the two character systems, fix translucency, swap cloth for the clothes stack.
8. Kits in leverage order: finish movement, UI, animation, audio, saves; then combat, navmesh AI, vehicles from data, world/roads/cities; then ball sports (football parity), building, quests, online.
9. Asset pipeline: Sailor Asset Package importer, convert the 5,300 models, activate generation behind the quality gate, style-coherence check.
10. Judge and honesty layer: blind-pair preference model, art-director VLM scoring on real frames, 10-game breadth test with a hidden half.
11. Horizon model integration and versioning.
12. Cutover: the 8 gates, then freeze and retire Godot.

## 5. What is not engine code

- People: AAA quality needs hand-made hero characters and a style bible by 4-6 senior artists, plus licensed mocap. Engine breadth does not replace this. No pipeline closes the last 20% alone.
- Money: GPU runs, real-device testing, servers; 30-month AAA push estimated $8-20M.
- Owner-only: rotate exposed keys and remove committed `.env`, Modal token rotation, Apple developer + macOS runner, console programs, game server/matchmaking/voice accounts, Cloudflare zone for game addresses, Stripe key, Railway redeploy, open branches/PR decisions.

## 6. Where the quality actually is today

- Strong: determinism and replay, safety/provenance, economy ledger, judge plumbing, a lot of render features at the algorithm level, directed environments with an art-director scorer (forest, neon street, Antarctica proof scenes).
- Weak and stated in your own docs: human characters, skin, hair, cloth, motion transitions, translucent player, arena-only breadth, no combat, no real device ever.
- Claim to keep: "expressible and tested", not "AAA".

## 7. Caveats on this audit

Not re-run this turn: cargo build/test, any render. The Dec 1 progress doc is older than the last five days of commits, so a few "NONE" items may have partial code I did not open (notably cinematics via `scenedir.rs`, and ball/combat). Confirm any single item by running the named file's tests before planning around it.
