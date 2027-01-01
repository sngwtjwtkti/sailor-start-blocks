#!/usr/bin/env python3
"""Bake one game-ready Sailor actor: CC0 MakeHuman/MPFB2 body + gate-passed draped garments + CC0 hair, brows, lashes, eyes, shoes
-> a single skinned mesh with per-vertex painted colour (`.actor`), which src/actor.rs loads into any game.

  bake_actor.py recipe.json --mpfb <anny>/src/anny/data/mpfb2 --assets <assets-mh> --drapes <dir with cloth-N> --out ava.actor

File: magic 'SACT', u32 version, u32 header bytes, header JSON {bones:[{name,parent,head}], verts, tris, parts}, then
verts * 36 B (pos f32x3, normal i16x3, region i8 + pad, paint i16x4, joints u8x4, weights u8x4) and tris * 3 * u32.
Coordinates: metres, Y up, feet at 0, facing -Z (the runtime's convention)."""
import argparse, gzip, json, struct, sys
import numpy as np, cv2
from scipy.spatial import cKDTree
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
HAIR, SKIN, CLOTH, TROUSER, SHOE = -1, 0, 1, 2, 3
HEIGHT = 1.7199                      # the height the garments were cut and draped for

def lin(hexs):
    c = np.array([int(hexs[i:i+2], 16) for i in (1, 3, 5)]) / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
def srgb2lin(c): return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
def smoothstep(a, b, x): t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)

def read_obj(path, group=None):
    v, vt, tris, on = [], [], [], group is None
    for l in open(path):
        w = l.split()
        if not w: continue
        if w[0] == 'v': v.append([float(x) for x in w[1:4]])
        elif w[0] == 'vt': vt.append([float(x) for x in w[1:3]])
        elif w[0] == 'g' and group: on = w[1] == group
        elif w[0] == 'f' and on:
            c = [(int(s.split('/')[0]) - 1, int(s.split('/')[1]) - 1 if '/' in s and s.split('/')[1] else 0) for s in w[1:]]
            tris += [[c[0], c[k], c[k + 1]] for k in range(1, len(c) - 1)]
    return np.array(v), np.array(vt if vt else [[0, 0]]), np.array(tris)     # tris: T x 3 x (v, vt)

def read_mhclo(path):
    binds, scale, inv = [], [None] * 3, False
    for l in open(path):
        w = l.split()
        if not w or w[0][0] == '#': continue
        if inv and w[0][0].isalpha():
            if w[0] == 'delete_verts' or w[0] == 'weights': break
            continue
        if inv: binds.append(w); continue
        if w[0] in ('x_scale', 'y_scale', 'z_scale'): scale['xyz'.index(w[0][0])] = (int(w[1]), int(w[2]), float(w[3]))
        if w[0] == 'verts': inv = True
    return binds, scale
def fit(path, base):
    binds, scale = read_mhclo(path)
    s = np.array([abs(base[c[0]][k] - base[c[1]][k]) / c[2] if c else 1.0 for k, c in enumerate(scale)])
    return np.array([base[int(b[0])] if len(b) == 1 else sum(base[int(b[k])] * float(b[3 + k]) for k in range(3)) + np.array([float(x) for x in b[6:9]]) * s for b in binds])

def normals(p, t):
    n = np.zeros_like(p); f = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
    for k in range(3): np.add.at(n, t[:, k], f)
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)

def sample(img, uv):
    h, w = img.shape[:2]; x = (uv[:, 0] % 1.0) * w - 0.5; y = (1 - uv[:, 1] % 1.0) * h - 0.5
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int); fx, fy = (x - x0)[:, None], (y - y0)[:, None]; g = lambda X, Y: img[Y % h, X % w].astype(float)
    return (g(x0, y0) * (1 - fx) + g(x0 + 1, y0) * fx) * (1 - fy) + (g(x0, y0 + 1) * (1 - fx) + g(x0 + 1, y0 + 1) * fx) * fy
