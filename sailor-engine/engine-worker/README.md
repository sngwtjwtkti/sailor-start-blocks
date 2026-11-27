# Sailor Rust Character Forge Worker

This is the first deployable service boundary around the canonical Rust character pipeline.

## Contract

- `GET /health`: liveness/readiness metadata; does not expose secrets.
- `POST /v1/characters/forge`: authenticated synchronous character generation.
- Authentication: `x-sailor-engine-secret`, at least 32 bytes, configured only on the server.
- Request: `{"prompt":"...","cells":96,"actions":["idle, breathing for 2s"]}`; prompt is 1–4000 characters, cells are 32–128, and up to six actions are accepted.
- Response: versioned `sailor.character-bundle/v1` containing the canonical graph, retopologized quad cage, articulated skin/face data, compiled control rig, baked motion clips, DCC exports (glTF, USD and Blender Python), provenance, counts and content hashes.

The handler enforces a 24 KiB request-size ceiling (sized for a 4,000-character UTF-8 prompt plus bounded actions), strict request validation, concurrency, execution-time and artifact-size limits. The Rust CLI runs Phase 2 forge, Phase 3 retopology, Phase 4 articulation, Phase 5 control-rig compilation and Phase 6 procedural motion synthesis/baking. It refuses to return artifacts that fail graph, geometry, rig or cross-validation.

## Explicit scope boundary

This worker generates **character assets**, not complete playable games. It does not claim to replace the current game build queue, create HTML/WebGPU game runtime bundles, charge credits, write `game_versions`, or publish to player routes. It has no Supabase service-role credentials and no production database access.

The existing creator `start-build` function must not be redirected to this endpoint. A separate asset-job contract and durable storage/ownership flow must be designed before creator integration. The current deployed function still creates game builds and wakes the legacy worker.

## Run

```sh
SAILOR_ENGINE_SECRET="$(openssl rand -hex 32)" cargo run --release --manifest-path sailor-engine/engine-worker/Cargo.toml
```

Set `SAILOR_ENGINE_BIN` to the compiled `engine-core` executable when it is not at the default path. Tune concurrency (1–8) and timeout (30–1800 seconds) with `SAILOR_ENGINE_CONCURRENCY` and `SAILOR_ENGINE_TIMEOUT_SECS`.

## Container

Build from the repository root:

```sh
docker build -f sailor-engine/engine-worker/Dockerfile -t sailor-engine-worker .
```

Required runtime variable: `SAILOR_ENGINE_SECRET`. No database key is required.
