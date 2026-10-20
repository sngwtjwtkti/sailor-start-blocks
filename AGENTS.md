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

- The Sailor web app is a self-contained page in src/app/sailor.html, served at "/" by a GET server handler in src/routes/index.tsx — why: it ships its own styles, hash routing and Supabase client exactly as designed.
- The Chromium/Claude worker lives in engine/ and deploys separately to Railway (Root Directory /engine), fed by start-build — why: browsers and long builds cannot run in the web edge runtime.
- Credits are metered per Claude response inside engine/src/claude.js (rawCall) via meter_begin/meter_end RPCs; prices, markup and model rates live in the economics/model_rates tables — why: one choke point charges every call exactly and pricing changes need no deploy.
- A Claude call only starts if the wallet covers its worst-case price; out-of-credit builds pause with a saved checkpoint (status 'paused') and resume_build re-queues them — why: the platform never loses money and Claude is never cut off mid-answer.
- The static Sailor HTML uses bearer-authenticated raw HTTP admin endpoints; validate the user and their own protected role before privileged reads — why: this page cannot import TanStack RPC stubs.
- Admin diagnostics persist redacted submissions but do not call any provider while AI Gateway is disabled — why: the workspace explicitly disabled AI.
- Live status uses phase, streamed-code and playtest callbacks, never extra AI calls; serialize/drain heartbeats before terminal writes — why: truthful free status must not overwrite completion.
- Preserve the vanilla HTML chat with scoped CSS shimmer and native controls; React AI Elements are incompatible with this independently served document — why: it has no React mount or bundled imports and replacing its transport is outside scope.
- Open games are many named files stored joined in game.js with `// @file <path>` markers (engine/src/open/files.js); Claude sees a file index plus only the files it opens (read_files) or changes (edit_game per file, write_files for new/replaced files), and older single-file games are split at section headers — why: no answer or conversation ever holds the whole game, so game size has no ceiling and fixes never re-type code.
- Open builds save a checkpoint before every Claude call, and Claude outages (empty Anthropic balance, rejected key, persistent overload) pause the build like out-of-credits instead of failing — why: paid-for rounds are never thrown away.
- Persist paid open-builder tool answers before lint/QA and fail closed if checkpoints cannot be saved or downloaded; recover same-request failed checkpoints and resume existing build IDs — why: retries must not regenerate paid code.
- Worker liveness uses heartbeat leases, not elapsed build duration; a silent worker's build is requeued from its checkpoint (bounded per build, then paused), a SIGTERM'd worker hands builds back to the queue before its next paid call, and a worker that lost its lease never writes status — why: redeploys and crashes must be invisible to the person without duplicating provider costs.
- Open builds never end as "failed" once anything passed a playtest: rounds exhausted ships the best playable version with the reviewer's remaining issues; with nothing playable they auto-extend once, then pause with extra rounds in the checkpoint; open games are reviewed by the main model with code-derived technology facts — why: a cheap reviewer misreading real 3D threw away an hour of paid work.
- Railway watches engine/** only and drains for 10 minutes — why: web edits must not kill builds.
- Worker deployment readiness uses a deterministic source hash approved in the database; service-only atomic claims and paid-call guards reject legacy or mismatched workers — why: a historical Railway redeploy must never silently restart unsafe paid work.
- A cut-off open-builder answer keeps its finished files or edits (engine/src/salvage.js) and continues automatically; only a bounded run of consecutive cuts with nothing saved pauses; final review includes the current revision — why: paid output is never thrown away and truncation is never repeated without limit or mistaken for an outage.
- The open builder accepts every offered tool on every turn: tools that fit the step are applied (edits while drafting, submit_game on an existing game becomes a write), others get an explanatory tool_result, and a bounded run of misfits pauses as STUCK; continuation guidance is one replaceable block — why: rejecting a paid answer for choosing the "wrong" tool discarded whole files and looped.
- Database triggers atomically record build transitions; workers record actual recovered checkpoint provenance under their lease — why: history survives crashes without false handoffs.
- Unique DB slugs use a names-only realtime directory; hosting/ proxies wildcards to public /g/ paths; copy fallback links until verified — why: private names and unhosted addresses must not break sharing.
- Load uploaded Feel after existing Kit; preserve cloud APIs and idle rules, with idempotent attachment and synchronized sound — why: feedback must not destroy progress.
