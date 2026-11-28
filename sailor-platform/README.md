# Sailor platform workspace

Built and tested (`cargo test --release`, 18 tests; `cargo run --release -p sailor_core -- 10000` is the Phase 0 gate):

| Crate | Blueprint item | State |
|---|---|---|
| `sailor_core` | Phase 0 deterministic core | Fixed-timestep clock, ChaCha8, event bus, Rapier world with scripted entities. **Gate passes**: 10,000 ticks twice, byte-identical state hashes |
| `sailor_audit` | Phase 5 entitlement ledger, audit trail, fraud shield | HMAC-verified webhooks with replay window, idempotent credits from any store into one wallet, refund/chargeback revocation with clamping and abuse flag, hash-chained append-only audit log |
| `sailor_patcher` | Phase 7 delta patching, version gates | Content-defined chunking, delta download and verified rebuild, engine/schema handshake returning `UpgradeRequired` |
| `sailor_safety` | Safety, age gate, economy guard, loot odds, epilepsy guard, AI disclosure | Provenance ledger that blocks untagged assets, cabined-by-default age features, real-price labels, stranded-balance trap detector, odds that must total 100%, flash detector and limiter |
| `sailor_sbom` | SBOM / CRA | Cargo.lock to deterministic CycloneDX 1.5 |

Character generation, rigging and deformation live in `sailor-engine/engine-core` (F3, SG-003..006, SA-001).

## Not built, and why
These need accounts, hardware or services that do not exist in this workspace, so they are not faked here:
- Nakama, Edgegap, LiveKit, CockroachDB, Upstash (hosted infrastructure and credentials)
- Stripe Connect, RevenueCat, Steamworks, Epic, AdMob, PostHog, Sentry, FCM/APNs (creator and Sailor developer accounts, OAuth apps)
- iOS/Android/console builds and store publishing (macOS runners, signing keys, store accounts, platform-holder NDAs)
- 60 FPS verification on WebGPU/DX12/Metal/Vulkan (GPU and devices)
- Rendering polish (SSS skin, strand hair, cornea) and the AAA character look: see `docs/sailor/` research
- Luau scripting, rollback netcode, NavMesh, UI/MSDF text, audio/haptics, Studio app, Horizon orchestrator: not started
