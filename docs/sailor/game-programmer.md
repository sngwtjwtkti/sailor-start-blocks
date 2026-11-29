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
