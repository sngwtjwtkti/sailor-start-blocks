# Native production operations

This is a service-side/native library for the earlier five-system brief, not a replacement creator app. Sailor's current interface, Supabase ownership/billing data, paid worker queue and private/public game transport are unchanged. The subsequent Modal-only request was handled independently and is verified in `docs/sailor/modal-gpu-evidence.json`.

## Implemented contracts

- UTF-8/grapheme-safe text editing, composition/commit/cancel and OS-observed key labels. The host must forward real IME/key-layout events and render the preedit/cursor; no IME candidate list is invented.
- CLDR-derived number grouping/decimal separators and plural rules, Chrono localized date/time with time-zone conversion, locale unit defaults/overrides, pseudolocalization, bidi direction and measured-glyph-bound fitting/mirroring. Unsupported formatting locales explicitly return unavailable. This is not a universal automatic UI layout/shaping engine.
- Linux/Proton/Deck compatibility matrix that separates kernel-vendor certification, actual runtime testing and verified authoritative/replay services. No platform certification is inferred or fabricated.
- SQLite-backed studio membership, account-bound expiring one-use invitations, explicit editor/playtester/finance capabilities and atomic owner transfer. Identity comes from a host `IdentityVerifier`, not localStorage, an email constant or a game-client role field.
- Durable signed event outbox for the four named events, stable IDs, lease-owned attempts, eight-attempt bounded retries, constant-time HMAC verification and replay-age checks. Endpoint secrets are resolved by the host, never stored in the browser. HTTPS-only delivery pins public DNS addresses, rejects internal addresses, and disables redirects/proxies. Receivers must also deduplicate stable event IDs. Blocking DNS resolution remains a host-level operational timeout concern.
- Private release manifests, account-bound one-use keys, expiring/revocable sessions, embargo-gated public discovery/promotion, scoped feedback and a repeated opaque watermark mosaic that changes real RGBA pixels. Watermarks are deterrence, not DRM; an already downloaded pack cannot be remotely erased.
- Maintained WebAuthn cryptographic registration/assertion verification, required user verification, stored credentials, one-use account/action-bound proof handles and bounded expiring server-side challenges. No unverified "biometric succeeded" boolean is trusted. Hardware-biometric UI and credential-manager integration belong to the platform host; no biometric device or successful physical passkey assertion was tested here.

## Host integration still required

These APIs are **not yet exposed as production studio HTTP routes or automatic native HUD/game controls**. They deliberately cannot grant app roles, transfer funds, unlock packs or publish live games without the existing authenticated host and artifact transport. A deployed host must supply verified identities, authoritative time, event provenance, secrets, storage signing, pack access checks and actual OS text/biometric callbacks.

Do not expose `Studio::emit` as a creator-controlled purchase event: it must be called by the verified receipt/event producer. Store the SQLite file only on a trusted service and protect its backups. Validate each live session before signing any pack URL; keep the signed URL lifetime no longer than the session's remaining lifetime. Do not place the service database or privileged role/passkey/webhook logic inside a downloadable game.

Native IME/CJK/RTL device tests, FaceID/TouchID/Android platform evidence, Steam Deck/Proton target runs, real signed webhook delivery, and authenticated creator collaboration/private-release distribution remain acceptance gates. No credentials or approval supplied for Modal satisfy these separate gates.

## Local checks

```sh
cargo test --manifest-path sailor-engine/operations/Cargo.toml -- --test-threads=2
cargo run --manifest-path sailor-engine/operations/Cargo.toml
bunx vitest run src/test/native-operations.requirement.test.ts --maxWorkers=2
```

The database checks use the actual SQLite schema and service APIs. Only external identity verification is replaced in the contract fixtures. The CLI is a CPU contract smoke, explicitly reporting that live services, biometrics and target platforms have not been verified.