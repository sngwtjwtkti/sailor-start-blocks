"""Build tools/fabrics/library/ from the ambientCG CC0 download (gpu-results:assets-fabrics): 1024 px JPGs + library.json.
Usage: build_library.py <assets-fabrics dir> [out dir]. ambientCG assets are CC0 (commercial use allowed, no attribution needed)."""
import json, pathlib, sys
from PIL import Image
SRC = pathlib.Path(sys.argv[1]); OUT = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else pathlib.Path(__file__).parent / "library")
# name, ambientCG id, mode (tint = takes garment colour, print = keeps its dyes), tile size in metres, normal strength
LIB = [("cotton_poplin", "Fabric081C", "tint", 0.30, 1.0), ("cotton_lawn", "Fabric081A", "tint", 0.30, 1.0), ("linen", "Fabric036", "tint", 0.30, 1.0),
       ("wool_suiting", "Fabric030", "tint", 0.22, 1.0), ("jersey_knit", "Fabric019", "tint", 0.18, 1.2), ("cotton_twill", "Fabric086", "tint", 0.25, 1.0),
       ("crepe", "Fabric085", "tint", 0.20, 1.0), ("oxford", "Fabric061", "tint", 0.12, 1.0), ("tweed", "Fabric045", "tint", 0.30, 1.0),
       ("wool_basket", "Fabric066", "tint", 0.22, 1.0), ("satin", "Fabric082A", "tint", 0.30, 0.6), ("ribbed_knit", "Fabric062", "tint", 0.15, 1.2),
       ("plaid", "Fabric080", "print", 0.35, 1.0), ("gingham_check", "Fabric087", "print", 0.30, 1.0), ("check_twill", "Fabric083", "print", 0.20, 1.0)]
OUT.mkdir(parents=True, exist_ok=True); fabs = []
for name, aid, mode, tile, ns in LIB:
    d = SRC / aid
    for key, suf in (("color", "Color"), ("normal", "NormalGL"), ("rough", "Roughness")):
        im = Image.open(d / f"{aid}_2K-JPG_{suf}.jpg").convert("RGB").resize((1024, 1024), Image.LANCZOS)
        im.save(OUT / f"{name}_{key}.jpg", quality=88)
    fabs.append({"name": name, "source": aid, "color": f"{name}_color.jpg", "normal": f"{name}_normal.jpg", "rough": f"{name}_rough.jpg", "mode": mode, "tile_m": tile, "normal_strength": ns})
json.dump({"license": "CC0 1.0 (ambientCG), commercial use allowed", "source": "https://ambientcg.com", "size": 1024, "fabrics": fabs}, open(OUT / "library.json", "w"), indent=1)
print(len(fabs), "fabrics")
