# Sailor infrastructure: built, written, and still needed

## Built and tested (code, runs on a normal CPU)
- `transport.rs`: packet format with checksum, input bundles with redundancy. 
- `relay.rs`: UDP relay for rooms. Rejects spoofed senders, full rooms and floods; sweeps idle players. Tested with real UDP sockets on loopback. Run with `engine-core --relay 0.0.0.0:7777`.
- `matchmaking.rs`: skill and region matching with a window that widens while waiting, exact party fitting, lobby codes.
- `anticheat.rs`: server-side checks for impossible input, input flooding, jump spam and teleport/speed hacks, with strikes that fade.
- `update.rs`: content manifests, minimal download plans, hash verification on arrival.
- `jobs.rs`: the "describe a game" job runner as a state machine (stages, retries with backoff, spend cap, duplicate-request protection, judge-driven revisions).
- `server.rs`: authoritative server core (validates inputs with the anti-cheat monitor, steps the true state, never stalls on a silent player, kicks cheaters). Generic over any deterministic game; not yet hooked to the relay socket or the full `Sim`.
- `analytics.rs`: sampled, privacy-scrubbed analytics batches and crash reports with recent log lines.
- `moderation.rs`: first-layer prompt screening (structure, minors plus sexual content, injection, personal data).

## Written but NOT applied or run
- `sailor-engine/backend/supabase/schema.sql`: tables, indexes and row level security for profiles, saves, games, assets, matches, jobs and reports. Not applied to any Supabase project and not run against Postgres.
- `.github/workflows/sailor-mobile-check.yml`: manual workflow that runs `cargo check` for Android and iOS on GitHub's runners. Not triggered yet.
- `.github/workflows/sailor-judge.yml`: runs tests and both judges on pull requests.

## Needs you (accounts and identity I cannot create)
- Apple Developer account ($99/year) and Google Play Console ($25 once), plus signing keys put into GitHub secrets.
- A domain, and billing accounts for the hosts below. Everything is pay-per-use.
- Payment setup: Apple and Google in-app purchases for the phone apps; Stripe for web.
- Privacy policy, terms, and age-rating answers for both stores.

## Hosting choices (pay-per-use, not set up)
- Accounts, saves, jobs: Supabase (already yours).
- Asset files and updates: Cloudflare R2 plus CDN.
- Relay and game servers: a small container host (Fly.io, Hathora or similar) running the relay binary.
- GPU work: rented per job.

## Not built
- The authoritative server is not yet connected to the relay or to the full `Sim` (multi-player `Sim`).
- Voice chat and push notifications; analytics and crash code exist but send nowhere.
- A model-based moderation classifier behind the rule layer.
- Deployment of anything.
