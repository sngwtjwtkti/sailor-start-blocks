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

- The worker now includes an opt-in Supabase character-asset queue consumer. It registers its worker/release heartbeat, claims jobs through the isolated RPC, renews leases every 30 seconds, observes cancellation/lease loss, validates the bundle, hashes it, uploads to the private bucket and invokes completion/failure RPCs.
- Queue mode is default-off and requires explicit server-side Supabase URL/key, worker ID, approved release, and operator-supplied measured infrastructure cost rate.
- The migration source remains unapplied; no live credit hold, asset row, pricing, release approval or creator UI path is active.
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

Validate the unapplied migration on an isolated staging Supabase project; run RLS/security advisors and concurrent failure/recovery tests; deploy a staging worker with a dedicated secret and approved test release; then build the separate owner-facing creator UI. Keep production pricing, release approval and game-build routing disabled until that evidence exists. Game builds remain on their existing contract until Rust can generate, QA, package and publish a complete playable game.