def load_rgba(path):
    i = cv2.imread(path, cv2.IMREAD_UNCHANGED)
    if i is None: sys.exit(f'cannot read {path}')
    if i.shape[2] == 3: i = np.dstack([i, np.full(i.shape[:2], 255, np.uint8)])
    return i[:, :, [2, 1, 0, 3]]

def subdivide(attrs, t, edge):
    """Split the longest edges until every edge of `attrs[0]` is under `edge`; attributes interpolate linearly."""
    for _ in range(9):
        p = attrs[0]; e = np.stack([np.linalg.norm(p[t[:, k]] - p[t[:, (k + 1) % 3]], axis=1) for k in range(3)], 1)
        split = {}; E = np.sort(np.stack([t, np.roll(t, -1, 1)], 2), 2); long = e > edge
        if not long.any(): break
        keys = E[long]; uniq, inv = np.unique(keys, axis=0, return_inverse=True); base = len(p); inv = inv.reshape(-1)
        mid = np.full(e.shape, -1); mid[long] = base + inv
        attrs = [np.concatenate([a, (a[uniq[:, 0]] + a[uniq[:, 1]]) * 0.5]) for a in attrs]
        out = []; code = long @ np.array([1, 2, 4])
        for c in range(8):
            T, M = t[code == c], mid[code == c]
            if not len(T): continue
            a, b, d = T.T; x, y, z = M.T
            f = {0: [(a, b, d)], 1: [(a, x, d), (x, b, d)], 2: [(a, b, y), (a, y, d)], 4: [(a, b, z), (z, b, d)], 3: [(x, b, y), (a, x, y), (a, y, d)],
                 5: [(a, x, z), (x, b, z), (z, b, d)], 6: [(y, d, z), (a, b, y), (a, y, z)], 7: [(a, x, z), (x, b, y), (z, y, d), (x, y, z)]}[c]
            out += [np.stack(q, 1) for q in f]
        t = np.concatenate(out)
    return attrs, t

def split_uv(pos, vt, tris):
    u, inv = np.unique(tris.reshape(-1, 2), axis=0, return_inverse=True)
    return pos[u[:, 0]], vt[u[:, 1]], inv.reshape(-1, 3), u[:, 0]

class Out:
    def __init__(s): s.P = []; s.N = []; s.R = []; s.C = []; s.J = []; s.W = []; s.T = []; s.n = 0; s.parts = []
    def add(s, name, p, n, region, paint, jw, t):
        used, inv = np.unique(t, return_inverse=True); t = inv.reshape(-1, 3) + s.n
        s.P.append(p[used]); s.N.append(n[used]); s.R.append(np.full(len(used), region)); s.C.append(paint[used]); s.J.append(jw[0][used]); s.W.append(jw[1][used]); s.T.append(t)
        s.parts.append({'name': name, 'verts': int(len(used)), 'tris': int(len(t))}); s.n += len(used)

