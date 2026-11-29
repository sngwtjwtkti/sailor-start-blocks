# Sailor AI game programmer: what exists

Plan: the "Sailor: the AI Game Programmer" doc. Built and tested so far (engine-core):
- `script.rs` sandboxed Luau host (mlua, vendored). Command-queue API, instruction budget, seeded rand. API in `sailor-engine/harness/API.md`.
- `replay.rs` + `bot_qa::run_recorded` input recording, JSON round trip, bit-exact replay via world fingerprint.
- `feel.rs` coyote time, input buffer, hitstop, trauma shake, squash/stretch, footstep variation. Wired into `Sim`.
- `telemetry.rs` channel-tagged event log; rule: every primary action reaches 2+ channels.
- `sailor-engine/harness/` feature list, progress file, coder and evaluator prompts, `run_checks.sh`, demo game script.

Not built: cloud per-game workspace, frame/audio capture and judge, iOS/Android cross-compile of the Luau build (unverified), genre kits, wgpu look layer.
Camera shake: `Sim::shake_offset()` exists but the renderer does not apply it yet.
