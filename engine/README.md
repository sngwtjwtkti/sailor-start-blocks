> **RETIREMENT NOTICE — 2026-11-27:** This is the legacy Node worker. Godot compilation/export/publication has been removed. New jobs are paused by default because the old Studio/Three.js/Sailor3D generation path is retired; the Rust engine is not yet wired into the build queue. The worker's queue, metering, checkpoints and recovery code remain temporarily as migration infrastructure. Historical browser and Godot games remain playable. See ../docs/engine-reset/ for the authoritative plan.

# Sailor engine

Turns a sentence into a finished, playtested mobile game. Four fast templates (idle tycoon, match-3 puzzle, endless runner, trivia quiz) plus the Open Builder, which writes any other game, 2D or 3D, from scratch.

```
idea ──▶ Claude routes it to a game type ──▶ Claude designs a spec ──▶ deterministic gate ──▶ assemble from library ──▶ playtest
                                             (quiz: blind fact-check)   (schema, contrast,                             (Playwright, 3 screen sizes,
                                                                         balance simulation)                            30+ checks per game)
         ▲                                                                                                                     │
         └──────────── Claude repairs the spec ◀──── problems ◀──── Claude reviews screenshots (≥ 7/10, no blocking issues) ◀──┘
                                       passes ──▶ upload to storage ──▶ game_versions ──▶ the app shows it
```

## Folders
- `library/shared/` modules every game uses: `kit.js` / `kit.css` (shell, saves, audio, toasts, dialogs, native bridge for RevenueCat and analytics), `art.js` (20 palette-driven illustrations).
- `library/genres/<genre>/` the genre modules: `runtime.js`, `runtime.css`, and `logic.js` where the rules are pure and unit-tested (match-3 boards and cascades, runner physics).
- `src/genres/<genre>.js` each genre's contract: `schema`, `designerNotes`, `prepare()` (validation, fixes, balancing) and `qa()` (the playtester). `src/genres/index.js` is the registry.
- `src/assets/` the Asset Studio: `svg.js` validator, `render.js` isolated renderer, `checks.js` quality gates, `studio.js` the loop, `library.js` + `index.js` reuse, `prompts.js` the art direction.
- `src/open/` the Open Builder: `agent.js` the loop, `qa.js` the playtest harness, `lint.js`, `prompts.js` the engine docs and exemplars.
- `src/claude.js` router, designer, reviewer, repairer, blind fact-checker, artists. `src/pipeline.js` the build loop. `src/server.js` the worker.

## The Open Builder: any game, written from scratch
Templates (idle, match-3, runner, quiz) are shortcuts for common ideas. Everything else, including every 3D game, goes to the **Open Builder**, where Claude writes the whole game as code, the way a developer would:

```
idea ──▶ router picks "open" ──▶ Claude writes game.js (+ css) AND a playtest script
              ▲                                   │
              │                  lint (no network, no eval, no direct storage, no dialogs)
              │                                   ▼
   exact report + screenshots  ◀── real browser: 3 screen sizes, taps, swipes, keys, the author's playtest,
   (errors, failed asserts, state,      freeze / blank-screen / layout / performance checks, CSP violations
    fps, layout)                                  │
              ▲                                   ▼ passes
              └──────── art director review (scores ≥ 7) ◀──────┘ ──▶ publish
```
- **Sailor3D Live** (`library/shared/sailor3d.js`) is the real-time 3D engine games use: camera, per-frame animation, fog, screen-space outlines, blob shadows, ray picking, collision helpers. Same shape API as the sprite renderer.
- **The playtest is written by Claude with the game**: step types `wait, tap, swipe, key, hold, click, act, shot, assert`. Games expose `Kit.hooks({ state, act })` so the test can read the score, mode, lives and so on and trigger deterministic setups (invulnerable, spawn an enemy).
- **Safety:** every game ships inside a content-security policy that blocks all network access and external loads, and the Sailor app runs it in a sandboxed iframe. The lint rejects network, eval, imports, direct storage and dialogs with messages Claude can act on.
- **Exemplars** in `library/examples/`: `horse-dash` (3D) and `pocket-breaker` (2D), each with its playtest. They are embedded in the builder's prompt and used as test fixtures.
- Env: `SAILOR_OPEN_ROUNDS` (default 5), `SAILOR_OPEN_MODEL` (default `SAILOR_MODEL`). Open builds take several minutes and many tokens, so consider a stricter per-user daily limit for them.

