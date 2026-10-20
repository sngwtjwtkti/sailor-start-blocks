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
- The Chromium/Claude worker lives in engine/ and deploys separately to Railway (Root Directory /engine), fed by start-build — why: browsers and long builds cannot run in the web edge runtime.
- Credits are metered per Claude response inside engine/src/claude.js (rawCall) via meter_begin/meter_end RPCs; prices, markup and model rates live in the economics/model_rates tables — why: one choke point charges every call exactly and pricing changes need no deploy.
- A Claude call only starts if the wallet covers its worst-case price; out-of-credit builds pause with a saved checkpoint (status 'paused') and resume_build re-queues them — why: the platform never loses money and Claude is never cut off mid-answer.
- The static Sailor HTML uses bearer-authenticated raw HTTP admin endpoints; validate the user and their own protected role before privileged reads — why: this page cannot import TanStack RPC stubs.
- Admin diagnostics persist redacted submissions but do not call any provider while AI Gateway is disabled — why: the workspace explicitly disabled AI.
- Live status uses phase, streamed-code and playtest callbacks, never extra AI calls; serialize/drain heartbeats before terminal writes — why: truthful free status must not overwrite completion.
- Preserve vanilla HTML chat and native controls; all sheets share gestures, focus, scroll locking and cleanup — why: consistent behavior without React or transport changes.
- Open games join named files with `// @file <path>` markers; Claude sees an index, reads selected files, edits per file and writes new/replaced files; split legacy games at section headers — why: unlimited game size without retyping whole games.
- Open builds save a checkpoint before every Claude call, and Claude outages (empty Anthropic balance, rejected key, persistent overload) pause the build like out-of-credits instead of failing — why: paid-for rounds are never thrown away.
- Persist paid open-builder tool answers before lint/QA and fail closed if checkpoints cannot be saved or downloaded; recover same-request failed checkpoints and resume existing build IDs — why: retries must not regenerate paid code.
- Heartbeat leases govern liveness: bounded checkpoint requeues, SIGTERM handoff before the next paid call, no status writes after lease loss — why: recover crashes without duplicate provider costs.
- Open builds never end as "failed" once anything passed a playtest: rounds exhausted ships the best playable version with the reviewer's remaining issues; with nothing playable they auto-extend once, then pause with extra rounds in the checkpoint; open games are reviewed by the main model with code-derived technology facts — why: a cheap reviewer misreading real 3D threw away an hour of paid work.
- Railway watches engine/** only and drains for 10 minutes — why: web edits must not kill builds.
- Worker deployment readiness uses a deterministic source hash approved in the database; service-only atomic claims and paid-call guards reject legacy or mismatched workers — why: a historical Railway redeploy must never silently restart unsafe paid work.
- A cut-off open-builder answer keeps its finished files or edits (engine/src/salvage.js) and continues automatically; only a bounded run of consecutive cuts with nothing saved pauses; final review includes the current revision — why: paid output is never thrown away and truncation is never repeated without limit or mistaken for an outage.
- Apply every fitting offered tool, including draft edits and submit_game as existing-file writes; explain misfits with tool_result, pause bounded misfits as STUCK, replace continuation guidance — why: never discard paid answers for choosing the wrong tool.
- Database triggers atomically record build transitions; workers record actual recovered checkpoint provenance under their lease — why: history survives crashes without false handoffs.
- Unique DB slugs use a names-only realtime directory; hosting/ proxies wildcards to public /g/ paths; copy fallback links until verified — why: private names and unhosted addresses must not break sharing.
- Load uploaded Feel after existing Kit; preserve cloud APIs and idle rules, with idempotent attachment and synchronized sound — why: feedback must not destroy progress.
- Exclude platform hosts from game routing — why: separate creator sign-in from wildcard game sharing.
- Reuse successful version-matched QA screenshots in private Storage with owner-signed URLs; upload failures are nonfatal — why: no extra paid image generation or private-game exposure.
- External Supabase's signed Send Email Hook sends authentic OTPs through Resend, never invented PINs — why: only Supabase codes verify password accounts.
- Legal pages render escaped legal_documents text; verified owner HTTP edits use RLS and timestamp checks — why: prevent scripts, draft leaks and silent overwrites.
- Google Play packaging runs in engine/src/android.js as a free Trusted Web Activity job (bubblewrap, one stable upload key per game derived from ANDROID_KEY_SECRET, keys in private storage); games verify via /.well-known/assetlinks.json — why: creators own their Play listing and Sailor never re-signs with a different key.
