# Rust Worker — Phase 2 Durable Character Asset Jobs

Date: 2026-11-27
Status: **design and implementation gate; not deployed**

## Why Phase 1 is not a production creator integration

The Axum service exposes an authenticated synchronous forge endpoint and now contains an optional durable queue consumer. The queue consumer is wired to the isolated character-job RPC contract in source, but it is default-off and has not been exercised against a staging database. There is still no live owner-facing creator flow, no applied migration, and no enabled customer pricing.

That separation remains intentional. The existing Sailor `builds` table and `start-build` Edge Function represent complete playable game builds. The character forge must not be wired into that contract or pretend that a character bundle is a published game.

## Separate asset-job domain

Introduce a separate `character_asset_jobs` domain. The source migration `supabase/migrations/20261127130000_character_asset_jobs.sql` is now committed in this PR. It creates isolated jobs, holds, assets, pricing, worker registry and release policy; it does not overload `builds`, `game_versions`, `messages`, `meter_holds`, or the legacy `engine_release_policy`.

### Job record

Each job is owned by an authenticated `auth.users.id` and contains:

- `id`, `owner_id`, unique per-owner `idempotency_key`
- bounded `prompt`, `cells`, requested `actions`
- state: `queued | running | succeeded | failed | cancelled`
- `attempts`, `max_attempts`, `worker`, `lease_expires_at`, `heartbeat_at`
- `cancel_requested`, progress, safe `error_code`
- private artifact path, SHA-256, byte count, validated metadata
- start/finish timestamps, duration, and settlement timestamp

The durable asset row references the job and records owner, immutable object path, content hash, byte size, schema version and validated artifact metadata.

### State machine

```text
queued ──claim──> running ──validated upload + settle──> succeeded
  ▲                 │
  │                 ├── retryable failure, attempts remain ──┘
  │                 ├── cancel requested ──> cancelled
  │                 ├── terminal failure ──> failed
  │                 └── lease expires ──> reclaimable
  └──────────────────────────────────────────────────────────
```

- Claim must be one atomic Postgres RPC using row locking / `SKIP LOCKED`.
- A claim sets worker identity, attempt number, heartbeat and lease expiry.
- Heartbeat must verify the same worker still owns the lease and report cancellation.
- An expired lease is reclaimable; a stale worker cannot complete a job after losing its lease.
- Retries reuse the same job and idempotency key. They must not create duplicate asset records or duplicate charges.
- Cancellation of a queued job is immediate. Cancellation of a running job is a flag observed by heartbeat; the worker kills the child process and releases the hold.
- Only a successful, validated, durably uploaded artifact may settle a charge.

## Billing contract

The existing wallet uses `balance` and `held`; `economics` contains `credit_usd`, `markup`, and `compute_usd_per_min`. Existing `meter_holds` requires a non-null `build_id`, so it is not suitable for a character job with no game build. Use a dedicated asset-job hold table.

1. Job creation is authenticated and owner-scoped. It locks the wallet row and creates an idempotent job.
2. Do not reuse `economics.compute_usd_per_min`: the live `meter_compute` function applies that rate to playtesting time, not character generation. It is not a validated cost model for this worker.
3. Add a dedicated, versioned character-asset pricing configuration with an explicit enabled flag, quote, maximum hold and currency/credit conversion. Keep it disabled until the product owner approves the customer price and finance validates the compute-cost model.
4. If pricing is disabled or the available balance cannot cover the approved maximum hold, create no runnable job and return a structured result.
5. On successful artifact validation and durable upload, settle the approved price exactly once, release the unused hold, and write one idempotent ledger record tied to the asset job. Record measured infrastructure cost separately for margin analysis.
6. On cancellation, upload failure or terminal engine failure, release the full hold and charge zero. Retryable failures retain the hold only while the lease/retry policy remains active.
7. The worker never accepts a user-supplied owner ID for billing; owner identity comes from the database job row.

Do not reserve an arbitrary 30-minute compute window or invent a price. The exact customer quote, maximum hold, retry budget and measured infrastructure-cost model must be approved before activation.

