#!/usr/bin/env python3
"""Writes library/assets.json and library/styles.json. Assets are style-agnostic: parts carry a material ROLE, never a colour.
Run from engine-core:  python3 library/gen_library.py"""
import json, os
D = os.path.dirname(os.path.abspath(__file__))
def box(h, r=0.0): return {"t": "box", "half": h, "round": r}
def cyl(r, hh): return {"t": "cylinder", "r": r, "half_h": hh}
def cap(a, b, r): return {"t": "capsule", "a": a, "b": b, "r": r}
def mv(by, of): return {"t": "move", "by": by, "of": of}
def rot(deg, of): return {"t": "rotate", "deg": deg, "of": of}
def uni(of, smooth=0.0): return {"t": "union", "of": of, "smooth": smooth}
def sub(frm, cut, smooth=0.0): return {"t": "subtract", "from": frm, "cut": cut, "smooth": smooth}
def mir(of, axis="x"): return {"t": "mirror", "axis": axis, "of": of}
def rep(of, step, count): return {"t": "repeat", "of": of, "step": step, "count": count}
def part(name, role, at, half, height, shape, step=None, solid=False, wears=0.0, max_tris=None):
    p = {"name": name, "role": role, "at": at, "half": half, "height": height, "shape": shape}
    if step: p["step"] = step
    if solid: p["solid"] = True
    if wears: p["wears"] = wears
    if max_tris: p["max_tris"] = max_tris
    return p

def skateboard():
    # deck: flat middle plus kicked nose and tail; 3 cm thick (the meshing step is 1.4 cm, so features stay at least two steps thick)
    deck = uni([mv([0, 0.015, 0], box([0.30, 0.015, 0.1], 0.012)),
                mir(mv([0.36, 0.045, 0], rot([0, 0, 22], box([0.075, 0.015, 0.1], 0.012))))], 0.02)
    ps = [part("deck", "wood", [0, 0.075, 0], [0.43, 0.11], 0.12, deck, step=0.014, wears=0.6),
          part("grip", "grip", [0, 0.105, 0], [0.32, 0.095], 0.04, mv([0, 0.01, 0], box([0.30, 0.01, 0.092], 0.006)), step=0.01)]
    for n, x in (("front", 0.22), ("back", -0.22)):
        hanger = uni([cap([0, 0.031, -0.09], [0, 0.031, 0.09], 0.02), mv([0, 0.052, 0], box([0.03, 0.02, 0.03], 0.004)), mv([0, 0.068, 0], box([0.04, 0.007, 0.05], 0.003))], 0.01)
        ps.append(part("truck_" + n, "metal", [x, 0, 0], [0.05, 0.11], 0.08, hanger, step=0.008, wears=0.3))
    for n, x, z in (("fl", 0.22, 0.105), ("fr", 0.22, -0.105), ("bl", -0.22, 0.105), ("br", -0.22, -0.105)):
        ps.append(part("wheel_" + n, "rubber", [x, 0, z], [0.032, 0.022], 0.064, mv([0, 0.031, 0], rot([90, 0, 0], cyl(0.03, 0.02))), step=0.01))
    return {"id": "skateboard", "category": "skate", "tags": ["skate", "board", "prop"], "size": [0.9, 0.2, 0.26], "parts": ps,
            "sockets": [{"name": "stand", "at": [0, 0.125, 0], "kind": "stand"}, {"name": "nose", "at": [0.4, 0.15, 0], "kind": "grind"}]}

def quarter_pipe():
    R, cx = 1.4, -1.2
    cut = uni([mv([cx, R, 0], rot([90, 0, 0], cyl(R, 1.6))), mv([(-1.7 + cx) / 2, R / 2, 0], box([(cx + 1.7) / 2 + 0.05, R / 2 + 0.2, 1.4]))])
    surf = sub(mv([0, 0.7, 0], box([1.5, 0.7, 1.2])), [cut], 0.0)
    cop = mv([0, 0.06, 0], cap([0, 0, -1.16], [0, 0, 1.16], 0.04))
    return {"id": "quarter_pipe", "category": "skate", "tags": ["skate", "ramp", "solid"], "size": [3.0, 1.5, 2.4],
            "parts": [part("surface", "concrete", [0, 0, 0], [1.5, 1.2], 1.4, surf, step=0.05, solid=True, wears=0.5),
                      part("coping", "metal", [R + cx, 1.36, 0], [0.07, 1.2], 0.12, cop, step=0.02, wears=0.2)],
            "sockets": [{"name": "drop_in", "at": [0.2, 1.4, 0], "kind": "stand"}, {"name": "lip", "at": [0.2, 1.4, 0.8], "kind": "grind"}]}

