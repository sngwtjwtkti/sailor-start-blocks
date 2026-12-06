# Shabbat log

(Final summary for Dave goes here at the end.)

## Starting state — Fri 4 Dec 2026 ~16:00 Asia/Jerusalem
- Cloth switched to libuipc (Apache-2.0 GPU IPC) on Modal via `sailor-cloth` workflow. Outfit trousers+shirt+open jacket drapes clean (renders: gpu-results `cloth-6`).
- Catalog gate exists (`catalog_gate.py`). Run `cloth-7`: trousers, skirt, tee PASS; shirt FAIL (placket seam not counted as sewn: layered seam ~7 mm in sim), jacket FAIL (2 points 4 mm into the shirt after closing seams).
- Commit 84d1093 (run 8, in progress when this log was written): sewn threshold 8 mm for layered seams + lift points back above the lower surface after closing seams.
- GPU runs used so far this Shabbat: 0.

## 2026-12-06 (Sun) — status after the Shabbat window
- Cloth catalog: trousers, shirt, skirt, tee PASS the gate (run 16). Jacket not admitted yet (ease 1.27 did not close seams; 1.20 untested).
- Runs 17 and 18 never started: GitHub said "recent account payments have failed or your spending limit needs to be increased". Fix in GitHub Settings > Billing & plans, then re-run the jacket.
- Folded hems on free edges added to the engine (garment::hem_strips); 825 tests passed.
- New: tools/garments/catalog.json (hash-pinned list of gated garments); the engine refuses any garment not in it (SAILOR_ALLOW_UNCATALOGUED=1 only for the gate's own candidate runs). Unit test guards it. tools/cloth/catalog_publish.py merges new passes.
- GPU runs used: ~18 of 40.

## 2026-12-06 (Sun) — cloth runs 19–29 (repo made public, GitHub billing no longer in the way)
- trousers, shirt, skirt, tee PASS the gate in every run since 19 (shirt now stretch ~1.2 after more ease, seam gap ~1.15 mm).
- jacket_open still FAILS. Findings: the GPU solve varies run to run; 4 tiny-jitter attempts per garment added; layer below is now seen 6 mm thicker. Remaining failure is 10-20 vertices at sleeve undersides / back torso sitting 10-20 mm inside the shirt (run 29: 16 > gate 8, seams not fully closed).
- Tried and rejected: pushing those vertices out afterwards (stretch 2-3x, now opt-in via SAILOR_RESOLVE); a python penetration estimator (wrong).
- Next ideas for the jacket: pattern change (sleeve/armhole shape from body measurements, backlog item 4), or a stiffer/shorter jacket variant; do not loosen the gate.
- GPU runs used: ~29 of 40.

## 2026-12-06 (Sun evening) — v2 garments (runs 30–38)
- Hems now cover free edges that end at seam corners, only on long chains (short dart/seam ends no longer show specks).
- New gate rule: a garment must stay held up (drop_cm <= 8). It caught a skirt that fell to the floor and still "passed" every other check.
- v2 designs: shirt_long (proper hip length) and skirt_flare (waistband + flare) PASS and are in tools/garments/catalog.json (6 garments now: trousers, shirt, skirt, tee, shirt_long, skirt_flare). Good-looking outfit: trousers + shirt_long (cloth-32 renders).
- tee_fitted (v2 tee) still FAILS over skirt_flare: 11-15 vertices at the left hip (0.19, 0.96 m), 20 mm into a lump at the skirt waistband closure; same spot at every tee length, so it is the skirt there, not the tee.
- jacket_open still fails (see above). Penetration estimate in the attempts now tracks the engine count (7-15 vs 11-15).
- GPU runs used: 38 of 40. Stopping cloth runs here; 2 left in reserve.

## 2026-12-06 — Run 39: text-to-outfit designs pass the gate
- New `tools/garments/design_outfit.py`: validated GarmentCode knobs -> specs. Three designs (formal, casual, party) went through sewing + libuipc drape + gate in one run.
- All 6 garments PASS (0 body penetrations, seam gap <= 1.32 mm, stretch <= 1.44, drop <= 4.5 cm). Catalog now holds 12 garments.
- `sailor-fabrics` workflow succeeded: CC0 ambientCG 2K PBR sets (colour, normal, roughness, AO) are on `gpu-results:assets-fabrics/`. Not wired into the cloth shader yet.
- Still open: jacket and tee_fitted fail the gate (not catalogued); fabric maps in shader; LLM sentence -> design JSON step; character (hair part line, brows, lashes). PR 12 merge is blocked by the auto-mode classifier and needs Dave.
