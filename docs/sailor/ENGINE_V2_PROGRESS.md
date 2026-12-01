# Engine v2: what is built, verified and still open

Against `ENGINE_V2_SPEC.md` (Dec 1 2026). Updated as work lands. "Verified" means a passing test or a command whose output was inspected on this branch; software-Vulkan only, no real GPU, no real phone.

## Phase 0 spikes: results
| Spike | Result |
| --- | --- |
| Native vs WASM determinism (Rapier / `sailor_core`) | **Not run.** The build machine has no `wasm32-unknown-unknown` target and cannot install one (no rustup network). Needs a machine or CI job with the target. |
| Script bake-off (Luau / pure-Rust Lua / Rhai) | **Not run.** `mlua` (Luau, vendored) is already a dependency and builds natively; the web side needs a wasm target. Rhai is pinned in the crate index but not built. Language remains undecided; scripts are stored by the v2 format but never executed. |
| wgpu 24 -> current upgrade | **Not attempted** (needs network for new crates and a visual diff run on a real GPU). |
| Browser audio / WebGPU coverage | **Not run** (needs real browsers and devices). |

## Phase 1: engine as a library
- Done and verified: `engine-core` is now a library (`src/lib.rs`) with a thin binary (`src/main.rs`). All 700+ tests moved with the modules and pass.
- Done and verified: `statehash.rs` hashes the whole simulation (every transform and velocity bit-exact, vitals, rule-layer snapshot). A 10,000-tick scripted replay gives identical hashes at all 20 checkpoints on two runs for each sample game; a one-ulp change flips the hash.
- **Not done:** `sailor-player` / `sailor-cli` as separate crates (the CLI is still flags on the one binary), the phase-ordered scheduler, Rapier in the game sim (the box/sphere solver in `sim.rs` is still there), per-entity health/stamina (still one player), named entities with hierarchy at runtime.