def grind_rail():
    bar = mv([0, 0.04, 0], cap([-1.45, 0, 0], [1.45, 0, 0], 0.035))
    posts = rep(uni([mv([0, 0.23, 0], box([0.03, 0.23, 0.03], 0.004)), mv([0, 0.012, 0], box([0.09, 0.012, 0.09]))]), [1.4, 0, 0], [3, 1, 1])
    return {"id": "grind_rail", "category": "skate", "tags": ["skate", "rail", "solid"], "size": [3.0, 0.56, 0.3],
            "parts": [part("bar", "metal", [0, 0.46, 0], [1.5, 0.06], 0.1, bar, step=0.02, wears=0.15),
                      part("posts", "metal", [0, 0, 0], [1.5, 0.1], 0.5, posts, step=0.012, wears=0.15)],
            "sockets": [{"name": "grind_start", "at": [-1.45, 0.5, 0], "kind": "grind"}, {"name": "grind_end", "at": [1.45, 0.5, 0], "kind": "grind"}]}

def bench():
    slats = rep(box([0.9, 0.025, 0.07], 0.008), [0, 0, 0.16], [1, 1, 3])
    back = rep(box([0.9, 0.05, 0.022], 0.008), [0, 0.14, 0], [1, 2, 1])
    leg = mir(uni([mv([0.8, 0.22, 0], box([0.03, 0.22, 0.2], 0.005)), mv([0.8, 0.4, -0.2], box([0.03, 0.4, 0.03], 0.005))]))
    return {"id": "bench", "category": "street", "tags": ["street", "seat", "solid"], "size": [1.8, 0.86, 0.54],
            "parts": [part("seat", "wood", [0, 0.4, 0], [0.9, 0.25], 0.06, mv([0, 0.03, 0], slats), step=0.015, solid=True, wears=0.6),
                      part("back", "wood", [0, 0.55, -0.22], [0.9, 0.04], 0.3, mv([0, 0.15, 0], back), step=0.012, wears=0.6),
                      part("frame", "metal", [0, 0, 0], [0.9, 0.25], 0.8, leg, step=0.015, wears=0.2)],
            "sockets": [{"name": "sit", "at": [0, 0.45, 0], "kind": "sit"}]}

def street_lamp():
    pole = mv([0, 2.4, 0], cyl(0.07, 2.4))
    arm = mv([0, 0.1, 0], cap([-0.4, 0, 0], [0.4, 0, 0], 0.04))
    return {"id": "street_lamp", "category": "street", "tags": ["street", "light", "prop"], "size": [1.4, 4.9, 0.4],
            "parts": [part("pole", "metal", [-0.5, 0, 0], [0.12, 0.12], 4.8, uni([pole, mv([0, 0.06, 0], cyl(0.13, 0.06))]), step=0.03, solid=True, wears=0.2),
                      part("arm", "metal", [-0.1, 4.6, 0], [0.45, 0.08], 0.2, arm, step=0.02),
                      part("head", "plastic", [0.4, 4.52, 0], [0.24, 0.12], 0.14, mv([0, 0.07, 0], box([0.2, 0.05, 0.1], 0.02)), step=0.02),
                      part("bulb", "glow", [0.4, 4.46, 0], [0.18, 0.09], 0.08, mv([0, 0.04, 0], box([0.16, 0.025, 0.07], 0.01)), step=0.015)]}

def ledge():
    return {"id": "ledge", "category": "skate", "tags": ["skate", "ledge", "solid"], "size": [2.4, 0.5, 0.8],
            "parts": [part("block", "concrete", [0, 0, 0], [1.2, 0.4], 0.46, mv([0, 0.23, 0], box([1.2, 0.23, 0.4], 0.02)), step=0.04, solid=True, wears=0.6),
                      part("edge", "metal", [0, 0.44, 0.36], [1.2, 0.04], 0.06, mv([0, 0.03, 0], box([1.2, 0.025, 0.03], 0.004)), step=0.012, wears=0.2)]}

def traffic_cone():
    return {"id": "traffic_cone", "category": "street", "tags": ["street", "prop", "cone"], "size": [0.4, 0.72, 0.4],
            "parts": [part("body", "paint_accent", [0, 0.03, 0], [0.17, 0.17], 0.66, mv([0, 0.33, 0], {"t": "cone", "r": 0.16, "half_h": 0.33}), step=0.02, wears=0.1),
                      part("base", "plastic", [0, 0, 0], [0.2, 0.2], 0.04, mv([0, 0.02, 0], box([0.19, 0.02, 0.19], 0.008)), step=0.01)]}

