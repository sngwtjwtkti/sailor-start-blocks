#!/usr/bin/env python3
"""Fetch CC0 photoscanned models from Poly Haven and bake them into the engine's `.prop` files (src/prop.rs).

  bake_props.py props.json --cache /tmp/ph --out ../../engine-core/assets/props [id ...]

File: 'SPRP', u32 version 1, u32 header bytes, header JSON {name, source, lods:[{verts,tris}], materials:[{cut}], size, hull, images:[bytes...]}, then for each level of detail
verts * 28 B (pos f32x3, normal i16x3, tangent i16x3, tangent sign i8, material u8 -> see V) and tris * 3 * u32, then two JPEG/PNG per material: colour (+ alpha PNG when cut) and
surface (normal x, normal y, roughness, occlusion packed as two JPEGs side by side is avoided: normal.xy + roughness in RGB, occlusion + metal in the colour-size ARM picture)."""
import argparse, glob, io, json, os, struct, subprocess, sys
import cv2, numpy as np, meshoptimizer as mo
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.spatial import ConvexHull, cKDTree
V = np.dtype([('p', '<f4', 3), ('n', '<i2', 3), ('t', '<i2', 3), ('s', 'i1'), ('m', 'u1'), ('uv', '<f2', 2), ('w', 'u1'), ('_', 'u1', 3)])

def get(url, path):
    if not os.path.exists(path) or os.path.getsize(path) == 0:
        os.makedirs(os.path.dirname(path), exist_ok=True); subprocess.run(['curl', '-sSfL', '--retry', '4', '-o', path + '.part', url], check=True); os.replace(path + '.part', path)
    return path

def fetch(asset, cache, res):
    d = f'{cache}/{asset}'; info = json.load(open(get(f'https://api.polyhaven.com/files/{asset}', f'{d}/files.json'))); g = info['gltf'][res]['gltf']
    main = get(g['url'], f'{d}/{asset}_{res}.gltf'); [get(v['url'], f'{d}/{k}') for k, v in g['include'].items()]
    alpha = {}
    for k, v in info.items():
        if 'alpha' in k.lower() and isinstance(v, dict): f = v[res].get('png') or v[res].get('jpg'); alpha[k.lower().replace('alpha', '').strip('_')] = get(f['url'], f'{d}/{k}_{res}.' + f['url'].rsplit('.', 1)[1])
    return d, json.load(open(main)), alpha

def load(d, g):
    """-> list of pieces (node name, material index, pos, nrm, uv, tris) in world space."""
    bufs = [np.fromfile(f"{d}/{b['uri']}", np.uint8) for b in g['buffers']]; T = {5120: 'i1', 5121: 'u1', 5122: '<i2', 5123: '<u2', 5125: '<u4', 5126: '<f4'}; N = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}
    def acc(i):
        a = g['accessors'][i]; v = g['bufferViews'][a['bufferView']]; dt = np.dtype(T[a['componentType']]); n = N[a['type']]; o = v.get('byteOffset', 0) + a.get('byteOffset', 0); st = v.get('byteStride', 0) or dt.itemsize * n
        raw = np.lib.stride_tricks.as_strided(bufs[v['buffer']][o:], (a['count'], dt.itemsize * n), (st, 1)).copy(); r = raw.view(dt).reshape(a['count'], n); return r.astype(np.float32) / np.iinfo(dt).max if a.get('normalized') else r
    out = []
    def mat(n):
        if 'matrix' in n: return np.array(n['matrix']).reshape(4, 4).T
        m = np.eye(4); q = n.get('rotation', [0, 0, 0, 1]); x, y, z, w = q; R = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)], [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)], [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)]])
        m[:3, :3] = R * np.array(n.get('scale', [1, 1, 1])); m[:3, 3] = n.get('translation', [0, 0, 0]); return m
    def walk(i, M, top):
        n = g['nodes'][i]; W = M @ mat(n); top = top or n.get('name', str(i))
        if 'mesh' in n:
            for p in g['meshes'][n['mesh']]['primitives']:
                a = p['attributes']; pos = acc(a['POSITION']).astype(np.float64) @ W[:3, :3].T + W[:3, 3]; nr = acc(a['NORMAL']) @ np.linalg.inv(W[:3, :3]); nr /= np.maximum(np.linalg.norm(nr, axis=1, keepdims=True), 1e-9)
                t = acc(p['indices']).reshape(-1, 3).astype(np.uint32); t = t[:, ::-1] if np.linalg.det(W[:3, :3]) < 0 else t; out.append((n.get('name', top), p.get('material', 0), pos.astype(np.float32), nr.astype(np.float32), acc(a['TEXCOORD_0']).astype(np.float32), t))
        for c in n.get('children', []): walk(c, W, top)
    for r in g['scenes'][g.get('scene', 0)]['nodes']: walk(r, np.eye(4), None)
    return out

