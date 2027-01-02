"""Catalog gate: a garment enters the catalog only if its libuipc drape AND the engine's independent checks pass.
Usage: catalog_gate.py <out dir with one sub-dir per outfit> -> writes catalog.json, exits 1 if any garment fails."""
import json
import pathlib
import sys

LIMITS = {"seam_gap_max_mm": 4.0, "body_penetrations": 8, "max_stretch": 1.6}  # penetrations: vertices >4 mm inside the layer below (of ~6000); a handful at armpit corners is tolerated, more fails
root = pathlib.Path(sys.argv[1])
catalog, failed = [], []
for od in sorted(p for p in root.iterdir() if p.is_dir()):
    eng = od / "render" / "drape.json"
    uip = od / "draped" / "uipc_report.json"
    if not eng.exists() or not uip.exists():
        failed.append({"outfit": od.name, "reason": "no drape produced"})
        continue
    e = json.load(open(eng)); e = e.get("garments", e) if isinstance(e, dict) else e
    u = json.load(open(uip))
    for gi, (g, r) in enumerate(zip(e, u)):
        name = pathlib.Path(g["spec"]).name.replace("_specification.json", "")
        why = [f"{k} {g[k]} > {v}" for k, v in LIMITS.items() if g.get(k, 1e9) > v]
        if r.get("drop_cm", 0) > 8.0:
            why.append(f"garment slid {r['drop_cm']} cm below where it should be held (> 8 cm): it is not supported by the body")
        if not r.get("sewn"):
            why.append("seams did not close during the simulation")
        item = {"garment": name, "outfit": od.name, "layer": gi, "seam_gap_max_mm": round(g["seam_gap_max_mm"], 2),
                "body_penetrations": g["body_penetrations"], "max_stretch": round(g["max_stretch"], 3), "gpu_seconds": r["seconds"], "drop_cm": r.get("drop_cm")}
        (failed if why else catalog).append({**item, **({"reasons": why} if why else {})})
json.dump({"limits": LIMITS, "catalog": catalog, "rejected": failed}, open(root / "catalog.json", "w"), indent=1)
for c in catalog:
    print("PASS", c)
for f in failed:
    print("FAIL", f)
sys.exit(1 if failed else 0)