def trash_can():
    return {"id": "trash_can", "category": "street", "tags": ["street", "prop", "solid"], "size": [0.64, 1.0, 0.64],
            "parts": [part("body", "metal", [0, 0, 0], [0.3, 0.3], 0.88, mv([0, 0.44, 0], sub(cyl(0.28, 0.44), [mv([0, 0.1, 0], cyl(0.25, 0.4))])), step=0.02, solid=True, wears=0.3),
                      part("lid", "plastic", [0, 0.86, 0], [0.31, 0.31], 0.12, mv([0, 0.04, 0], uni([cyl(0.3, 0.04), mv([0, 0.06, 0], {"t": "sphere", "r": 0.1})])), step=0.015)]}

def building(id, w, h, d, cols, rows, step_x=2.2, step_y=2.9, seed=4, keep=0.42):
    hx, hz = w / 2, d / 2; cy = h * 0.55
    lat = lambda of, dz=hz: mv([0, cy, dz], rep(of, [step_x, step_y, 0], [cols, rows, 1]))
    pocket = lat(box([0.7, 0.9, 0.35], 0.02))
    body = uni([mv([0, h / 2, 0], box([hx, h / 2, hz], 0.05)), mv([0, h + 0.15, 0.1], box([hx + 0.25, 0.15, hz + 0.2]))])
    wall = sub(body, [pocket])
    panes = lat(mv([0, 0, -0.05], box([0.62, 0.82, 0.12], 0.02)))
    lit = {"t": "intersect", "of": [lat(mv([0, 0, 0.02], box([0.62, 0.82, 0.12], 0.02))), {"t": "blotch", "freq": [0.35, 0.3, 0.35], "keep": keep, "seed": seed}]}
    vol = [hx + 0.4, hz + 0.4]; H = h + 0.6; sx = lambda i: (i - (cols - 1) / 2) * step_x; sy = lambda j: cy + (j - (rows - 1) / 2) * step_y
    # trim: window frames, sills, base plinth and a cornice, all proud of the wall
    frames = uni([sub(lat(box([0.88, 1.06, 0.16], 0.03)), [lat(box([0.7, 0.9, 0.6]))]), lat(mv([0, -1.1, 0.1], box([0.98, 0.07, 0.22], 0.02))),
                  mv([0, 0.3, 0], box([hx + 0.12, 0.3, hz + 0.12], 0.03)), mv([0, h - 0.05, 0.05], box([hx + 0.3, 0.09, hz + 0.3], 0.02))])
    shopw = min(w * 0.5, 6.0); dx = -hx + 1.6; sxc = dx + 3.0; hw = min(shopw * 0.5, 2.2)
    local = lambda name, role, c, y0, hh, height, shape, **k: part(name, role, [c[0], y0, c[1]], hh, height, shape, **k)
    ps = [part("wall", "concrete", [0, 0, 0], vol, H, wall, step=0.1, solid=True, wears=0.4, max_tris=60000),
          part("panes", "glass", [0, 0, 0], vol, H, panes, step=0.1, max_tris=30000),
          part("lit", "window_lit", [0, 0, 0], vol, H, lit, step=0.1, max_tris=30000),
          part("trim", "trim", [0, 0, 0], vol, H, frames, step=0.07, wears=0.3, max_tris=60000),
          local("door", "wood", (dx, hz + 0.02), 0, [0.62, 0.12], 2.4, mv([0, 1.15, 0], box([0.55, 1.15, 0.07], 0.02)), step=0.03, wears=0.5),
          local("shopglass", "glass", (sxc, hz), 0, [hw + 0.1, 0.1], 2.9, mv([0, 1.7, 0], box([hw, 1.05, 0.06], 0.02)), step=0.04),
          local("awning", "paint_primary", (sxc, hz + 0.75), 2.7, [hw + 0.9, 0.95], 1.0, mv([0, 0.5, 0], rot([22, 0, 0], box([hw + 0.8, 0.04, 0.8], 0.015))), step=0.03),
          local("sign", "glow", (sxc, hz + 0.12), 3.7, [1.7, 0.1], 0.7, mv([0, 0.35, 0], box([1.6, 0.28, 0.04], 0.02)), step=0.03),
          local("pipe", "metal", (hx - 0.4, hz + 0.16), 0, [0.1, 0.1], h, mv([0, h / 2, 0], cyl(0.06, h / 2)), step=0.03, wears=0.3),
          local("roof", "metal", (0, 0), h + 0.3, [hx, hz], 2.0, uni([mv([-hx * 0.4, 0.9, -hz * 0.2], cyl(0.9, 0.9)), mv([hx * 0.35, 0.35, hz * 0.1], box([0.7, 0.35, 0.5], 0.04)), mv([hx * 0.1, 0.6, -hz * 0.5], cyl(0.2, 0.6))]), step=0.05, wears=0.3)]
    for k, (ci, rj, side) in enumerate([(0, rows - 1, 1.1), (cols - 1, max(rows - 2, 0), -1.1), (1, 0, 1.1)]):
        ps.append(local("ac%d" % k, "metal", (sx(ci) + side, hz + 0.3), sy(rj) - 0.3, [0.42, 0.36], 0.6, mv([0, 0.3, 0], box([0.36, 0.26, 0.3], 0.03)), step=0.03, wears=0.3))
    return {"id": id, "category": "building", "tags": ["building", "solid", "backdrop"], "size": [w + 0.8, h + 2.4, d + 0.8 + 3.4], "parts": ps}