## Phase 2: Project v2
- Done and verified (`registry.rs`, `project2.rs`): the 58-component registry in the spec's nine groups with per-component hashed / replicated / implemented flags, and a JSON schema generated from it. Only a subset has fields and a running system; the rest are marked `implemented: false` and the checker says so.
- Done and verified: the folder format, file index with hashes and summaries, `check` (paths, JSON, size limit, entities, prefabs, parents, cycles, component and field types, then the runtime's own validator), atomic patch operations (`write_file`, `edit_file`, `delete_file`, `add_asset`, `add_entity`, `set_component`, `remove_component`, `move_entity`, `delete_entity`) returning hash and diff, and a lossless converter from the single-file contract. Converted games replay hash-identically to the originals.
- CLI: `--check-project`, `--index-project`, `--patch-project [--dry-run]`, `--convert-game`, `--hash-project`, `--judge-project`, `--component-schema` (JSON out; exit 0 ok, 1 wrong, 2 usage/IO).
- **Not done:** the converter from legacy `GameProject v1` (the Godot-era format; its schema is in `engine/src/project/schema.js`, not this contract), scripts executing, more than one scene running, multiple players, `screenshot` / `bundle` subcommands in the new contract.

## Carried over from earlier work on this branch
Rules engine, hot reload, safety audit and action budget, progress saves and cloud sync, whole-game judge, real text, widgets, native 2D genres. See `sailor-engine/engine-core/SAILOR_PROJECT_CONTRACT.md`.

## Everything else in the spec
Phases 3 to 7 are not started: web/phone/desktop shells, real audio output, touch/gamepad wiring, render graph, GPU scene, cascaded shadows, kits (vehicles, combat, AI/nav, world streaming, ball sports, building, quests, online ...), the Claude build-loop tools, breadth test, and the Godot migration stages. The owner-only items in the spec are unchanged.

## Claude build tools and breadth check (Dec 1, later)
- `tools.rs` + `--tools <project dir>`: one JSON request per stdin line, one answer per stdout line. Tools: `list_kits` (honest status per capability), `read_kit_docs`, `read_index`, `read_files`, `check`, `patch_project`, `write_file`, `edit_file`, `playtest` (judge verdict + replay hash), `screenshot` (renders the real engine; software Vulkan here), `profile` (simulation ms per tick), and `search_assets`/`request_asset` which truthfully report that no asset library is connected. Verified by test and by running the server on a converted game.
- Breadth (visible half only): five games authored from one-sentence descriptions in `breadth/visible/` all pass the whole-game judge. They were written by Claude in a session, not by the production build loop, and there is no hidden set yet, so this is not the spec's breadth test. All five are arena games inside the one rules kit: that is the engine's real range today. Judge warnings that remain are real (e.g. boss fight is still beaten by random play).
- Seen in a screenshot, not fixed: the player model looks translucent against the grass in the default view.

## Worker bridge (feature-flagged)
- Recovered the deployed `start-build` (v12) into `supabase/functions/start-build/index.ts`. It only inserts the message and build rows (limits, ownership, daily cap) and pings the worker's `/build`; it never chooses an engine. The worker (`engine/src/server.js` → `pipeline.js`) decides, so the engine switch lives in the worker, not the edge function.
- `engine/src/native/` (`toolhost.js`, `tools.js`, `agent.js`, `index.js`): spawns `engine-core --tools <dir>`, lets Claude (`claude.converse`, so metering/checkpoints still apply) use the tools until a playtest passes. Enabled only with `SAILOR_NATIVE_ENGINE=1` and `SAILOR_NATIVE_BIN`. Nothing in `pipeline.js` calls it; defaults are unchanged.
- Tested (`test/native-bridge.test.js`) against the real binary with a scripted Claude. NOT tested: real Claude calls, credit metering/checkpoint resume around it, staging end to end.
- Still blocking cutover: no browser/phone player, so a native build cannot be published or previewed; the worker image has no Rust binary; the pipeline integration (versions, preview, resume) is not written.

## Kit: character movement and camera
Added `air_jumps`, `dash` and five camera modes (project fields, event `dash`, X key, tests for reach/cooldown/validation/camera framing, example `ledge_hopper.json` judged 91/100). Off by default, so existing games are unchanged. Not done: crouch/slide/climb/swim/glide, gamepad/touch dash binding, bot support for abilities, a visible player model (still looks translucent). Combat (weapons/ammo), vehicles-from-data and world kits are NOT started.

## Animation: data-driven clips, state machines, glTF mocap retarget
- `src/gltfanim.rs`: reads .glb / embedded .gltf skeleton + clips, samples at 30 fps, retargets by model-space rotation deltas onto the 15 body bones (hips, chest, head, arms, legs), scales hip travel to our 0.94 m hips. Bone names from Mixamo, Unreal, VRM/Unity, Blender are recognised. Ignored: scale/morph channels, cubic-spline tangents, finger/twist/clavicle bones. Tested on a synthetic Mixamo-style file (cm units, scaled Armature); NOT tested on real studio files.
- `src/animdata.rs`: project `animation` block (clips: procedural / keyframes as data / glTF; blend trees; state machine; vars; triggers; rule action `animate`). Every mistake is reported with the exact field. Drives the player's rig through `Rig::driven`; face, look-at, hair, overlay layers still run on top. Replay hashes are unchanged for games without the block.
- Folder format: `data/animation.json` + `data/animsrc/<key>.b64` (binary glTF as base64, up to 9 MB). Safety screens embedded files as binary (must be real glTF; bone/clip names text-screened).
- Kit list `animation` is now "works" with limits stated in `kitdocs/animation.md`.
- Not done: root motion, foot-slide correction (playback not synced to movement speed), additive/masked layers from data, NPC/enemy animation (only the player rig), facial clips, retargeting to non-humanoids, real GPU / real mocap validation, a visible fix for the translucent-looking player (still present in captures).