def merge(ps):
    o = 0; P, N, U, Ti = [], [], [], []
    for p in ps: P.append(p[2]); N.append(p[3]); U.append(p[4]); Ti.append(p[5] + o); o += len(p[2])
    return [np.concatenate(x) for x in (P, N, U, Ti)]

def compact(p, n, u, t): k, i = np.unique(t, return_inverse=True); return p[k], n[k], u[k], i.reshape(-1, 3).astype(np.uint32)

def weld(p, n, u, t):
    """Exporters split every face of some scans; joining identical corners lets the simplifier see a connected surface."""
    key = np.c_[np.round(p * 2e4), np.round(n * 24), np.round(u * 4096)].astype(np.int64); _, k, i = np.unique(key, axis=0, return_index=True, return_inverse=True); return p[k], n[k], u[k], i.reshape(-1)[t].astype(np.uint32)

def reduce(p, attr, w, idx, want, err, _C=__import__('ctypes')):
    """meshopt_simplifyWithAttributes: the package's own wrapper declares its argument types wrongly, so call the library itself."""
    from meshoptimizer.simplifier import lib; f = lib.meshopt_simplifyWithAttributes; f.restype = _C.c_size_t; z, P = _C.c_size_t, _C.c_void_p
    f.argtypes = [P, P, z, P, z, z, P, z, P, z, P, z, _C.c_float, _C.c_uint, P]; dst = np.zeros(len(idx), np.uint32); p = np.ascontiguousarray(p, np.float32); attr = np.ascontiguousarray(attr, np.float32); w = np.asarray(w, np.float32); idx = np.ascontiguousarray(idx)
    k = f(dst.ctypes.data, idx.ctypes.data, len(idx), p.ctypes.data, len(p), 12, attr.ctypes.data, attr.shape[1] * 4, w.ctypes.data, len(w), None, want * 3, err, 0, None); return dst[:k].copy()

def simplify(p, n, u, t, want, uvw=1.0):
    if len(t) <= want: return p, n, u, t
    p, n, u, t = compact(*weld(p, n, u, t)); idx = t.ravel().astype(np.uint32)
    for flags, err in ((0, 0.02), (0, 0.2), (0, 1.0)):
        r = reduce(p, np.c_[n, u], [0.5, 0.5, 0.5, uvw, uvw], idx, want, err); k = len(r)
        if k <= want * 3.6: break
    if len(r) > want * 4.5: dst = np.zeros(len(idx), np.uint32); k = mo.simplify_sloppy(dst, r.copy(), np.ascontiguousarray(p), target_index_count=want * 3, target_error=1.0); r = dst[:k] if k > 30 else r
    return compact(p, n, u, r.reshape(-1, 3))

def thin(p, n, u, t, want, rng):
    """Leaves: keep a share of the leaf cards and enlarge the kept ones, so the crown stays as full with far fewer triangles."""
    if len(t) <= want: return p, n, u, t
    q = np.round(p * 1e5).astype(np.int64); _, lab = np.unique(q, axis=0, return_inverse=True); lab = lab.ravel(); tl = lab[t]; m = lab.max() + 1
    _, c = connected_components(coo_matrix((np.ones(len(t) * 2), (np.r_[tl[:, 0], tl[:, 0]], np.r_[tl[:, 1], tl[:, 2]])), shape=(m, m)), directed=False); ct = c[tl[:, 0]]; nc = c.max() + 1
    f = want / len(t); keep = rng.random(nc) < f; r = t[keep[ct]]
    if len(r) < 12: return simplify(p, n, u, t, want)
    cv = c[lab]; cnt = np.bincount(cv, minlength=nc)[:, None]; cen = np.stack([np.bincount(cv, p[:, k], nc) for k in range(3)], 1) / np.maximum(cnt, 1); s = min(f ** -0.5, 4.2) ** 0.86; return compact(cen[cv] + (p - cen[cv]) * s, n, u, r)