def street_tree():
    trunk = {"t": "taper", "top": 0.45, "of": mv([0, 1.5, 0], cyl(0.2, 1.5))}
    can = {"t": "noise", "amp": 0.3, "freq": 1.0, "seed": 9, "of": uni([mv([0, 3.4, 0], {"t": "sphere", "r": 1.5}), mv([0.9, 3.0, 0.4], {"t": "sphere", "r": 1.1}), mv([-0.8, 3.3, -0.4], {"t": "sphere", "r": 1.2}), mv([0.1, 4.2, -0.3], {"t": "sphere", "r": 1.0}), mv([-0.2, 2.8, 0.9], {"t": "sphere", "r": 1.0})], 0.5)}
    return {"id": "street_tree", "category": "street", "tags": ["street", "tree", "solid"], "size": [3.6, 5.4, 3.6],
            "parts": [part("trunk", "wood", [0, 0, 0], [0.3, 0.3], 3.2, trunk, step=0.04, solid=True, wears=0.8),
                      part("canopy", "foliage", [0, 0, 0], [1.8, 1.8], 5.3, can, step=0.1, max_tris=30000)]}

def planter():
    return {"id": "planter", "category": "street", "tags": ["street", "plant", "solid"], "size": [1.4, 1.1, 0.7],
            "parts": [part("box", "concrete", [0, 0, 0], [0.7, 0.35], 0.5, mv([0, 0.25, 0], sub(box([0.7, 0.25, 0.35], 0.03), [mv([0, 0.15, 0], box([0.62, 0.2, 0.27]))])), step=0.03, solid=True, wears=0.5),
                      part("bush", "foliage", [0, 0.35, 0], [0.62, 0.3], 0.7, {"t": "noise", "amp": 0.08, "freq": 4.0, "seed": 3, "of": uni([mv([-0.25, 0.3, 0], {"t": "ellipsoid", "radii": [0.38, 0.3, 0.26]}), mv([0.25, 0.28, 0], {"t": "ellipsoid", "radii": [0.34, 0.28, 0.25]})], 0.1)}, step=0.03)]}

def crates():
    c = lambda x, y, z, k: mv([x, y, z], box([k, k, k], 0.03))
    return {"id": "crate_stack", "category": "street", "tags": ["street", "prop", "solid"], "size": [1.6, 1.0, 1.0],
            "parts": [part("crates", "wood", [0, 0, 0], [0.8, 0.5], 1.0, uni([c(-0.35, 0.25, 0, 0.25), c(0.25, 0.25, 0.05, 0.25), c(-0.05, 0.75, 0.0, 0.25)]), step=0.02, solid=True, wears=0.7)]}

def barrier():
    return {"id": "barrier", "category": "street", "tags": ["street", "prop", "solid"], "size": [2.0, 1.1, 0.5],
            "parts": [part("rail", "paint_primary", [0, 0.3, 0], [1.0, 0.25], 0.8, uni([mv([0, 0.6, 0], box([1.0, 0.1, 0.03], 0.01)), mv([0, 0.35, 0], box([1.0, 0.1, 0.03], 0.01))]), step=0.02),
                      part("legs", "metal", [0, 0, 0], [1.0, 0.25], 0.9, mir(mv([0.9, 0.45, 0], uni([box([0.03, 0.45, 0.03], 0.005), mv([0, -0.43, 0.15], box([0.03, 0.02, 0.15])), mv([0, -0.43, -0.15], box([0.03, 0.02, 0.15]))]))), step=0.015, solid=True, wears=0.2)]}

