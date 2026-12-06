#!/usr/bin/env python3
"""Downloads CC0 PBR scans from ambientCG (public domain, commercial use allowed), packs them to 1024px JPEGs and writes the manifest.
Runs in CI (the build sandbox cannot reach ambientcg.com). Usage: fetch_scans.py OUT_DIR"""
import io, json, os, sys, hashlib, zipfile, urllib.request, urllib.parse
from PIL import Image
OUT = sys.argv[1]; SIZE = 1024
WANT = {"concrete": 4, "asphalt": 3, "bricks": 4, "wood": 4, "planks": 2, "metal": 4, "paintedmetal": 3, "plaster": 3, "rock": 4, "ground": 3, "tiles": 3,
 "pavingstones": 3, "roofingtiles": 2, "gravel": 2, "fabric": 3, "rubber": 1, "leather": 1, "marble": 2, "snow": 2, "ice": 2, "sand": 2, "grass": 2, "moss": 1, "corrugatedsteel": 2, "wallpaper": 1}
def get(url, binary=False):
    r = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 sailor-material-fetch"})
    d = urllib.request.urlopen(r, timeout=120).read(); return d if binary else json.loads(d)
def img(z, names, mode=None):
    for n in z.namelist():
        if any(n.endswith(s) for s in names):
            i = Image.open(io.BytesIO(z.read(n)))
            return i.convert(mode) if mode else i
    return None
manifest = []; seen = set()
for cat, n in WANT.items():
    q = urllib.parse.urlencode({"type": "Material", "category": cat, "sort": "Popular", "limit": n + 3, "include": "downloadData"})
    try: data = get("https://ambientcg.com/api/v2/full_json?" + q)
    except Exception as e: print("skip", cat, e); continue
    took = 0
    for a in data.get("foundAssets", []):
        if took >= n: break
        aid = a["assetId"]
        if aid in seen: continue
        try:
            dl = a["downloadFolders"]["default"]["downloadFiletypeCategories"]["zip"]["downloads"]
            url = next(d["fullDownloadPath"] for d in dl if d["attribute"] == "2K-JPG")
            z = zipfile.ZipFile(io.BytesIO(get(url, True)))
        except Exception as e: print("skip", aid, e); continue
        color = img(z, ["_Color.jpg"], "RGB"); normal = img(z, ["_NormalGL.jpg"], "RGB"); rough = img(z, ["_Roughness.jpg"], "L")
        if color is None or normal is None or rough is None: print("incomplete", aid); continue
        metal = img(z, ["_Metalness.jpg"], "L"); ao = img(z, ["_AmbientOcclusion.jpg"], "L"); disp = img(z, ["_Displacement.jpg"], "L")
        d = os.path.join(OUT, aid); os.makedirs(d, exist_ok=True)
        rs = lambda i: i.resize((SIZE, SIZE), Image.LANCZOS)
        rs(color).save(f"{d}/color.jpg", quality=90); rs(normal).save(f"{d}/normal.jpg", quality=90); rs(rough).save(f"{d}/rough.jpg", quality=90)
        has = {"metal": metal is not None, "ao": ao is not None, "height": disp is not None}
        if metal: rs(metal).save(f"{d}/metal.jpg", quality=90)
        if ao: rs(ao).save(f"{d}/ao.jpg", quality=90)
        if disp: rs(disp).save(f"{d}/height.jpg", quality=90)
        sha = hashlib.sha256(open(f"{d}/color.jpg", "rb").read()).hexdigest()
        manifest.append({"id": aid.lower(), "dir": aid, "category": cat, "tags": [cat], "source": "ambientCG", "licence": "CC0-1.0", "tile_m": 2.0, "maps": has, "sha256": sha})
        seen.add(aid); took += 1; print("ok", cat, aid)
json.dump(manifest, open(os.path.join(OUT, "manifest.json"), "w"), indent=1)
print(len(manifest), "materials")
