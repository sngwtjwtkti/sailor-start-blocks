# Sailor Engine — Shabbat autonomous run (Fri 4 Dec 2026 16:00 → Sat 5 Dec 2026 18:00, Asia/Jerusalem)

Dave is offline for ~26 hours and cannot answer anything. Every hourly session reads this file and `LOG.md`,
picks the first unfinished item, works on it for at most ~45 minutes, then commits, pushes and writes to `LOG.md`.
Decide, build, label assumptions. Never ask Dave a question; if a choice is truly irreversible, write it in LOG.md and skip it.

## Hard rules
- Work ONLY on the Sailor Engine (`sailor-engine/`, its CI workflows, `docs/sailor/`). Never touch the app frontend, `engine/`, Supabase, Stripe or Lovable files.
- Branch `claude/f3-completion` of `sngwtjwtkti/sailor-start-blocks`. `git pull --rebase` before pushing. Never force-push, never rewrite history.
- Keep it building: `cargo build --release` and `cargo test --release --lib` in `sailor-engine/engine-core` must pass before every push.
- Quality over volume: no "AI junk". Every visual result is checked by an automatic gate AND by looking at the render before it is called done. Failures are written down honestly.
- GPU: only through the `sailor-cloth` workflow (libuipc on Modal, cents per run). Do NOT trigger `sailor-gpu-benchmark` (TRELLIS) — it costs dollars. Budget for the whole Shabbat: max 40 `sailor-cloth` runs. Count them in LOG.md.
- One session at a time: if `docs/sailor/shabbat/LOCK` holds a timestamp less than 55 minutes old, stop immediately. Otherwise write the current UTC time to LOCK, commit+push it, and delete it in your last commit.
- Renders for Dave: commit the best PNGs to `docs/sailor/shabbat/renders/` (small, <1 MB each, only meaningful ones) and reference them in LOG.md.
- After Sat 5 Dec 2026 18:00 Asia/Jerusalem: do no work. Just write the final summary (item 9) if it does not exist yet.

## Setup in a fresh session
- Repo: clone `sngwtjwtkti/sailor-start-blocks`, checkout `claude/f3-completion`.
- Bodies/heads: `git clone --depth 1 https://github.com/naver/anny.git /tmp/anny` (body dir `/tmp/anny/src/anny/data/mpfb2`), `git clone --depth 1 https://github.com/ICT-VGL/ICT-FaceKit.git /tmp/ict` (`/tmp/ict/FaceXModel`).
- Patterns: `git clone https://github.com/maria-korosteleva/GarmentCode /tmp/gc/GarmentCode`, venv with `pip install pygarment`-requirements; generator is `sailor-engine/tools/garments/gen_patterns.py` (outputs to /tmp/gc/out). Committed specs live in `sailor-engine/tools/garments/specs/`.
- Cloth: `sailor-engine/tools/cloth/` (uipc_drape.py, modal_cloth.py, run_catalog.sh, catalog_gate.py, request.json). Trigger a GPU run by editing `request.json` (bump "run") and pushing; results land on branch `gpu-results` under `cloth-<run_number>/` (catalog.json, renders, logs). Read logs with `gh run view <id> --log`.
- Local renders without GPU: `engine-core --drape <body> <specs...> --out <dir>` with `SAILOR_DRAPE_CACHE=<dir with garment_N.obj>` renders libuipc results on CPU (lavapipe).

## Backlog (in order; mark [x] with the commit hash when done)
1. [ ] Cloth catalog green: read run `cloth-8` (or newer) `catalog.json`. All 5 garments (trousers, shirt, jacket_open, skirt, tee) must PASS the gate (seam gap ≤ 2 mm, 0 penetrations, stretch ≤ 1.6, sewn). Fix root causes in `uipc_drape.py`, not thresholds.
2. [ ] Garment edges: folded hems and finished edges (double-layer hem band along free edges of every panel, built from the pattern, so edges never look like cut paper). Gate: no single-layer free edge.
3. [ ] Catalog file: `sailor-engine/tools/garments/catalog.json` = every passing garment with its spec, fabric, layer, drape result path, and metrics. The engine must refuse to dress a character with anything not in it.
4. [ ] Fit to any body: drape the catalog on at least 3 different Anny body shapes (slim, average, heavy; change Anny shape params, regenerate GarmentCode patterns from that body's measurements). All must pass the gate. This is the "every character" guarantee.
5. [ ] Full character on the new base: real skin maps, ICT rigged head (eyes, teeth, lashes), brows, hair cards on the Anny body wearing a catalog outfit (no TRELLIS). Gate + studio renders.
6. [ ] Clothes follow the rig: skin each draped garment to the Anny skeleton (weights transferred from the body by closest point + smoothing), pose test (arms down, step), gate: 0 poke-through in pose.
7. [ ] Text-to-outfit: a script where a sentence ("dark trousers, white shirt, open beige jacket") picks/parameterises catalog garments + fabrics + colours deterministically. No new geometry outside the catalog.
8. [ ] More catalog garments via GarmentCode (dress, hoodie-style top, shorts, long skirt, coat) — each must pass the gate before entering.
9. [ ] Final summary for Dave at the top of LOG.md: what is done, the best renders, what failed and why, GPU runs used, what's next. Plain language, short.

## Licences (keep it clean)
GarmentCode MIT; libuipc Apache-2.0; Anny (naver) — check its licence file before shipping assets; ICT FaceKit MIT. Do not use GarmentCode's Warp fork (non-commercial), ChatGarment/AIpparel (unclear licences).
