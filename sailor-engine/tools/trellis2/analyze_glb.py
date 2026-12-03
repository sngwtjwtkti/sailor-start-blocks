"""CI helper: stats + preview images for generated GLBs, so results can be read without downloading artifacts.
usage: analyze_glb.py <dir with *.glb>   -> writes <dir>/stats.json and <glb>.front/side/back.png (colour splat renders)"""
import json, sys, glob, os
import numpy as np
import trimesh
from PIL import Image

def splat(pts, cols, axis_x, axis_y, depth_axis, flip_depth, size=640):
    x, y, d = pts[:, axis_x], pts[:, axis_y], pts[:, depth_axis] * (-1 if flip_depth else 1)
    lo = np.array([x.min(), y.min()]); span = max(x.max() - x.min(), y.max() - y.min(), 1e-6)
    px = ((x - lo[0]) / span * (size - 20) + 10).astype(int); py = (size - 10 - (y - lo[1]) / span * (size - 20)).astype(int)
    img = np.full((size, size, 3), 235, np.uint8); zb = np.full((size, size), -1e9)
    for i in np.argsort(d):                      # far to near; near overwrites
        for dx in (0, 1):
            for dy in (0, 1):
                xx, yy = min(px[i] + dx, size - 1), min(py[i] + dy, size - 1)
                img[yy, xx] = cols[i]
    return Image.fromarray(img)

def analyze(path):
    sc = trimesh.load(path, force="scene")
    meshes = [g for g in sc.geometry.values() if isinstance(g, trimesh.Trimesh)]
    m = trimesh.util.concatenate(meshes) if len(meshes) > 1 else meshes[0]
    st = {"file": os.path.basename(path), "vertices": int(len(m.vertices)), "triangles": int(len(m.faces)), "watertight": bool(m.is_watertight),
          "bbox_min": [round(float(v), 3) for v in m.bounds[0]], "bbox_max": [round(float(v), 3) for v in m.bounds[1]],
          "size_mb": round(os.path.getsize(path) / 1e6, 1), "components": int(len(m.split(only_watertight=False))) if len(m.faces) < 600000 else None}
    tex = None
    mat = getattr(m.visual, "material", None)
    for name in ("baseColorTexture", "image"):
        t = getattr(mat, name, None)
        if t is not None: tex = t; break
    st["texture_px"] = list(tex.size) if tex is not None else None
    # colours at face centres
    fc = m.triangles_center; n = min(len(fc), 400000); sel = np.random.default_rng(0).choice(len(fc), n, replace=False) if len(fc) > n else np.arange(len(fc))
    cols = np.full((len(sel), 3), 150, np.uint8)
    if tex is not None and getattr(m.visual, "uv", None) is not None:
        uv = m.visual.uv[m.faces[sel]].mean(1); t = np.asarray(tex.convert("RGB")); h, w = t.shape[:2]
        cols = t[((1 - uv[:, 1]) % 1 * (h - 1)).astype(int), (uv[:, 0] % 1 * (w - 1)).astype(int)]
    elif hasattr(m.visual, "vertex_colors") and len(m.visual.vertex_colors):
        cols = m.visual.vertex_colors[m.faces[sel]].mean(1)[:, :3].astype(np.uint8)
    pts = fc[sel]
    up = int(np.argmax(m.bounds[1] - m.bounds[0]))  # tallest axis is "up"
    other = [a for a in range(3) if a != up]
    base = path[:-4]
    splat(pts, cols, other[0], up, other[1], False).save(base + ".view_a.png")
    splat(pts, cols, other[1], up, other[0], False).save(base + ".view_b.png")
    st["up_axis"] = "xyz"[up]
    return st

if __name__ == "__main__":
    d = sys.argv[1]; res = []
    for p in sorted(glob.glob(os.path.join(d, "*.glb"))):
        try: s = analyze(p)
        except Exception as e: s = {"file": os.path.basename(p), "error": repr(e)}
        print(json.dumps(s)); res.append(s)
    json.dump(res, open(os.path.join(d, "stats.json"), "w"), indent=1)
