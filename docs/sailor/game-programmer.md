# Sailor AI game programmer: what exists

Plan: the "Sailor: the AI Game Programmer" doc. Built and tested so far (engine-core):
- `script.rs` sandboxed Luau host (mlua, vendored). Command-queue API, instruction budget, seeded rand. API in `sailor-engine/harness/API.md`.
- `replay.rs` + `bot_qa::run_recorded` input recording, JSON round trip, bit-exact replay via world fingerprint.
- `feel.rs` coyote time, input buffer, hitstop, trauma shake, squash/stretch, footstep variation. Wired into `Sim`.
- `telemetry.rs` channel-tagged event log; rule: every primary action reaches 2+ channels.
- `sailor-engine/harness/` feature list, progress file, coder and evaluator prompts, `run_checks.sh`, demo game script.

Not built: cloud per-game workspace, frame/audio capture and judge, iOS/Android cross-compile of the Luau build (unverified), genre kits, wgpu look layer.
Camera shake: `Sim::shake_offset()` exists but the renderer does not apply it yet.

## Engine systems added (all in engine-core, each with tests; pure logic, not yet wired to the renderer or the phone build)
1. `gas.rs` ability system (tags, attribute modifier stacks, cost/cooldown/denial reasons, cues), `behavior.rs` behavior trees, `nav.rs` grid A* with smoothing and crowd separation
2. `world.rs` scene graph, RON text world format, spatial grid
3. `animctl.rs` clips, 1D blend trees, state machine crossfades, root motion
4. `content.rs` content-addressed pack with tamper check, streaming queue
5. `camrig.rs` third-person with wall collision, first-person, spline, frame-rate-independent smoothing
6. `ui_kit.rs` layout, d-pad focus, hit testing, localization
7. `save.rs` versioned saves, migrations, atomic write
8. `mixer.rs` buses, ducking, attenuation, panning, music layers
9. `fx.rs` particles, decals, lights, post presets
10. `lod.rs` frustum culling, LOD hysteresis, cascade splits, quality governor
11. `input.rs` keyboard, gamepad, touch stick and buttons, rebinding

Known gaps: none of these draw or play anything yet (renderer, audio output and animation skinning are not connected); no active ragdoll, no GPU particles, no navmesh from arbitrary geometry (grid only), no multiplayer.

## Added in the judge-and-remaining-systems pass

- `platformer.rs` + `judge.rs`: one small platformer; bots at many timing offsets play it, every run is recorded and replayed, and `--judge platformer` prints a JSON verdict (fairness, completion, pacing, replay determinism, invariants, layered feedback, forgiveness window, failability). Measured here: perfect run 4.7 s, timing window about 1.9 m (-1.0 m early to +0.9 m late).
- Cloud runner: `sailor-engine/runner/` (Dockerfile, run.sh) and `.github/workflows/sailor-judge.yml` (runs the tests and the judge on pull requests, uploads verdict and replays). The Dockerfile is unbuilt; nothing is deployed to a paid cloud.
- `netcode.rs`: rollback netcode core with prediction, resimulation, redundant input sends and desync checksums; tested with simulated latency and 25% packet loss. No sockets yet.
- `ragdoll.rs`: PD joint motors with strength dial and limits; not yet coupled to Rapier bodies.
- `nav_geo.rs`: bakes a walkable grid from arbitrary triangles (slope, headroom, step height, cliffs, agent radius); one floor layer per bake.
- `fx_gpu.rs` + `fx_particles.wgsl`: GPU particle shader, validated by naga and matched to a CPU reference; never run on a GPU.
- Wiring done: camera shake from the sim reaches the windowed camera. Not done: frustum culling, UI, mixer-from-telemetry, animation controller to skinning, iOS/Android builds (no NDK/Xcode here).