def main():
    ap = argparse.ArgumentParser(); ap.add_argument('recipe'); [ap.add_argument(x, required=True) for x in ('--mpfb', '--assets', '--drapes', '--out')]; a = ap.parse_args()
    R = json.load(open(a.recipe)); M = a.mpfb
    allv, vt, tris = read_obj(f'{M}/3dobjs/base.obj', 'body'); used = np.unique(tris[:, :, 0]); base0 = allv * 0.1
    lo, hi = base0[used].min(0), base0[used].max(0); s = HEIGHT / (hi[1] - lo[1]); c = (lo + hi) / 2
    norm = lambda p: (p - [c[0], lo[1], c[2]]) * s
    base = norm(base0)
    rig = json.load(open(f'{M}/rigs/standard/rig.game_engine.json')); wts = json.load(open(f'{M}/rigs/standard/weights.game_engine.json'))['weights']
    def depth(n): d = 0; p = rig[n]['parent']; 
    def dep(n): p = rig[n].get('parent'); return 0 if not p else 1 + dep(p)
    names = sorted(rig, key=lambda n: (dep(n), n)); ix = {n: i for i, n in enumerate(names)}
    joint = lambda n, k: norm(np.array([rig[n][k]['default_position'][0], rig[n][k]['default_position'][2], -rig[n][k]['default_position'][1]]))
    heads = np.array([joint(n, 'head') for n in names]); tails = np.array([joint(n, 'tail') for n in names])
    W = np.zeros((len(allv), len(names)))
    for bn, l in wts.items():
        for vi, w in l:
            if vi < len(allv): W[vi, ix[bn]] += w
    # Face identity: blend MakeHuman macro targets into the head only, so the sewn clothes keep the exact body they were draped on.
    neck, chin = heads[ix['neck_01']][1] + 0.02, heads[ix['head']][1] + 0.015
    d = np.zeros_like(base)
    for name, k in R.get('face', {}).items():
        for l in gzip.open(f'{M}/targets/{name}.target.gz', 'rt'):
            w = l.split()
            if len(w) == 4 and w[0] != '#': d[int(w[0])] += np.array([float(x) for x in w[1:]]) * 0.1 * s * k
    ring = used[np.abs(base[used, 1] - chin) < 0.02]; hm = smoothstep(neck, chin + 0.03, base[:, 1])[:, None] * (np.abs(base[:, :1]) < 0.16)
    base = base + (d - d[ring].mean(0)) * hm
    bt = tris[:, :, 0]; body_n = normals(base, bt); tree = cKDTree(base[used])
    L = coo_matrix((np.ones(len(bt) * 6), (np.r_[bt[:, 0], bt[:, 1], bt[:, 2], bt[:, 1], bt[:, 2], bt[:, 0]], np.r_[bt[:, 1], bt[:, 2], bt[:, 0], bt[:, 0], bt[:, 1], bt[:, 2]])), shape=(len(allv),) * 2).tocsr()
    def pack(w):
        j = np.argsort(-w, 1)[:, :4]; v = np.take_along_axis(w, j, 1); v /= np.maximum(v.sum(1, keepdims=True), 1e-9); return j, v
    def skin(p, k=8):
        dist, i = tree.query(p, k); q = 1 / (dist + 2e-3) ** 2; return (W[used][i] * q[:, :, None]).sum(1) / q.sum(1)[:, None]
    def rigid(n, b): w = np.zeros((n, len(names))); w[:, ix[b]] = 1; return pack(w)
    out = Out(); cover_p, cover_ok = [], []

    for gi, g in enumerate(R['garments']):
        p, uv, t = read_obj(f"{a.drapes}/{g['drape']}"); t = t[:, :, 0]
        # Sew for real: panels are separate meshes whose seam vertices sit within ~1 mm. Weld them so shading, skinning and hems are continuous.
        pr = cKDTree(p).query_pairs(0.0035, output_type='ndarray'); lab = connected_components(coo_matrix((np.ones(len(pr)), (pr[:, 0], pr[:, 1])), shape=(len(p),) * 2), directed=False)[1]
        cnt = np.bincount(lab); q = np.stack([np.bincount(lab, p[:, k]) / cnt for k in range(3)], 1); uv0t = t; t = lab[t]; good = (t[:, 0] != t[:, 1]) & (t[:, 1] != t[:, 2]) & (t[:, 0] != t[:, 2]); t = t[good]; uv0t = uv0t[good]
        e = np.sort(np.concatenate([t[:, [0, 1]], t[:, [1, 2]], t[:, [2, 0]]]), 1); ue, n_e = np.unique(e, axis=0, return_counts=True); hem = np.unique(ue[n_e == 1])
        # orient outward (panels can be wound either way): compare with the body surface normal below
        # each panel has its own winding: turn every triangle to face away from the body before normals are averaged across seams
        fn = np.cross(q[t[:, 1]] - q[t[:, 0]], q[t[:, 2]] - q[t[:, 0]]); mid = q[t].mean(1); _, bi = tree.query(mid, 12); away = body_n[used][bi].sum(1)
        pan = connected_components(coo_matrix((np.ones(len(uv0t) * 2), (np.r_[uv0t[:, 0], uv0t[:, 1]], np.r_[uv0t[:, 1], uv0t[:, 2]])), shape=(len(p),) * 2), directed=False)[1][uv0t[:, 0]]
        vote = np.bincount(pan, (fn * away).sum(1)); back = vote[pan] < 0; t[back] = t[back][:, ::-1]; n = normals(q, t)
        w = skin(q); A = coo_matrix((np.ones(len(ue) * 2), (np.r_[ue[:, 0], ue[:, 1]], np.r_[ue[:, 1], ue[:, 0]])), shape=(len(q),) * 2).tocsr(); deg = np.maximum(np.asarray(A.sum(1)), 1)
        for _ in range(6): w = 0.5 * w + 0.5 * (A @ w) / deg
        col = lin(g['color']); dh = cKDTree(q[hem]).query(q)[0] if len(hem) else np.full(len(q), 1.0)
        # Design detail on the cloth itself: a hem band with a stitch line, and occlusion in the folds from the cloth's own curvature.
        (q2, n2, w2, dh2), t2 = subdivide([q, n, w, dh[:, None]], t, g.get('edge', 0.011)); dh2 = dh2[:, 0]; n2 = normals(q2, t2)
        e2 = np.unique(np.sort(np.concatenate([t2[:, [0, 1]], t2[:, [1, 2]], t2[:, [2, 0]]]), 1), axis=0); A2 = coo_matrix((np.ones(len(e2) * 2), (np.r_[e2[:, 0], e2[:, 1]], np.r_[e2[:, 1], e2[:, 0]])), shape=(len(q2),) * 2).tocsr(); dg = np.maximum(np.asarray(A2.sum(1)), 1)
        m = q2.copy()
        for _ in range(12): m = (A2 @ m) / dg
        cav = np.clip(((m - q2) * n2).sum(1) / 0.006, -1, 1)
        for _ in range(3): cav = ((A2 @ cav[:, None]) / dg)[:, 0]
        band = 1 - 0.16 * (1 - smoothstep(0.014, 0.019, dh2)); stitch = 1 - 0.25 * np.exp(-((dh2 - 0.017) / 0.003) ** 2)
        k = (1 - 0.45 * np.clip(cav, 0, 1)) * band * stitch * (1 + 0.10 * np.clip(-cav, 0, 1))
        q2 = q2 + n2 * (0.0015 + 0.0015 * gi)
        out.add(g['name'], q2, n2, TROUSER if 'pant' in g['name'] or 'trouser' in g['name'] else CLOTH, np.c_[col * k[:, None], np.full(len(q2), g.get('rough', 0.85))], pack(w2), t2)
        cover_p.append(q2); cover_ok.append(dh2 > 0.022)

    for sh in R.get('shoes', []):
        d0 = f"{a.assets}/clothes/{sh['name']}"; p = fit(f"{d0}/{sh['name']}.mhclo", base); _, uv, t = read_obj(f"{d0}/{sh['name']}.obj"); sole = -p[:, 1].min()
        p2, u2, t2, src = split_uv(p, uv, t); n2 = normals(p, t[:, :, 0])[src]; w2 = skin(p2)
        (p2, u2, n2, w2), t2 = subdivide([p2, u2, n2, w2], t2, 0.009); c2 = srgb2lin(sample(load_rgba(f"{d0}/{sh['name']}_diffuse.png"), u2)[:, :3] / 255)
        if cover_p: cq = cKDTree(np.concatenate(cover_p)); dd, ci = cq.query(p2); under = (dd < 0.05) & (p2[:, 1] > np.concatenate(cover_p)[:, 1].min() + 0.012); out_drop = under[t2].all(1)
        else: out_drop = np.zeros(len(t2), bool)
        out.add('shoes', p2, n2 / np.linalg.norm(n2, axis=1, keepdims=True), SHOE, np.c_[np.clip(c2 * lin(sh.get('tint', '#ffffff')), 0, 1), np.full(len(p2), 0.5)], pack(w2), t2[~out_drop])
        ankle = p2[:, 1].max(); R['_sole'] = float(max(0, sole)); cover_p.append(p2); cover_ok.append(p2[:, 1] < ankle - 0.02)

    # Body: painted skin; whatever is well inside a garment or shoe is removed, so cloth can never be poked through.
    cp, ok = np.concatenate(cover_p), np.concatenate(cover_ok); dist, i = cKDTree(cp).query(base[used]); hid = np.zeros(len(allv), bool); hid[used] = (dist < 0.06) & ok[i]
    if R.get('shoes'): hid[used] |= base[used, 1] < ankle - 0.03
    keep = ~hid[bt].all(1)
    near = np.zeros(len(allv)); near[used] = 1 - smoothstep(0.012, 0.03, dist)
    tuck = base - body_n * (0.009 * near)[:, None]
    scalp_d = cKDTree(fit(f"{a.assets}/hair/{R['hair']['name']}/{R['hair']['name']}.mhclo", base)).query(base)[0]
    bp, buv, t2, src = split_uv(tuck, vt, tris[keep]); bn = body_n[src]; tone = lin(R['skin']); col = np.tile(tone, (len(bp), 1))
    mask = lambda f: sample(np.dstack([cv2.imread(f'{M}/textures/mpfb_{f}.jpg', 0)] * 3), buv)[:, :1] / 255
    col = col * (1 - 0.22 * mask('ears') * [0.1, 1, 0.9]); lips = mask('lips'); col = col * (1 - lips) + lin(R['lips']) * lips
    eyec = {}
    for side in 'lr': pass
    fc = smoothstep(chin - 0.02, chin + 0.03, bp[:, 1]) * (bp[:, 2] > heads[ix['head']][2])
    hx, hy = np.abs(bp[:, 0]), bp[:, 1] - chin
    R_rough = np.full(len(bp), 0.52) - 0.16 * lips[:, 0]
    sc = ((1 - smoothstep(0.003, 0.009, scalp_d[src])) * (bp[:, 1] > chin + 0.07))[:, None]; col = col * (1 - 0.75 * sc) + lin(R['brow_color']) * 0.75 * sc
    fade = mask('inside-mouth')[:, 0]; col = col * (1 - 0.75 * fade[:, None])
    (bp, bn, col, bw, rg), t2 = subdivide([bp, bn, col, W[src], R_rough[:, None]], t2, 0.009); bn /= np.linalg.norm(bn, axis=1, keepdims=True)
    bi = out.n; out.add('body', bp, bn, SKIN, np.c_[col, rg], pack(bw), t2)

    def proxy(kind, name, edge, region, rig_bone='head', alpha=0.45, tex=None, pigment=None, tint=None, rough=0.5, lift=0.0):
        d0 = f'{a.assets}/{kind}/{name}'; p = fit(f'{d0}/{name}.mhclo', base); _, uv, t = read_obj(f'{d0}/{name}.obj')
        import glob; img = load_rgba(tex or sorted(glob.glob(f'{d0}/*diffuse.png') + glob.glob(f'{d0}/*.png'))[0])
        vn = normals(p, t[:, :, 0]); p2, u2, t2, src = split_uv(p, uv, t); n2 = vn[src]
        # strand direction = the texture's v axis on the surface (hair flows along v)
        e1, e2 = p2[t2[:, 1]] - p2[t2[:, 0]], p2[t2[:, 2]] - p2[t2[:, 0]]; a1, a2 = u2[t2[:, 1]] - u2[t2[:, 0]], u2[t2[:, 2]] - u2[t2[:, 0]]
        det = a1[:, 0] * a2[:, 1] - a2[:, 0] * a1[:, 1]; f = (e2 * a1[:, :1] - e1 * a2[:, :1]) * np.sign(det)[:, None]; fl = np.zeros_like(p2)
        for k in range(3): np.add.at(fl, t2[:, k], f)
        fl /= np.maximum(np.linalg.norm(fl, axis=1, keepdims=True), 1e-12)
        (p2, u2, n2, fl), t2 = subdivide([p2, u2, n2, fl], t2, edge); px = sample(img, u2)
        t2 = t2[px[:, 3][t2].mean(1) > alpha * 255]; n2 /= np.maximum(np.linalg.norm(n2, axis=1, keepdims=True), 1e-9); p2 = p2 + n2 * lift
        if region == HAIR: out_dir = p2 - (heads[ix['head']] + [0, 0.10, 0.02]); n2[(n2 * out_dir).sum(1) < 0] *= -1
        if region == HAIR:                                            # blend strand direction and normal between neighbouring cards: no hard highlight bands
            fl[fl[:, 1] > 0] *= -1; kd = cKDTree(p2); _, nb = kd.query(p2, 24)
            for _ in range(3): fl = fl[nb].mean(1); n2 = n2[nb].mean(1); n2 /= np.maximum(np.linalg.norm(n2, axis=1, keepdims=True), 1e-9)
        if region == HAIR: fl /= np.maximum(np.linalg.norm(fl, axis=1, keepdims=True), 1e-9); paint = np.c_[fl, np.full(len(p2), pigment)]
        else: paint = np.c_[np.clip(srgb2lin(px[:, :3] / 255) if tint is None else np.tile(lin(tint), (len(p2), 1)), 0, 1), np.full(len(p2), rough)]
        jw = rigid(len(p2), rig_bone)
        if kind == 'hair':                                            # long hair below the skull follows the neck and upper back
            w = np.zeros((len(p2), len(names))); k = smoothstep(chin - 0.16, chin + 0.01, p2[:, 1]); w[:, ix['head']] = k; w[:, ix['spine_03']] = (1 - k) * 0.6; w[:, ix['neck_01']] = (1 - k) * 0.4; jw = pack(w)
        out.add(kind, p2, n2, region, paint, jw, t2)
    h = R['hair']; proxy('hair', h['name'], h.get('edge', 0.005), HAIR, pigment=h['pigment'])
    proxy('eyebrows', R['brows'], 0.0012, CLOTH, alpha=0.35, tint=R['brow_color'], rough=0.8, lift=0.0008)
    if R.get('lashes'): proxy('eyelashes', R['lashes'], 0.0009, CLOTH, alpha=0.5, tint='#1c1310', rough=0.7)
    proxy('eyes', 'low-poly', 0.0015, CLOTH, alpha=-1, tex=f"{a.assets}/eyes/materials/{R['eyes']}.png", rough=0.16)

    P, N, C = np.concatenate(out.P), np.concatenate(out.N), np.concatenate(out.C); Rg, J, Wt, T = np.concatenate(out.R), np.concatenate(out.J), np.concatenate(out.W), np.concatenate(out.T)
    sole = R.get('_sole', 0.0); P[:, 1] += sole; heads[:, 1] += sole; tails[:, 1] += sole
    turn = np.array([-1, 1, -1]); P = P * turn; N = N * turn; heads = heads * turn; tails = tails * turn; hr = Rg == HAIR; C[hr, :3] *= turn
    if not (np.isfinite(P).all() and np.isfinite(C).all()): sys.exit('non-finite vertex')
    wq = np.round(Wt * 255).astype(int); wq[:, 0] += 255 - wq.sum(1)
    rec = np.zeros(len(P), dtype=[('p', '<f4', 3), ('n', '<i2', 3), ('r', 'i1'), ('_', 'i1'), ('c', '<i2', 4), ('j', 'u1', 4), ('w', 'u1', 4)])
    rec['p'] = P; rec['n'] = np.clip(N * 32767, -32767, 32767); rec['r'] = Rg; rec['c'] = np.clip(C * 32767, -32767, 32767); rec['j'] = J; rec['w'] = wq
    hdr = json.dumps({'name': R['name'], 'license': 'body, hair, eyes, shoes: CC0 (MakeHuman/MPFB2); garments: Sailor catalog', 'bones': [{'name': n, 'parent': ix.get(rig[n].get('parent') or '', None), 'head': heads[i].round(6).tolist(), 'tail': tails[i].round(6).tolist()} for i, n in enumerate(names)],
                      'verts': len(P), 'tris': len(T), 'parts': out.parts}).encode()
    open(a.out, 'wb').write(b'SACT' + struct.pack('<II', 1, len(hdr)) + hdr + rec.tobytes() + T.astype('<u4').tobytes())
    print(json.dumps({'parts': out.parts, 'verts': len(P), 'tris': len(T), 'hidden_body_verts': int(hid[used].sum()), 'sole_mm': round(sole * 1000, 1)}))
main()
