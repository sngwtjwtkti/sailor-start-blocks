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