def tangents(p, n, u, t):
    e1, e2 = p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]]; d1, d2 = u[t[:, 1]] - u[t[:, 0]], u[t[:, 2]] - u[t[:, 0]]; det = d1[:, 0] * d2[:, 1] - d2[:, 0] * d1[:, 1]; r = np.where(np.abs(det) > 1e-12, 1 / np.where(det == 0, 1, det), 0)[:, None]
    tu = (e1 * d2[:, 1:] - e2 * d1[:, 1:]) * r; tv = (e2 * d1[:, :1] - e1 * d2[:, :1]) * r; T = np.zeros_like(p); B = np.zeros_like(p)
    for k in range(3): np.add.at(T, t[:, k], tu / np.maximum(np.linalg.norm(tu, axis=1, keepdims=True), 1e-9)); np.add.at(B, t[:, k], tv / np.maximum(np.linalg.norm(tv, axis=1, keepdims=True), 1e-9))
    T -= n * (T * n).sum(1, keepdims=True); l = np.linalg.norm(T, axis=1, keepdims=True); alt = np.cross(n, [0.0, 1, 0.01]); T = np.where(l > 1e-6, T / np.maximum(l, 1e-9), alt / np.maximum(np.linalg.norm(alt, axis=1, keepdims=True), 1e-9)); return T, np.where((np.cross(n, T) * B).sum(1) < 0, -1, 1)

def pic(path, size, gray=False):
    i = cv2.imread(path, cv2.IMREAD_GRAYSCALE if gray else cv2.IMREAD_COLOR); return cv2.resize(i, (size, size), interpolation=cv2.INTER_AREA)

def build(pieces, b):
    """Assemble a whole building from a 3 m facade kit: {wide, deep, floors} in modules, `door` and `fronts` = the wall modules to cycle through. Outside is +z in the kit."""
    kit = {}; [kit.setdefault(p[0], []).append(p) for p in pieces]; rng = np.random.default_rng(b.get('seed', 1)); out = []
    lo = lambda n: np.min([p[2].min(0) for p in kit[n]], 0)
    W, D, F = b['wide'], b['deep'], b['floors']; G = 0.75; sides = [(W, 0.0, np.array([-1.5 * W, 0, 1.5 * D])), (D, 90.0, np.array([1.5 * W, 0, 1.5 * D])), (W, 180.0, np.array([1.5 * W, 0, -1.5 * D])), (D, 270.0, np.array([-1.5 * W, 0, -1.5 * D]))]
    def put(n, origin, x, y, side):
        _, deg, c = side; t = np.radians(deg); R = np.array([[np.cos(t), 0, np.sin(t)], [0, 1, 0], [-np.sin(t), 0, np.cos(t)]])
        for p in kit[n]: q = (p[2] - origin + [x, y, 0]) @ R.T + c; out.append((n, p[1], q.astype(np.float32), (p[3] @ R.T).astype(np.float32), p[4], p[5]))
    for si, sd in enumerate(sides):
        style = [b['fronts'][(k + si) % len(b['fronts'])] for k in range(sd[0])]
        for k in range(sd[0]):
            x = 3.0 * k; o = lo(b['base']); [put(b['base'], np.array([o[0], o[1], 0]), x, -0.74 * q, sd) for q in range(3)]   # foundations reach below ground, for slopes
            for f in range(F):
                y = G + 3.0 * f; lvl = min(f + 1, 3); door = f == 0 and si in b.get('doors', [0]) and k == sd[0] // 2
                n = b['door'] if door else f"wall_window_{style[k]}_0{lvl}"; o = lo(n); og = np.array([o[0], round(o[1] / 4) * 4.0, 0]); put(n, og, x, y, sd); fill = n.replace('wall_', ''); put(fill, og, x, y, sd)
                if f == 0 or f == F - 1: c = lo(b['band']); put(b['band'], np.array([c[0], c[1], 0]), x, y + 2.8, sd)
            c = lo(b['crown']); put(b['crown'], np.array([c[0], c[1], 0]), x, G + 3.0 * F, sd)
    glass = next(p[1] for p in pieces if p[1] == b['glass'])           # one dark pane behind every window of a side: rooms are not modelled
    for si, (n, deg, c) in enumerate(sides):
        w0, w1, y0, y1 = 0.3, 3.0 * n - 0.3, G, G + 3.0 * F - 0.1; kit['pane'] = [('pane', glass, np.float32([[w0, y0, 0], [w1, y0, 0], [w1, y1, 0], [w0, y1, 0]]), np.tile(np.float32([0, 0, 1]), (4, 1)), np.float32([[.1, .9], [.9, .9], [.9, .1], [.1, .1]]), np.uint32([[0, 1, 2], [0, 2, 3]]))]; put('pane', np.array([0, 0, 0.32]), 0, 0, (n, deg, c))
    wall = next(p for p in kit[b['door']]); h = G + 3.0 * F + 0.05; w, d = 1.5 * W, 1.5 * D; rp = np.array([[-w, h, -d], [w, h, -d], [w, h, d], [-w, h, d]], np.float32); out.append(('roof', b.get('roof', wall[1]), rp, np.tile(np.float32([0, 1, 0]), (4, 1)), (rp[:, [0, 2]] / 3).astype(np.float32), np.uint32([[0, 2, 1], [0, 3, 2]])))
    return out