## Storage and access control

- Use a private `character-assets` bucket.
- Object path: `<owner_uuid>/<job_uuid>/character.bundle.json`.
- Only the service-role worker uploads. Browser clients never receive the service-role key.
- The authenticated owner can read only their own job and asset rows. A signed download URL is issued only after checking ownership.
- Store SHA-256, byte size, `sailor.character-bundle/v1` contract version and canonical validation metadata.
- Failed or cancelled jobs do not create a visible asset row. Orphaned upload cleanup is a separate idempotent maintenance task.

## Worker release safety

Use a separate `character_engine_release_policy` and `character_engine_workers` registry. Do not change the existing Node worker's `engine_release_policy` or `claim_engine_build` behavior.

The worker may claim only when its configured immutable release identifier matches the approved character-engine release and its heartbeat is current. A container image build is not a production release; approval must happen after a successful CI build and staging smoke test.

## Required RPC surface

- `create_character_asset_job(prompt, cells, actions, idempotency_key)` — authenticated; derives owner from `auth.uid()`, holds credits and returns existing job for duplicate keys.
- `cancel_character_asset_job(job_id)` — authenticated; owner-only.
- `claim_character_asset_job(worker, release)` — service-role only; atomic claim.
- `heartbeat_character_asset_job(job_id, worker, release)` — service-role only; lease extension and cancellation signal.
- `complete_character_asset_job(...)` — service-role only; validates ownership/lease, records immutable artifact, settles once.
- `fail_character_asset_job(job_id, worker, error_code, duration)` — service-role only; retry or terminal failure, no charge on failure.

All security-definer functions must use a fixed `search_path`, have explicit grants, and revoke execution from `PUBLIC` and `anon`. Tables in `public` must have RLS enabled and explicit grants. Do not rely on default Data API exposure: Supabase changed this behavior in 2026.

## Creator integration sequence

1. Apply and verify the isolated asset-job migration in a staging project.
2. Run security/performance advisors and test RLS as owner A, owner B, anon and service role.
3. Deploy a staging worker with a dedicated service-role secret and approved character release.
4. Exercise duplicate requests, insufficient balance, concurrent claims, worker crash, lease expiry, retries, cancellation, upload failure, settlement replay and owner isolation.
5. Add a separate creator action for **Generate character asset**; show queued/running/succeeded/failed/cancelled states and allow owner cancellation.
6. Add a signed download/import action for Blender/glTF/Usd artifacts.
7. Only then enable a limited creator beta.

Do not redirect `start-build`, game builds, Android packaging, game versioning or player publishing to this worker. Those require a separate complete game-runtime compiler and release path.

## Acceptance gates

- Exactly one job per owner/idempotency key under concurrent submissions.
- No claim by an unapproved or stale worker release.
- No two workers own one unexpired lease.
- Stale workers cannot heartbeat, complete or settle.
- No charge on engine failure, upload failure, cancellation or exhausted retries.
- Successful job settles once, with actual duration and no more than the reserved maximum.
- Owner A cannot read, cancel, sign or download Owner B's asset.
- Artifact hash and byte size match the uploaded bytes; canonical graph, geometry, rig and cross-validation all pass.
- A worker restart recovers expired jobs without duplicate assets or charges.

## Current gate

The Phase 1 forge service, opt-in queue consumer and Phase 2 SQL migration source are committed in the draft PR. The migration has **not** been applied to Supabase or validated on a staging database. Its pricing row is inserted with `enabled=false`, and its expected worker release is `NULL`; therefore no character job can be created or claimed by default. Queue code implements worker registration, claim, heartbeat/cancel, engine execution, private Storage upload, SHA-256 verification, and completion/failure RPC calls. The engine artifact also carries a validated production correspondence/dependency manifest for generated assets and DCC exports. None of those queue calls have yet been validated against a deployed schema. The creator UI is still absent. Run isolated staging migration/security and failure-recovery tests before setting queue environment variables. Do not deploy or enable pricing/release approval yet.
