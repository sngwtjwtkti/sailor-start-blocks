# Sailor Rust Character Forge Worker

This service exposes a bounded synchronous endpoint and an optional durable Supabase character-asset queue consumer.

## HTTP contract

- \`GET /health\`: readiness metadata; does not expose secrets.
- \`POST /v1/characters/forge\`: authenticated synchronous character generation.
- Authentication: \`x-sailor-engine-secret\`, at least 32 bytes, configured only on the server.
- Request: \`{"prompt":"...","cells":96,"actions":["idle, breathing for 2s"]}\`; prompt is 1–4,000 characters, cells are 32–128, and up to six actions are accepted.
- Response: versioned `sailor.character-bundle/v1` containing the canonical graph, geometry, rig, baked motion, DCC exports, provenance, counts, hashes, and a validated production correspondence/dependency manifest with artifact IDs, content hashes, dependency edges, build ordering, and downstream invalidation.

## Durable queue consumer (opt-in)

The queue consumer is **off by default**. It starts only when \`SAILOR_ENGINE_QUEUE_ENABLED=true\` or \`1\`. All of the following server-only variables are required to enable it:

| Variable | Purpose |
|---|---|
| \`SUPABASE_URL\` | Existing Supabase project URL |
| \`SUPABASE_SERVICE_ROLE_KEY\` | Service-role secret; never expose in a browser or commit |
| \`SAILOR_ENGINE_WORKER_ID\` | Stable unique worker ID (1–128 bytes) |
| \`SAILOR_ENGINE_RELEASE\` | Exact immutable release approved in \`character_engine_release_policy.expected_release\` |
| \`SAILOR_ENGINE_COST_USD_PER_SECOND\` | Operator-supplied measured infrastructure cost rate; the worker does not invent a cost |
| \`SAILOR_ENGINE_QUEUE_ENABLED\` | Explicit opt-in; defaults to disabled |
| \`SAILOR_ENGINE_POLL_MS\` | Optional poll delay, 250–60,000 ms (default 2,000 ms) |

The worker registers its release heartbeat, claims only jobs permitted by the database release policy, renews the two-minute job lease every 30 seconds (including during uploads), stops on cancellation or lease loss, validates the versioned bundle, computes SHA-256, and calls the completion/failure RPCs. It uses Supabase TUS resumable uploads in 6 MiB chunks for large artifacts. Retry uploads are idempotent: an existing private object is reused only when its content hash matches, and uploads never overwrite. The same semaphore bounds queue and synchronous generation capacity. For a custom domain or self-hosted Storage endpoint, set the optional `SUPABASE_STORAGE_URL`; otherwise the worker derives the direct `*.storage.supabase.co` hostname from `SUPABASE_URL`.

The migration \`20261127130000_character_asset_jobs.sql\` must be applied and security-reviewed in a staging project first. Pricing remains disabled and the expected release remains NULL by default. A database owner must explicitly configure pricing and approve a release before creator jobs can be created or claimed. Queue code does not mean the live migration has been applied or the creator UI has been connected.

## Cost and billing boundary

The configured cost rate records measured infrastructure cost; it is not the creator-facing price. Customer pricing and credit holds are controlled separately by the database's default-off pricing row. No production pricing or game-build billing is enabled by this worker.

## Run synchronous mode

\`\`\`sh
SAILOR_ENGINE_SECRET="$(openssl rand -hex 32)" cargo run --release --manifest-path sailor-engine/engine-worker/Cargo.toml
\`\`\`

Set \`SAILOR_ENGINE_BIN\` if the core binary is not at \`/usr/local/bin/sailor-engine-core\`. Tune generation concurrency (1–8) and timeout (30–1,800 seconds) with \`SAILOR_ENGINE_CONCURRENCY\` and \`SAILOR_ENGINE_TIMEOUT_SECS\`.

## Container

Build from the repository root:

\`\`\`sh
docker build -f sailor-engine/engine-worker/Dockerfile -t sailor-engine-worker .
\`\`\`

Required in every mode: \`SAILOR_ENGINE_SECRET\`. Supabase credentials are not required while the queue is disabled.