def bake_ground(name, r, a):
    """Four ground scans (grass, soil, rock, snow) as the materials of a tiny quad. Colour alpha holds the height, so layers meet stone by stone instead of cross-fading."""
    blobs, size = [], r.get('tex', 1024); q = [cv2.IMWRITE_JPEG_QUALITY, r.get('q', 88)]; src = []
    for t in r['ground']:
        d = f'{a.cache}/{t}'; info = json.load(open(get(f'https://api.polyhaven.com/files/{t}', f'{d}/files.json'))); low = {k.lower(): v for k, v in info.items()}; src.append(t)
        f = lambda *ks: next(pic(get(low[k]['1k']['jpg']['url'], f'{d}/{k}_1k.jpg'), size) for k in ks if k in low and '1k' in low[k]); col, nr, rough, ao, dp = f('diffuse', 'diff', 'col_01', 'coll1', 'col_1', 'col1'), f('nor_gl'), f('rough'), f('ao'), f('displacement', 'disp')
        h = dp[:, :, 0].astype(np.float32); h = np.clip((h - np.percentile(h, 2)) / max(np.ptp(np.percentile(h, [2, 98])), 1) * 255, 0, 255).astype(np.uint8)
        blobs += [cv2.imencode('.jpg', x, q)[1].tobytes() for x in (col, np.dstack([rough[:, :, 1], nr[:, :, 1], nr[:, :, 2]]), np.dstack([np.zeros_like(h), h, ao[:, :, 2]]))]
    v = np.zeros(4, V); v['p'] = [[-1, 0, -1], [1, 0, -1], [1, 0, 1], [-1, 0, 1]]; v['n'][:, 1] = 32767; v['t'][:, 0] = 32767; v['s'] = 1; t = np.array([[0, 2, 1], [0, 3, 2]], '<u4')
    hdr = json.dumps({'name': name, 'source': 'Poly Haven ' + ', '.join(src) + ' (CC0)', 'lods': [{'verts': 4, 'tris': 2}], 'materials': [{'cut': False}] * len(src), 'lo': [-1, 0, -1], 'hi': [1, 0, 1], 'hull': v['p'].tolist(), 'stem': None, 'images': [len(b) for b in blobs]}).encode()
    open(f'{a.out}/{name}.prop', 'wb').write(b'SPRP' + struct.pack('<II', 1, len(hdr)) + hdr + v.tobytes() + t.tobytes() + b''.join(blobs)); print(f"{name:16} {src} {os.path.getsize(f'{a.out}/{name}.prop') / 1e6:.2f} MB", flush=True)

