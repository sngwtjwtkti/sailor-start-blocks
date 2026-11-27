<!-- LOVABLE:BEGIN -->
> [!IMPORTANT]
> This project is connected to [Lovable](https://lovable.dev). Avoid rewriting
> published git history — force pushing, or rebasing/amending/squashing commits
> that are already pushed — as it rewrites history on Lovable's side and the
> user will likely lose their project history.
>
> Commits you push to the connected branch sync back to Lovable and show up in
> the editor, so keep the branch in a working state.
<!-- LOVABLE:END -->

- Serve self-contained src/app/sailor.html at "/" via src/routes/index.tsx — why: preserve its styles, hash router and Supabase transport.
- Historical Godot previews only: owner-verified /api/creator/preview and short-lived signed pack URLs remain for already-published versions; do not create new Godot builds.
- The Chromium/Claude worker deploys separately to Railway from /engine, fed by start-build — why: browsers and long builds cannot run on the web edge.
- Meter every Claude response in engine/src/claude.js rawCall via meter_begin/end; economics/model_rates hold prices — why: one choke point charges exactly without pricing deploys.
- A Claude call only starts if the wallet covers its worst-case price; out-of-credit builds pause with a saved checkpoint (status 'paused') and resume_build re-queues them — why: the platform never loses money and Claude is never cut off mid-answer.
- Static HTML uses bearer-verified HTTP endpoints; verify ownership or protected role before privileged reads — why: this page cannot import TanStack RPC stubs.
- Admin diagnostics persist redacted submissions but do not call any provider while AI Gateway is disabled — why: the workspace explicitly disabled AI.
- Live status uses phase, streamed-code and playtest callbacks, never extra AI calls; serialize/drain heartbeats before terminal writes — why: truthful free status must not overwrite completion.
- Preserve vanilla HTML chat and native controls; all sheets share gestures, focus, scroll locking and cleanup — why: consistent behavior without React or transport changes.
- Open builds save a checkpoint before every Claude call, and Claude outages (empty Anthropic balance, rejected key, persistent overload) pause the build like out-of-credits instead of failing — why: paid-for rounds are never thrown away.
- Persist paid tool answers before lint/QA; fail closed on checkpoint failures; resume existing IDs and recover only matching requests AND images — why: retries must not regenerate paid code or reuse another reference.
- Heartbeat leases govern liveness: bounded checkpoint requeues, SIGTERM handoff before the next paid call, no status writes after lease loss — why: recover crashes without duplicate provider costs.
- Railway watches engine/** only and drains for 10 minutes — why: web edits must not kill builds.
- Source-hash approval, service-only atomic claims and paid-call guards reject mismatched workers — why: historical redeploys must never restart unsafe paid work.
- Database triggers atomically record build transitions; workers record actual recovered checkpoint provenance under their lease — why: history survives crashes without false handoffs.
- Unique slugs use owner-checked rename RPC and names-only realtime; hosting/ proxies wildcards to /g/; display/copy one address and withhold copying until hosted — why: sharing must never silently substitute links.
- Load uploaded Feel after existing Kit; preserve cloud APIs and idle rules, with idempotent attachment and synchronized sound — why: feedback must not destroy progress.
- Exclude platform hosts from game routing — why: separate creator sign-in from wildcard game sharing.
- Reuse successful version-matched QA screenshots in private Storage with owner-signed URLs; upload failures are nonfatal — why: no extra paid image generation or private-game exposure.
- External Supabase's signed Send Email Hook sends authentic OTPs through Resend, never invented PINs — why: only Supabase codes verify password accounts.
- Legal pages render escaped legal_documents text; verified owner HTTP edits use RLS and timestamp checks — why: prevent scripts, draft leaks and silent overwrites.
- Android TWA jobs use one stable upload key per game; immutable ID-derived launch hosts and legacy aliases resolve through public-game/assetlinks lookups — why: updates and renames must not strand installed apps.
- Publishing sheets verify returned public-game updates, show inline progress/results/errors, and use the Android request RPC for entitlement — why: clipboard failure, stale plan caches and denied writes must not look like successful or unresponsive actions.
- engine/ has its own AGENTS.md; read it before changing files there.
- Signed-in writes to games, messages and profiles use column-level grants for only the fields the app edits — why: users must never be able to change plans, credits, build status or paid domains.
- Creator uploads use decoded JPEG validation, rate-limited metadata and private immutable Storage; /api/creator/builds atomically queues exact source messages via service-only RPC — why: references cannot leak, change or bind by repeated text.
- Checkout retains USD economics with Stripe Adaptive Pricing or configured currency prices; record actual payment currency separately — why: foreign minor units must never masquerade as USD or fabricated prices.
- Game ad settings live in private Storage game-builds/ads/<game>.json via /api/ads (owner-verified); creator publisher IDs are AES-GCM encrypted with ADS_ENC_KEY and injected only when serving published games — why: no schema change, and credentials never reach the browser of the editor.
- Composer connectors use a shared per-game catalog and the existing verified HTTP transport; credential setup never starts a paid build, and deferred ad placements resume only the saved source message after explicit confirmation — why: extend connections without duplicate paid requests or exposing credentials.
- Game shops live in private Storage (shop/, shop-orders/, shop-earnings/, payouts/); prices come only from the saved catalog and a purchase counts only after the Stripe session is verified paid for the same game and buyer — why: no schema change and players can't forge items or prices.
- The creator's Google Play service-account key lives at android-keys/<game>/play-key.json (service-only bucket, saved via owner-verified /api/play-key, never returned to browsers); after packaging the engine sends to the internal track and writes play-status.json without failing the bundle — why: creators own their listing and upload errors never lose a built app.
- Creator payouts use Stripe Connect Express (connect id in payouts/<owner>.json); each sale is transferred once with an idempotency key and source_transaction, manual details remain a fallback — why: automatic worldwide payouts without double-paying.
- Shop checkout requests Stripe Tax and silently retries without it if Stripe Tax is off; tax is added on top so creator shares are unchanged — why: checkout never breaks on tax settings.
- In Android apps SailorShop uses Google Play Billing (Digital Goods API), verified and acknowledged server-side with the creator's own Play key; saved shop items sync to their Play in-app products — why: store policy compliance and Google pays the creator directly.
- Historical compatibility only: bundle_path ending in godot.json is served by src/lib/godot-shell.ts; /gx/ routes remain for stored versions but must never be used to publish new builds.
- Historical compatibility only: previously published Godot game pages retain the #sl-load shell and Sailor mark; no new Godot game pages are generated.
- sailor-engine/ holds the from-scratch Rust Sailor Engine (wgpu + winit, fixed 1/60 s sim step); grow it one stage at a time and never touch the app frontend from it — why: the user wants a royalty-free engine built incrementally while the interface stays as is.
- sailor-engine headless renders use `sailor-engine/engine-core/shot.sh` (lavapipe) — why: no screen/GPU here.
- Engine Stage 4 uses procedural PBR maps and shared GPU skinning for shadows — why: portable, consistent captures.
- Chat deliverables (renders, captures) go in /mnt/documents — why: project-root files show "unavailable".


## Engine reset override — 2026-11-27
- Strategic engine foundation: sailor-engine/engine-core. Read docs/engine-reset/ before adding new engine features.
- Godot compilation/export and all new Godot build publication are retired. Remaining Godot player-shell routes and code are historical playback compatibility only.
- The old Node/Studio/Sailor3D/Three.js generation engine is retired for new jobs by default. Its source is retained temporarily as an opt-in legacy fallback and for tests/migration; do not set SAILOR_LEGACY_BUILD_ENGINE=true in production.
- The old worker's queue, billing, metering, checkpoint, lease, recovery and hosting integrations are preserved until a Rust worker explicitly replaces them.
- Rust is not yet connected to the creator app or production build queue. Do not claim that new Rust-engine builds are live.
- Current source-grounded gap analysis: docs/engine-reset/RESEARCH_TRACEABILITY.md; reset sequence: docs/engine-reset/POINT_A_TO_POINT_B.md.
