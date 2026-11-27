# Rust Worker — Phase 1 Character Forge Boundary

Date: 2026-11-27

## Implemented in this phase

- A CLI entrypoint runs the existing Phase 2 forge, Phase 3 retopology, Phase 4 articulation, Phase 5 control-rig compiler, and Phase 6 procedural motion synthesis/baking.
- The CLI serializes a versioned canonical character artifact: graph, quad cage/detail, articulated geometry, rig program, baked motion and glTF/USD/Blender exports.
- It runs graph validation, geometry validation, rig validation and cross-validation before writing the artifact.
- A separate Axum service exposes authenticated `POST /v1/characters/forge` and `GET /health`.
- The service applies a 24 KiB request-size ceiling, prompt/cell/action validation, strict unknown-field rejection, constant-time secret comparison, concurrency, process-timeout and artifact-size limits.
- A multi-stage container builds the Rust engine and service together.
- GitHub Actions compiles/tests both Rust crates when engine files change.

## Not yet integrated

- No Supabase queue polling or character-job RPC invocation; the Phase 2 migration source is committed but not applied.
- No worker heartbeat registration in `engine_workers`.
- No engine release-hash approval / source-release update.
- No Storage upload or durable asset record.
- No credit hold, usage metering, compute billing or release accounting.
- No creator UI call to this endpoint.
- No full game scene/runtime compiler, web export, playable game bundle or publication flow.
- No JCA, ARDY or GenRA weights/inference runtime.

The live Sailor `start-build` Edge Function still inserts a normal `builds` row and wakes `WORKER_URL/build`. The production claim RPC requires an `engine_workers` row with a fresh heartbeat and an exact match to `engine_release_policy.expected_release`. Do not switch this game-build flow to the character endpoint.

## Acceptance gates

1. Rust CLI output parses as `sailor.character-bundle/v1`.
2. All four canonical validation layers pass.
3. Worker rejects missing/wrong secret, malformed/oversized prompts, unsupported cells, capacity exhaustion, engine failure, timeout and invalid artifact.
4. CI passes for engine-core and engine-worker.
5. A staging asset-job design is approved before any Supabase schema or Edge Function mutation.

## Next phase

Build a durable, owner-scoped character asset job contract using the existing Supabase service-only conventions, Storage bucket and billing primitives. It must have idempotency, lease/heartbeat, cancellation, artifact checksums, retry semantics and a no-charge failure path. Only after that should the creator UI invoke it. Game builds remain on their existing contract until Rust can generate, QA, package and publish a complete playable game.