def bake(name, r, a):
    if 'ground' in r: return bake_ground(name, r, a)
    res = r.get('res', '1k'); d, g, alpha = fetch(r['asset'], a.cache, res); pieces = load(d, g); rng = np.random.default_rng(7)
    if r.get('pick'): pieces = [p for p in pieces if any(k in p[0] for k in r['pick'])]
    if r.get('drop'): pieces = [p for p in pieces if not any(k in p[0] for k in r['drop'])]
    if r.get('build'): pieces = build(pieces, r['build'])
    if a.list: print(r['asset'], sorted({(p[0], len(p[5])) for p in pieces})[:40]); return
    assert pieces, 'nothing picked'
    if r.get('turn'):                                                # quarter turns so that every ship and cannon points the same way (-z)
        an = np.radians(r['turn']); T = np.array([[np.cos(an), 0, np.sin(an)], [0, 1, 0], [-np.sin(an), 0, np.cos(an)]], np.float32); pieces = [(p[0], p[1], p[2] @ T.T, p[3] @ T.T, *p[4:]) for p in pieces]
    allp = np.concatenate([p[2] for p in pieces]); lo, hi = allp.min(0), allp.max(0); lo[1] = 0.0 if r.get('build') else lo[1]; c = (lo + hi) / 2; stem = None
    if r.get('tree'): b = allp[allp[:, 1] < lo[1] + 0.06 * (hi[1] - lo[1])]; c[[0, 2]] = np.median(b[:, [0, 2]], 0); stem = float(np.percentile(np.linalg.norm(b[:, [0, 2]] - c[[0, 2]], axis=1), 60))
    s = r['height'] / (hi[1] - lo[1]) if 'height' in r else r.get('scale', 1.0); H = (hi[1] - lo[1]) * s; off = np.array([c[0], lo[1], c[2]], np.float32)
    mats = sorted({p[1] for p in pieces}); groups = []
    for m in mats:
        P, N, U, Ti = merge([p for p in pieces if p[1] == m]); mt = g['materials'][m]; nm = mt['name'].lower(); al = None
        for k, f in alpha.items():
            if (k and k in nm) or (not k and len(alpha) == 1 and len(mats) == 1): al = f
        if r.get('build') or r.get('solid'): al = None                                 # window glass is drawn solid and shiny
        elif al is None and alpha and any(w in nm for w in ('lea', 'twig', 'foliage', 'flower', 'petal')): al = list(alpha.values())[0]
        groups.append([(P - off) * s, N, U, Ti, al, mt])
    tris = np.array([len(x[3]) for x in groups], float); leafy = np.array([x[4] is not None for x in groups]); lods = []
    for want in r['tris']:
        share = tris.copy(); share = np.minimum(tris, want * share ** 0.7 / (share ** 0.7).sum())
        if leafy.any() and not leafy.all(): share = np.where(leafy, want * 0.7 * tris / tris[leafy].sum(), want * 0.3 * tris ** 0.7 / (tris[~leafy] ** 0.7).sum())
        if r.get('build'):                                            # walls are flat and need next to nothing; window frames and doors need all they have
            flat = np.array([any(k in x[5]['name'].lower() for k in ('plaster', 'facade_brick')) and 'door' not in x[5]['name'].lower() for x in groups]); share = np.where(flat, np.minimum(tris, want * 0.12), np.minimum(tris, (want * 0.9) * tris / max(tris[~flat].sum(), 1)))
        rows, ts, o = [], [], 0
        for k, (P, N, U, Ti, al, _) in enumerate(groups):
            n = int(max(share[k], 24)); p, nn, u, t = (thin(P, N, U, Ti, n, rng) if al and not r.get('rigid') else simplify(P, N, U, Ti, n, 6.0 if r.get('build') else 1.0)); tg, sg = tangents(p, nn, u, t)
            u = u - np.floor(u.min(0)); rec = np.zeros(len(p), V); rec['p'] = p; rec['n'] = np.clip(nn * 32767, -32767, 32767); rec['t'] = np.clip(tg * 32767, -32767, 32767); rec['s'] = sg; rec['m'] = k; rec['uv'] = u
            if r.get('wind'): h = np.clip(p[:, 1] / H, 0, 1); rec['w'] = np.clip((h ** 1.6 * 0.35 + (0.65 * np.clip(h * 2, 0, 1) if al else 0)) * 255 * r['wind'], 0, 255)
            rows.append(rec); ts.append(t + o); o += len(p)
        lods.append((np.concatenate(rows), np.concatenate(ts)))
    size = r.get('tex', 1024); blobs = []
    for P, N, U, Ti, al, mt in groups:
        pb = mt['pbrMetallicRoughness']; im = lambda t: f"{d}/{g['images'][g['textures'][t['index']]['source']]['uri']}"; col = pic(im(pb['baseColorTexture']), size); arm = pic(im(pb['metallicRoughnessTexture']), size) if 'metallicRoughnessTexture' in pb else np.full((size, size, 3), (0, 180, 255), np.uint8)
        if arm[:, :, 2].max() < 90 or np.percentile(arm[:, :, 2], 90) < 12: arm[:, :, 2] = 255   # some scans ship an empty occlusion channel: that would switch off all indirect light
        nr = pic(im(mt['normalTexture']), size) if 'normalTexture' in mt else np.full((size, size, 3), (255, 128, 128), np.uint8)
        if r.get('tint'): col = np.clip(col * np.array(r['tint'][::-1]), 0, 255).astype(np.uint8)
        fourth = arm[:, :, 0]                                       # metal, or the cut-out mask of leaves
        if al:
            fourth = pic(al, size, True); m = fourth > 100; bl = cv2.GaussianBlur(np.dstack([col * m[:, :, None], m * np.uint8(255)]).astype(np.float32), (0, 0), 6); col = np.where(m[:, :, None], col, np.clip(bl[:, :, :3] / np.maximum(bl[:, :, 3:] / 255, 0.02), 0, 255)).astype(np.uint8)
        surf = np.dstack([arm[:, :, 1], nr[:, :, 1], nr[:, :, 2]])   # BGR -> R = normal x, G = normal y, B = roughness
        q = [cv2.IMWRITE_JPEG_QUALITY, r.get('q', 86)]; blobs += [cv2.imencode('.jpg', x, q)[1].tobytes() for x in (col, surf, np.dstack([np.zeros_like(fourth), fourth, arm[:, :, 2]]))]
    hv = lods[0][0]['p']; hv = hv if len(hv) < 20000 else hv[rng.choice(len(hv), 20000, False)]; hull = hv[ConvexHull(hv).vertices]
    dirs = np.array([[x, y, z] for x in (-1, 0, 1) for y in (-1, 0, 1) for z in (-1, 0, 1) if (x, y, z) != (0, 0, 0)], float); dirs = np.r_[dirs, [[x, -6, z] for x in (-1, 1) for z in (-1, 1)]]; must = np.unique([np.argmax(hull @ d) for d in dirs])   # never lose an outermost point: things stand on them
    hull = np.r_[hull[must], np.delete(hull, must, 0)]; m = len(must)
    while len(hull) > max(28, m): dd = cKDTree(hull).query(hull, 2)[0][:, 1]; dd[:m] = 9e9; hull = np.delete(hull, dd.argmin(), 0)
    lo2, hi2 = lods[0][0]['p'].min(0), lods[0][0]['p'].max(0)
    hdr = json.dumps({'name': name, 'source': f"Poly Haven {r['asset']} (CC0)", 'lods': [{'verts': len(v), 'tris': len(t)} for v, t in lods], 'materials': [{'cut': x[4] is not None} for x in groups], 'lo': lo2.round(4).tolist(), 'hi': hi2.round(4).tolist(),
                      'hull': hull.round(4).tolist(), 'stem': float(stem * s) if stem else None, 'images': [len(b) for b in blobs]}).encode()
    os.makedirs(a.out, exist_ok=True); open(f'{a.out}/{name}.prop', 'wb').write(b'SPRP' + struct.pack('<II', 1, len(hdr)) + hdr + b''.join(v.tobytes() + t.astype('<u4').tobytes() for v, t in lods) + b''.join(blobs))
    print(f"{name:16} {[len(t) for _, t in lods]} tris, {len(groups)} materials{' (leaves)' if leafy.any() else ''}, {np.round(hi2 - lo2, 2)} m, {os.path.getsize(f'{a.out}/{name}.prop') / 1e6:.2f} MB", flush=True)

if __name__ == '__main__':
    ap = argparse.ArgumentParser(); ap.add_argument('recipe'); ap.add_argument('--cache', default='/tmp/ph'); ap.add_argument('--out', default=os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../engine-core/assets/props')); ap.add_argument('--list', action='store_true'); ap.add_argument('only', nargs='*'); a = ap.parse_args()
    for k, r in json.load(open(a.recipe)).items():
        if a.only and k not in a.only: continue
        try: bake(k, r, a)
        except Exception as e: print(f'{k}: FAILED {type(e).__name__} {e}', flush=True)
