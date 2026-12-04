# Shabbat log

(Final summary for Dave goes here at the end.)

## Starting state — Fri 4 Dec 2026 ~16:00 Asia/Jerusalem
- Cloth switched to libuipc (Apache-2.0 GPU IPC) on Modal via `sailor-cloth` workflow. Outfit trousers+shirt+open jacket drapes clean (renders: gpu-results `cloth-6`).
- Catalog gate exists (`catalog_gate.py`). Run `cloth-7`: trousers, skirt, tee PASS; shirt FAIL (placket seam not counted as sewn: layered seam ~7 mm in sim), jacket FAIL (2 points 4 mm into the shirt after closing seams).
- Commit 84d1093 (run 8, in progress when this log was written): sewn threshold 8 mm for layered seams + lift points back above the lower surface after closing seams.
- GPU runs used so far this Shabbat: 0.
