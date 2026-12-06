"""Merge passing garments from a gate result (out/catalog.json) into tools/garments/catalog.json, hashing the spec file.
Usage: catalog_publish.py <gate catalog.json> <specs dir> <tools/garments/catalog.json>"""
import json, pathlib, sys
def fnv(b):
    h = 0xcbf29ce484222325
    for c in b: h = ((h ^ c) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"
gate, specs, dst = json.load(open(sys.argv[1])), pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
cat = json.load(open(dst)); by = {g["garment"]: g for g in cat["garments"]}
for c in gate["catalog"]:
    f = specs / f"{c['garment']}_specification.json"
    by[c["garment"]] = {"garment": c["garment"], "spec": f.name, "spec_fnv64": fnv(f.read_bytes()), "layer": c["layer"], "seam_gap_max_mm": c["seam_gap_max_mm"],
        "body_penetrations": c["body_penetrations"], "max_stretch": c["max_stretch"], "gate_run": sys.argv[1], "body": "anny 1.72 m"}
cat["garments"] = list(by.values()); json.dump(cat, open(dst, "w"), indent=1)