def L(c, s=None, g=0.0):
    d = {"color": c}
    if s: d["surface"] = s
    if g: d["glow"] = g
    return d
STYLES = [
 {"id": "street_realistic", "name": "Street, late afternoon (realistic)", "wear": 0.012, "hour": 17.2, "air": 1.5,
  "ground": {"color": [0.17, 0.17, 0.18], "patch": [0.27, 0.26, 0.25], "rough": 0.72, "scan": "paving"},
  "roles": {"wood": L([0.8, 0.62, 0.42], "wood"), "grip": L([0.12, 0.12, 0.13], "rubber"), "metal": L([0.9, 0.92, 0.95], "metal"), "rubber": L([1.0, 0.95, 0.82], "rubber"),
            "concrete": L([1.0, 0.97, 0.95], "brick"), "plastic": L([0.3, 0.32, 0.36], "rubber"), "paint_primary": L([0.85, 0.16, 0.12], "paint"), "paint_accent": L([1.0, 0.55, 0.1], "paint"), "glow": L([1.0, 0.8, 0.52], None, 2.6), "glass": L([0.09, 0.12, 0.16], "glossy"), "window_lit": L([1.0, 0.76, 0.42], None, 0.7), "trim": L([0.9, 0.88, 0.82], "plaster"), "foliage": L([0.45, 0.62, 0.3], "leaf")}},
 {"id": "toy_cartoon", "name": "Toy plaza (cartoon)", "wear": 0.0, "hour": 12.0, "air": 0.5,
  "ground": {"color": [0.55, 0.78, 0.62], "patch": [0.66, 0.88, 0.72], "rough": 0.9, "scan": "gravel"},
  "roles": {"wood": L([0.1, 0.78, 0.85], "glossy"), "grip": L([0.3, 0.25, 0.7], "rubber"), "metal": L([0.86, 0.88, 0.95], "glossy"), "rubber": L([1.0, 0.4, 0.62], "rubber"),
            "concrete": L([1.0, 0.88, 0.62], "concrete"), "plastic": L([0.5, 0.35, 0.95], "glossy"), "paint_primary": L([1.0, 0.3, 0.3], "glossy"), "paint_accent": L([1.0, 0.7, 0.1], "glossy"), "glow": L([1.0, 0.95, 0.5], None, 1.6), "glass": L([0.55, 0.82, 1.0], "glossy"), "window_lit": L([1.0, 0.95, 0.45], None, 1.1), "trim": L([1.0, 1.0, 0.95], "concrete"), "foliage": L([0.3, 0.85, 0.35], "glossy")}},
 {"id": "night_neon", "name": "Neon dusk (stylised; true night needs emissive lighting)", "wear": 0.004, "hour": 17.9, "air": 1.6,
  "ground": {"color": [0.06, 0.065, 0.09], "patch": [0.12, 0.13, 0.18], "rough": 0.15},
  "roles": {"wood": L([0.2, 0.16, 0.34], "wood"), "grip": L([0.04, 0.04, 0.06], "rubber"), "metal": L([0.28, 0.32, 0.45], "glossy"), "rubber": L([0.1, 0.9, 1.0], None, 1.8),
            "concrete": L([0.3, 0.3, 0.45], "concrete"), "plastic": L([0.12, 0.1, 0.2], "glossy"), "paint_primary": L([1.0, 0.1, 0.55], None, 2.2), "paint_accent": L([0.1, 0.95, 1.0], None, 2.2), "glow": L([1.0, 0.45, 0.8], None, 3.0), "glass": L([0.03, 0.05, 0.1], "glossy"), "window_lit": L([0.1, 0.9, 1.0], None, 2.2), "trim": L([0.45, 0.45, 0.6], "concrete"), "foliage": L([0.1, 0.4, 0.45], "leaf")}},
]
if __name__ == "__main__":
    A = [skateboard(), quarter_pipe(), grind_rail(), bench(), street_lamp(), ledge(), traffic_cone(), trash_can(), street_tree(), planter(), crates(), barrier(), building('building_tall', 10, 18, 8, 4, 5), building('building_mid', 14, 11, 8, 6, 3), building('building_low', 12, 7, 7, 4, 2, seed=9, keep=0.55)]
    json.dump(A, open(os.path.join(D, "assets.json"), "w"), indent=1)
    json.dump(STYLES, open(os.path.join(D, "styles.json"), "w"), indent=1)
    print(len(A), "assets,", len(STYLES), "styles")