## Asset Studio: bespoke 2D and 3D art, drawn by code
Games can ask for custom art (`customArt` in the spec: a kit icon to replace, `2d` or `3d`, and a brief). For each one Sailor runs a loop:

```
Claude writes SVG (2D) or model code (3D) ──▶ validate (strict whitelist) ──▶ render in an isolated, network-blocked browser
        ▲                                                                              │
        │                                                  measure: coverage, framing, centering, contrast, tonal range,
        │                                                  legibility at 24px, triangle budget, paper-thin check
        └── Claude sees its own render and the problems ◀── fails ──┤
                                                                     └─ passes ──▶ art director review (6 scores ≥ 7) ──▶ library
```
- **2D** is SVG on a 64×64 canvas using theme variables (`--c1`, `--c2`, `--c3`, `--ink`), so one drawing recolors for every game. The validator allows only drawing elements: no scripts, text, images, styles, links or external references.
- **3D** is written against Sailor3D (`library/shared/sailor3d.js`), a small dependency-free toolkit with one built-in art direction: toon shading, outlines, soft ground shadow, automatic framing. Models render to transparent PNG sprites (the model code never ships to players). A model that loops forever is killed at 25 seconds.
- **Library:** every approved asset is saved in the `assets` table. A later game asking for the same thing reuses it with zero Claude calls; 3D models are re-rendered in the new game's palette.
- A failing asset never breaks a build: it falls back to the built-in kit icon.
- Seed assets (a horse, a galleon and a lighthouse in 2D and 3D) live in `library/seed/` and double as the exemplars in the artist prompts.
- Env: `SAILOR_CUSTOM_ART=off` disables it, `SAILOR_ASSET_ROUNDS` (default 3), `SAILOR_RENDER_TIMEOUT_MS` (default 25000).

## What each genre guarantees
| Genre | Deterministic gate | Playtest |
|---|---|---|
| idle | 2-hour greedy-player economy simulation, contrast repair | tap, buy, upgrade, save, offline reward, prestige, layout |
| match3 | bot plays every level; targets set so win rates fall from ~93% to ~55%; tiles must differ in color and shape | swipes, specials, win and lose flows, boosters, save, layout |
| runner | bot must survive 8/8 runs of the generated course | flap or jump, collisions, revive, skins, game over, layout |
| quiz | duplicate and "tell" checks (correct answer not always the longest) + **blind fact-check by Claude**; rejected questions are dropped or replaced | rounds, timer, lifelines, ranks, results, layout |

## Add a genre
Create `src/genres/<id>.js` exporting `{ id, label, blurb, schema, designerNotes, grantTypes, modules, prepare, qa }`, add runtime files under `library/genres/<id>/`, and register it in `src/genres/index.js`. The router, designer, pipeline and app pick it up automatically.

## Deploy (Railway, about 10 minutes)
1. Push this folder to a GitHub repo.
2. railway.app → New Project → Deploy from GitHub → pick the repo. It builds from the Dockerfile.
3. Variables:
   - `ANTHROPIC_API_KEY` from console.anthropic.com
   - `SUPABASE_URL` = `https://qsaowmxylvktzsnaaoeu.supabase.co`
   - `SUPABASE_SERVICE_ROLE_KEY` from Supabase → Project Settings → API keys (secret, server only)
   - `WORKER_SECRET` any random string of 32+ characters
   - optional: `SAILOR_MODEL` (default `claude-sonnet-5-5`), `SAILOR_REVIEW_MODEL`, `SAILOR_FACTCHECK_MODEL`, `SAILOR_CONCURRENCY` (default 2), `SAILOR_MAX_ATTEMPTS` (default 3)
