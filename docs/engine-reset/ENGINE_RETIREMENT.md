# Sailor Engine Reset — Retirement Manifest

**Branch:** reset/retire-legacy-godot  
**Baseline:** 8580df2812ed9a1ebb876af0ade22a0dab2ef489  
**Status:** Phase 1 source retirement on an isolated branch. Not deployed.

## Decision

The standalone Rust project at sailor-engine/engine-core is the strategic engine foundation. The prior Node/Godot/Three.js generation stack is not the target engine. We are retiring legacy engine-generation paths in controlled steps while preserving the Sailor control plane, creator accounts, published content, billing records, hosting and operational history.

This commit retires Godot generation/build and disables all new work on the old Node/Studio/Sailor3D generation path by default. The legacy code remains temporarily in source for frozen regression tests and migration; it is not an active production generator.

## Retired in this phase

- Godot project compiler and exporter.
- Godot web QA/playtest runner.
- Godot-specific publish path from the old Node build pipeline.
- Godot runtime payload source tree under engine/library/godot.
- Godot-specific engine binaries and export templates from the old worker Docker image.
- Godot-only worker tests and the Godot target in the old GameProject contract.

The legacy GameProject schema now accepts only studio-web so frozen regression fixtures can be evaluated without Godot. The worker pauses all new jobs by default (LEGACY_ENGINE_RETIRED) before claiming or metering them. SAILOR_LEGACY_BUILD_ENGINE=true is an explicit test-only opt-in, not a production setting.

## Retained intentionally

### Platform/control-plane infrastructure

- Existing TanStack/Lovable creator application.
- Supabase accounts, games, messages, builds, game_versions, credits, wallet, metering and recovery records.
- Existing start-build Edge Function and the job/worker protocol source.
- Existing Node worker's billing, checkpoint, heartbeat, recovery, release-identity and queue orchestration modules.
- Existing hosting, custom-domain, publishing, ads, shop and Stripe flows.
- Historical database migrations. Applied migration history is append-only; do not delete an already-applied migration to make the source tree look clean.

### Existing-game playback compatibility

- src/lib/godot-shell.ts.
- /gx/<game>/<version>.pck and /gx/engine/<hash>/<file> routes.
- /api/creator/preview and the old Godot preview branch in the creator app.
- Historical Godot bundles already stored in Supabase Storage.

These files are compatibility readers for previously published game versions. They are not used to compile or publish new games. Removing them requires an explicit legacy-game migration/retention policy and a test against real existing game_versions rows.

## Still legacy and scheduled for replacement

The following remain in the repository because the platform still references them and a safe replacement is not yet connected:

- engine/src and the legacy Node worker as a whole.
- engine/src/project/compile-studio.js and the studio-web compatibility adapter.
- engine/library/shared/studio.js, Sailor3D, Three.js, Rapier and the old custom-art rendering path.
- Self-contained HTML assembly and base64 asset packaging.
- The old Open Builder's model-authored JavaScript/HTML/CSS generation path.
- Old worker prompts, genre runtimes and browser-only QA.

They are not to receive new foundational engine features. Their role is compatibility and migration only. The next retirement phase must first connect the Rust engine to a worker/build contract, then remove these active generation routes. Do not delete them in isolation while the current build trigger still queues work to the Node worker.

## Explicit non-goals in this commit

- No Supabase schema or production data mutation.
- No production Edge Function deployment or secret changes.
- No deletion of users' games, game_versions, Storage bundles, custom domains or purchases.
- No removal of public game playback.
- No merge to main or production deployment.
- No claim that Rust currently replaces the Node worker.

## Security correction

The repository tree includes a tracked root .env file. This branch removes it from the working tree and adds environment-file ignore rules. The file contents were not read or copied. If any credential in that file was ever live, rotate it using the relevant provider's secret-management console; deleting a Git tree entry does not erase historical Git blobs.

## Merge gate

Do not merge this reset branch until:
1. CI confirms the app and remaining legacy worker compile/test.
2. The Supabase start-build behavior is understood and the no-worker/retired-lane behavior is explicitly handled.
3. The Rust engine has a defined server/worker integration contract.
4. Existing published Godot and legacy HTML games have been smoke-tested.
5. The owner approves the migration/retirement boundary.