4. Settings → Networking → Generate domain. `/health` must return HTTP 200, `ok: true`, version `1.5.0`, and the approved source hash in `release`. A stale image returns 503 and cannot claim builds or start paid calls. The hash covers `src/`, `library/`, and `package.json`, not an environment-provided version label.
5. Supabase → Edge Functions → Secrets: add `WORKER_URL` = that domain and the same `WORKER_SECRET`. Optional: `DAILY_BUILD_LIMIT` (default 30 builds per user per day).

Give the machine at least 2 GB of memory (Chromium).

### Deploy the actual latest source, not a historical redeploy
Railway's **Redeploy** can rebuild the selected historical deployment's source. Select **Deploy Latest Commit** on the configured GitHub branch, with Root Directory `/engine`, after confirming Lovable's changes reached that branch in Project settings → Git. The database approves an exact source hash; clicking redeploy on an older commit cannot silently reactivate it. Compare `/health.release` with `engine_release_policy.expected_release` and confirm a matching recent row in `engine_workers` before pressing Continue. Future engine source changes require approving their new hash through a reviewed database migration; never approve the hash merely because an unknown worker reports it.

Generate the expected hash locally with `node -e 'console.log(require("./src/release").sourceRelease())'` from `engine/`. No credentials are needed. Database claims are atomic and reject missing identity, unapproved source, stopped work, and expired registration. Already in-flight provider answers cannot be recalled; stop requests preserve them at the next checkpoint.

## Test locally
`npm install && npx playwright install chromium && npm test`
Single genre in a real browser: `node test/run-genre.js match3` (also `runner`, `quiz`). Idle: `node test/run-local.js`.

## Licensed asset library
`node scripts/fetch-assets.js` refreshes Kenney 3D/audio and selected UI packs, KayKit GLB/glTF, Poly Haven diffuse textures and ambientCG material maps. Downloads are generated image data, not committed source. `ASSET_PACKS=kenney-ui-pack,ambientcg` updates only matching packs and retains the rest. `AMBIENTCG_COUNT` (default 12, maximum 60) and `POLYHAVEN_COUNT` select texture counts. Provider failures keep previously installed packs; a clean image with no successful downloads falls back to the built-in Studio prop kit. Refreshing a cold image cannot recover assets from an older image.

Archive-based packs require explicit CC0 license text. Catalog pack metadata preserves source and license evidence/links. Never treat a marketplace as blanket CC0. Quaternius gated downloads, licensed marketplace purchases and provider API keys are separate imports, not silently scraped or included.

Games reference exact ids exposed by `read_files` under `assets/<pack>`. `Studio.model`/`World.actor` load embedded GLB including skeletal clips; `Studio.image` returns decoded PNG art; `Studio.material` attaches bundled linear normal/roughness maps; `Studio.sound` respects game settings. Call `model.dispose()` when retiring actors or collision props. Models, maps and images expose ready promises and are covered by `Studio.assets.ready()`.
Asset listings are bounded (60 results by default, 100 maximum). `assets/<pack>?q=keyboard&offset=0&limit=60` filters by name, tags or clips; the response supplies a next-page path. Unknown quoted provider ids are explicit assembly errors, not invisible art.

Only selected assets are embedded in the final offline HTML, within a 40 MiB binary budget (base64 adds roughly one-third to delivery size). The library itself may be much larger. Missing/over-budget selected assets return precise assembly errors before browser QA rather than silently disappearing. This is a delivery constraint, not a game-code limit. Asset reuse makes no AI/provider calls; compute, image size and hosting still have real costs.

`npm run test:assets` runs deterministic ingestion regressions plus real-browser asset checks; the browser test requires installed models and can skip if none exist. The release hash includes importer code, not downloaded files. Approve the resulting source release and deploy the latest Railway image before new builds use this version.
