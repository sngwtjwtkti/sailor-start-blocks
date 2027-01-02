#!/usr/bin/env python3
"""Bake one game-ready Sailor actor: a CC0 MakeHuman/MPFB2 body of any shape with photographic skin, dressed in designed CC0 outfits and/or our own
sewn, gate-passed garments, with CC0 hair, brows, lashes, eyes and shoes -> one skinned, textured mesh (`.actor`) that src/actor.rs loads into any game.

  bake_actor.py recipe.json --mpfb <anny>/src/anny/data/mpfb2 --assets <MakeHuman system assets, CC0> --drapes <dir with cloth-N> --out ava.actor

File: magic 'SACT', u32 version (2), u32 header bytes, header JSON {bones, verts, tris, parts, images}, then verts * 36 B (pos f32x3, normal i16x3, region i8,
texture layer + 1 as u8 (0 = painted), paint i16x4 = linear rgb + roughness, or u, v, roughness, occlusion), joints u8x4, weights u8x4), tris * 3 * u32, then the images
(JPEG) back to back. Texture layers: 0 skin, 1 outfit, 2 atlas (hair, shoes, eyes, brows, lashes; its alpha image cuts hair into strands).
Coordinates: metres, Y up, feet at 0, facing -Z (the runtime's convention)."""
import argparse, glob, gzip, json, os, re, struct, sys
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

def subdivide(attrs, t, edge, fixed=None):
    """Split the longest edges until every edge of `attrs[0]` is under `edge`; attributes interpolate linearly."""
    for _ in range(9):
        p = attrs[0]; e = np.stack([np.linalg.norm(p[t[:, k]] - p[t[:, (k + 1) % 3]], axis=1) for k in range(3)], 1)
        split = {}; E = np.sort(np.stack([t, np.roll(t, -1, 1)], 2), 2); long = e > edge
        if fixed is not None: long &= ~np.isin(E[:, :, 0].astype(np.int64) * 10 ** 7 + E[:, :, 1], fixed)     # edges shared with a mesh that is not being split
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

def bump(img, strength, broad=6):
    """Fine relief from a photograph: pores, weave and creases are darker than their surroundings."""
    l = cv2.cvtColor(img, cv2.COLOR_RGB2GRAY).astype(np.float32); h = cv2.GaussianBlur(l, (0, 0), 0.8) - cv2.GaussianBlur(l, (0, 0), broad); h = np.clip(h, -18, 18) / 18
    gx = cv2.Sobel(h, cv2.CV_32F, 1, 0, ksize=3) * strength; gy = cv2.Sobel(h, cv2.CV_32F, 0, 1, ksize=3) * strength; n = np.dstack([-gx, gy, np.ones_like(gx)]); n /= np.linalg.norm(n, axis=2, keepdims=True); return ((n * 0.5 + 0.5) * 255).round().astype(np.uint8)

class Out:
    def __init__(s): s.L = []; s.P = []; s.N = []; s.R = []; s.C = []; s.J = []; s.W = []; s.T = []; s.n = 0; s.parts = []
    def add(s, name, p, n, region, paint, jw, t, layer=0):
        used, inv = np.unique(t, return_inverse=True); t = inv.reshape(-1, 3) + s.n
        s.L.append(np.full(len(used), layer)); s.P.append(p[used]); s.N.append(n[used]); s.R.append(np.full(len(used), region)); s.C.append(paint[used]); s.J.append(jw[0][used]); s.W.append(jw[1][used]); s.T.append(t)
        s.parts.append({'name': name, 'verts': int(len(used)), 'tris': int(len(t))}); s.n += len(used)
    def regroup(s, split, n):
        """Hand part of every limb root to its helper bone (see HELP), then keep the four strongest influences."""
        for k, p in enumerate(s.P):
            w = np.zeros((len(p), n)); np.add.at(w, (np.repeat(np.arange(len(p)), 4), np.asarray(s.J[k]).ravel()), np.asarray(s.W[k]).ravel()); w = split(p, w)
            j = np.argsort(-w, 1)[:, :4]; v = np.take_along_axis(w, j, 1); s.J[k] = j; s.W[k] = v / v.sum(1, keepdims=True)

def main():
    ap = argparse.ArgumentParser(); ap.add_argument('recipe'); [ap.add_argument(x, required=True) for x in ('--mpfb', '--assets', '--drapes', '--out')]; ap.add_argument('--packs', default=''); a = ap.parse_args()
    def kit(kind, name):                                              # a CC0 asset by name: the system assets first, then any extra packs
        for root in [a.assets] + sorted(glob.glob(f'{a.packs}/*') if a.packs else []):
            if os.path.isdir(f'{root}/{kind}/{name}'): return f'{root}/{kind}/{name}'
        sys.exit(f'no {kind} called {name}')
    R = json.load(open(a.recipe)); M = a.mpfb
    allv, vt, tris = read_obj(f'{M}/3dobjs/base.obj', 'body'); used = np.unique(tris[:, :, 0]); base0 = allv * 0.1
    lo, hi = base0[used].min(0), base0[used].max(0); s = HEIGHT / (hi[1] - lo[1]); c = (lo + hi) / 2
    norm = lambda p: (p - [c[0], lo[1], c[2]]) * s
    base = norm(base0)
    rig = json.load(open(f'{M}/rigs/standard/rig.game_engine.json')); wts = json.load(open(f'{M}/rigs/standard/weights.game_engine.json'))['weights']
    def depth(n): d = 0; p = rig[n]['parent']; 
    def dep(n): p = rig[n].get('parent'); return 0 if not p else 1 + dep(p)
    names = sorted(rig, key=lambda n: (dep(n), n)); ix = {n: i for i, n in enumerate(names)}
    groups, g = {}, None
    for l in open(f'{M}/3dobjs/base.obj'):
        if l[0] == 'g': g = l.split()[1]; groups.setdefault(g, set())
        elif l[0] == 'f' and g and g.startswith('joint-'): groups[g].update(int(w.split('/')[0]) - 1 for w in l.split()[1:])
    groups = {k: np.array(sorted(v)) for k, v in groups.items() if v}
    def joint(n, k, bs): j = rig[n][k]; return bs[groups[j['cube_name']]].mean(0) if j['strategy'] == 'CUBE' else bs[np.array(j['vertex_indices'])].mean(0)
    joints = lambda bs: (np.array([joint(n, 'head', bs) for n in names]), np.array([joint(n, 'tail', bs) for n in names]))
    def target(name, k):
        d = np.zeros_like(base)
        for l in gzip.open(f'{M}/targets/{name}.target.gz', 'rt'):
            w = l.split()
            if len(w) == 4 and w[0] != '#': d[int(w[0])] += np.array([float(x) for x in w[1:]]) * 0.1 * s * k
        return d
    draped = base.copy()                                            # the body our sewn garments were simulated on
    for name, k in R.get('body', {}).items(): base = base + target(name, k)
    grow = R['height'] / np.ptp(base[used, 1]) if 'height' in R else 1.0; base = base * grow
    heads, tails = joints(base)
    W = np.zeros((len(allv), len(names)))
    for bn, l in wts.items():
        for vi, w in l:
            if vi < len(allv): W[vi, ix[bn]] += w
    # Face identity: blend MakeHuman macro targets into the head only, so the sewn clothes keep the exact body they were draped on.
    neck, chin = heads[ix['neck_01']][1] + 0.02, heads[ix['head']][1] + 0.015
    d = sum((target(n, k) for n, k in R.get('face', {}).items()), np.zeros_like(base))
    ring = used[np.abs(base[used, 1] - chin) < 0.02]; hm = smoothstep(neck, chin + 0.03, base[:, 1])[:, None] * (np.abs(base[:, :1]) < 0.16)
    base = base + (d - d[ring].mean(0) * (not R.get('body'))) * hm
    low = base[used, 1].min(); base[:, 1] -= low; heads[:, 1] -= low; tails[:, 1] -= low; draped[:, 1] -= 0
    morph = base - draped; dtree = cKDTree(draped[used]); draped_n = normals(draped, tris[:, :, 0])
    def follow(p): dist, i = dtree.query(p, 12); q = 1 / (dist + 4e-3) ** 2; return p + (morph[used][i] * q[:, :, None]).sum(1) / q.sum(1)[:, None]
    def reskin(p, k=8): return skin(p, k)
    # Face bones: eyelids, jaw, mouth corners and brows. MakeHuman's expression shapes say where every point of the skin goes; each bone gets the one turn or
    # shift that explains its shape best, and each point the share of it that fits. Blinks and speech then run on the ordinary skeleton.
    eyes_p = fit(f'{a.assets}/eyes/high-poly/high-poly.mhclo', base); eye_c = {d: eyes_p[eyes_p[:, 0] * q > 0].mean(0) for d, q in (('l', 1), ('r', -1))}
    shape = lambda n: target(f'expression/units/caucasian/{n}', 1.0) * grow
    side = {'l': 'left', 'r': 'right'}; open_d = shape('mouth-open'); smile_d = shape('mouth-corner-puller')
    FD = {**{f'lid_up_{d}': shape(f'eye-{side[d]}-closure') for d in 'lr'}, **{f'lid_low_{d}': None for d in 'lr'}, 'jaw': open_d, 'mouth_l': smile_d, 'mouth_r': smile_d, **{f'brow_{d}': shape(f'eyebrows-{side[d]}-up') for d in 'lr'}}
    for d in 'lr': FD[f'lid_low_{d}'] = FD[f'lid_up_{d}']
    def turned(p, D, c): x = p - c; y = x + D; v = np.arctan2(y[:, 2], y[:, 1]) - np.arctan2(x[:, 2], x[:, 1]); return (v + np.pi) % (2 * np.pi) - np.pi
    def half(p, n): return smoothstep(-0.009, 0.009, p[:, 0] * (1 if n[-1] == 'l' else -1)) if n[:5] == 'mouth' else 1.0
    FB = {}
    for n, D in FD.items():
        on = np.linalg.norm(D, axis=1) > 2e-5; on &= np.isin(np.arange(len(D)), used)
        if n[:3] == 'lid':
            on &= (D[:, 1] < 0) == (n[4:6] == 'up'); v = turned(base, D, eye_c[n[-1]])[on]; FB[n] = (eye_c[n[-1]], float(np.sign(v.mean()) * np.percentile(np.abs(v), 98)) * 1.06, np.zeros(3))
        elif n == 'jaw':                                              # the hinge is wherever one turn explains the opening best
            best = (1e9,); P, Q = base[on], D[on]
            for cy in np.linspace(chin, chin + 0.12, 13):
                for cz in np.linspace(eye_c['l'][2] - 0.13, eye_c['l'][2] - 0.02, 12):
                    c0 = np.array([0, cy, cz]); v = turned(P, Q, c0); th = np.percentile(v, 98) if v.mean() > 0 else np.percentile(v, 2); w = np.clip(v / th, 0, 1); x = P - c0; co, si = np.cos(th), np.sin(th)
                    m = np.c_[x[:, 0], co * x[:, 1] - si * x[:, 2], si * x[:, 1] + co * x[:, 2]] - x; e = ((w[:, None] * m - Q) ** 2).sum()
                    if e < best[0]: best = (e, c0, th)
            FB[n] = (best[1], float(best[2]), np.zeros(3)); print('jaw hinge', best[1].round(3), 'deg', round(np.degrees(best[2]), 1), 'explains', round(1 - best[0] / (Q ** 2).sum(), 2))
        else:
            h = half(base, n); l = np.linalg.norm(D, axis=1) * h; top = l > np.percentile(l[on], 92); FB[n] = (base[top].mean(0), 0.0, D[top].mean(0))
    for d in 'lr': FB[f'eye_{d}'] = (eye_c[d], 0.0, np.zeros(3))
    def face_weights(p, disp):
        w = np.zeros((len(p), len(FB)))
        for k, (n, (c0, th, t)) in enumerate(FB.items()):
            if n[:4] == 'eye_': continue
            D = disp(n)
            if th: v = turned(p, D, c0) / th; v = np.where(((D[:, 1] < 0) == (n[4:6] == 'up')) | (n == 'jaw'), v, 0)
            else: v = (D @ t) / (t @ t) * half(p, n)
            w[:, k] = np.clip(np.where(np.linalg.norm(D, axis=1) > 2e-5, v, 0), 0, 1)
        return w / np.maximum(w.sum(1, keepdims=True), 1)
    Fw = face_weights(base, lambda n: FD[n]); W = np.c_[W / np.maximum(W.sum(1, keepdims=True), 1e-9) * (1 - Fw.sum(1, keepdims=True)), Fw]
    FS = slice(len(names), len(names) + len(FB)); names = names + list(FB); ix = {n: i for i, n in enumerate(names)}; heads = np.r_[heads, [v[0] for v in FB.values()]]; tails = np.r_[tails, [v[0] for v in FB.values()]]
    # Things that swing: long hair, a beard, a skirt. Each bone is a pendulum the engine lets hang from its parent (name: parent, pivot, free end).
    hc = heads[ix['head']] + [0, 0, 0.02]; rear = base[used][base[used, 1] > chin][:, 2].min(); SW = {}; hk = R.get('hair', {}).get('name', '')
    if hk[:4] == 'long' or hk[:3] == 'bob':
        drop = 0.30 if hk[:4] == 'long' else 0.13
        SW.update(swing_hair_back=('head', np.array([0, chin + 0.035, rear + 0.02]), np.array([0, chin + 0.035 - drop, rear - 0.01])), swing_hair_l=('head', np.array([0.075, chin + 0.035, hc[2]]), np.array([0.09, chin + 0.035 - drop, hc[2]])), swing_hair_r=('head', np.array([-0.075, chin + 0.035, hc[2]]), np.array([-0.09, chin + 0.035 - drop, hc[2]])))
    if R.get('beard', {}).get('length', 0) > 0.045: c0 = FB['jaw'][0]; front = base[used][np.abs(base[used, 1] - chin) < 0.05][:, 2].max(); SW['swing_beard'] = ('jaw', np.array([0, chin - 0.005, front - 0.03]), np.array([0, chin - 0.015 - R['beard']['length'], front - 0.01]))
    if any(l.get('loose') for l in R.get('layers', [])):
        hip = heads[ix['pelvis']]; lo_y = hip[1] - (0.85 if max(l.get('loose', 0) for l in R['layers']) > 30 else 0.30)
        for n, d in (('f', (0, 1)), ('b', (0, -1)), ('l', (1, 0)), ('r', (-1, 0))): SW['swing_hem_' + n] = ('pelvis', np.array([d[0] * 0.13, hip[1] + 0.06, hip[2] + d[1] * 0.10]), np.array([d[0] * 0.19, lo_y, hip[2] + d[1] * 0.16]))
    W = np.c_[W, np.zeros((len(W), len(SW)))]; names += list(SW); ix = {n: i for i, n in enumerate(names)}
    if SW: heads = np.r_[heads, [v[1] for v in SW.values()]]; tails = np.r_[tails, [v[2] for v in SW.values()]]
    def share_out(w, p, bones, amount, keep):                         # hand `amount` of every weight to the nearest of these pendulums, by direction
        v = p[:, [0, 2]] - heads[[ix[b] for b in bones]][:, [0, 2]].mean(0) * [0, 1]; v /= np.maximum(np.linalg.norm(v, axis=1, keepdims=True), 1e-6); d = np.stack([np.clip(v @ (q / max(np.linalg.norm(q), 1e-6)), 0, 1) ** 2 for q in [heads[ix[b]][[0, 2]] - heads[[ix[x] for x in bones]][:, [0, 2]].mean(0) * [0, 1] for b in bones]], 1); d /= np.maximum(d.sum(1, keepdims=True), 1e-6); a = (amount * (d.sum(1) > 0.5))[:, None]; w = w * (1 - a) if not keep else w
        for k, b in enumerate(bones): w[:, ix[b]] += a[:, 0] * d[:, k]
        return w
    bt = tris[:, :, 0]; body_n = normals(base, bt); tree = cKDTree(base[used])
    L = coo_matrix((np.ones(len(bt) * 6), (np.r_[bt[:, 0], bt[:, 1], bt[:, 2], bt[:, 1], bt[:, 2], bt[:, 0]], np.r_[bt[:, 1], bt[:, 2], bt[:, 0], bt[:, 0], bt[:, 1], bt[:, 2]])), shape=(len(allv),) * 2).tocsr()
    # Helper bones: the root of an arm or thigh follows only part of the swing and none of the twist, as a real shoulder and hip do.
    HELP = [b + s for b in ('upperarm_', 'thigh_') for s in 'lr']; n_bones = len(names); END = {'upperarm_': 'lowerarm_', 'thigh_': 'calf_'}
    def split_twist(p, w):
        w = np.c_[w, np.zeros((len(w), len(HELP)))]
        for h, b in enumerate(HELP):
            i = ix[b]; ax = heads[ix[END[b[:-1]] + b[-1]]] - heads[i]; k = np.clip(((p - heads[i]) @ ax) / (ax @ ax) / 0.6 + 0.05, 0, 1); k = k * k * (3 - 2 * k)
            w[:, n_bones + h] = w[:, i] * (1 - k); w[:, i] *= k
        return w
    def pack(w):
        j = np.argsort(-w, 1)[:, :4]; v = np.take_along_axis(w, j, 1); v /= np.maximum(v.sum(1, keepdims=True), 1e-9); return j, v
    def skin(p, k=8):
        dist, i = tree.query(p, k); q = 1 / (dist + 2e-3) ** 2; return (W[used][i] * q[:, :, None]).sum(1) / q.sum(1)[:, None]
    def rigid(n, b): w = np.zeros((n, len(names))); w[:, ix[b]] = 1; return pack(w)
    out = Out(); cover_p, cover_ok = [], []

    for gi, g in enumerate(R.get('garments', [])):
        p, uv, t = read_obj(f"{a.drapes}/{g['drape']}"); t = t[:, :, 0]; p = follow(p)
        # Sew for real: panels are separate meshes whose seam vertices sit within ~1 mm. Weld them so shading, skinning and hems are continuous.
        pr = cKDTree(p).query_pairs(0.0035, output_type='ndarray'); lab = connected_components(coo_matrix((np.ones(len(pr)), (pr[:, 0], pr[:, 1])), shape=(len(p),) * 2), directed=False)[1]
        cnt = np.bincount(lab); q = np.stack([np.bincount(lab, p[:, k]) / cnt for k in range(3)], 1); uv0t = t; t = lab[t]; good = (t[:, 0] != t[:, 1]) & (t[:, 1] != t[:, 2]) & (t[:, 0] != t[:, 2]); t = t[good]; uv0t = uv0t[good]
        e = np.sort(np.concatenate([t[:, [0, 1]], t[:, [1, 2]], t[:, [2, 0]]]), 1); ue, n_e = np.unique(e, axis=0, return_counts=True); hem = np.unique(ue[n_e == 1])
        # A boundary vertex that faces another panel's boundary is an open seam (a few mm), not a hem: close it and keep it out of the hem list.
        adj = coo_matrix((np.ones(len(ue) * 2), (np.r_[ue[:, 0], ue[:, 1]], np.r_[ue[:, 1], ue[:, 0]])), shape=(len(q),) * 2).tocsr(); near2 = (adj @ adj + adj); hk = cKDTree(q[hem]); seam = set()
        for i, j in hk.query_pairs(0.012):
            if near2[hem[i], hem[j]] == 0: seam.add(hem[i]); seam.add(hem[j]); m = (q[hem[i]] + q[hem[j]]) / 2; q[hem[i]] = q[hem[j]] = m
        hem = np.array([h for h in hem if h not in seam])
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

    skin_img = load_rgba(sorted([f for f in glob.glob(f"{kit('skins', R['skin'])}/*.png") if not re.search('nor|nrm|bump|spec|rough|disp|sss|height|_nm', os.path.basename(f), re.I)], key=os.path.getsize)[-1])[:, :, :3]; skin_img = skin_img if skin_img.shape[0] <= 2048 else cv2.resize(skin_img, (2048, 2048), interpolation=cv2.INTER_AREA)
    outfit_img = outfit_nrm = None; atlas = np.zeros((2048, 2048, 4), np.uint8); atlas_n = np.full((2048, 2048, 3), (128, 128, 255), np.uint8)
    def put(img, x, y, size, nrm=None): atlas[y:y + size, x:x + size] = cv2.resize(img, (size, size), interpolation=cv2.INTER_AREA); atlas_n[y:y + size, x:x + size] = cv2.resize(nrm, (size, size), interpolation=cv2.INTER_AREA) if nrm is not None else (128, 128, 255); return np.array([x, y, size]) / 2048.0
    def place(uv, slot): u = np.clip(np.c_[uv[:, 0], 1 - uv[:, 1]], 0.002, 0.998); return u if slot is None else slot[:2] + u * slot[2:]
    def find(d, what):
        f = glob.glob(f'{d}/*{what}*.png') or ([x for x in glob.glob(f'{d}/*.png') if not re.search('nor|rough|_ao', os.path.basename(x), re.I)] if what == 'diffuse' else []); return load_rgba(f[0]) if f else None
    removed = np.zeros(len(allv), bool)
    def worn(name, slot_fn, layer, region, rough, lift=0.0, loose=0):
        """A designed CC0 garment: fitted to this body by its own binding, textured, and the skin its author marked as hidden is removed."""
        d0 = kit('clothes', name); clo = glob.glob(f'{d0}/*.mhclo')[0]; ob = glob.glob(f'{d0}/*.obj')[0]; p = fit(clo, base); _, uv, t = read_obj(ob)
        toks = open(clo).read().split('delete_verts')[1].split() if 'delete_verts' in open(clo).read() else []; i = 0
        while i < len(toks):
            if i + 2 < len(toks) and toks[i + 1] == '-': removed[int(toks[i]):int(toks[i + 2]) + 1] = True; i += 3
            elif toks[i].isdigit(): removed[int(toks[i])] = True; i += 1
            else: i += 1
        n = normals(p, t[:, :, 0]); p = p + n * lift; w = skin(p, 6)
        if loose:                                                     # a skirt or robe hangs between the legs instead of sticking to one of them
            e = np.unique(np.sort(np.concatenate([t[:, [0, 1], 0], t[:, [1, 2], 0], t[:, [2, 0], 0]]), 1), axis=0); A = coo_matrix((np.ones(len(e) * 2), (np.r_[e[:, 0], e[:, 1]], np.r_[e[:, 1], e[:, 0]])), shape=(len(p),) * 2).tocsr(); dg = np.maximum(np.asarray(A.sum(1)), 1); low = smoothstep(heads[ix['pelvis']][1] + 0.05, heads[ix['pelvis']][1] - 0.15, p[:, 1])[:, None]; side = {n: ix[n] for n in names if n[-2:] in ('_l', '_r') and n[:5] in ('thigh', 'calf_')}
            for _ in range(loose): w = w * (1 - 0.8 * low) + 0.8 * low * (A @ w) / dg
            lr = smoothstep(-0.16, 0.16, p[:, 0]); f = smoothstep(0.30, 0.0, np.abs(p[:, 0])) * low[:, 0]
            for b in ('thigh', 'calf'): tot = w[:, ix[b + '_l']] + w[:, ix[b + '_r']]; w[:, ix[b + '_l']] = w[:, ix[b + '_l']] * (1 - f) + tot * lr * f; w[:, ix[b + '_r']] = w[:, ix[b + '_r']] * (1 - f) + tot * (1 - lr) * f
        if loose and 'swing_hem_f' in ix: top, low = heads[ix['swing_hem_f']][1], tails[ix['swing_hem_f']][1]; w = share_out(w, p, ['swing_hem_f', 'swing_hem_b', 'swing_hem_l', 'swing_hem_r'], smoothstep(top, low, p[:, 1]) * (0.18 if R.get('long_robe') else 0.45) * (np.abs(p[:, 0]) < 0.30), False)
        p2, u2, t2, src = split_uv(p, uv, t); slot = slot_fn(d0)
        if region == SHOE:                                            # a sock inside a trouser leg is never seen: drop it instead of letting it poke through
            legs = [x for x in cover_p] + ([fit(glob.glob(f"{kit('clothes', o)}/*.mhclo")[0], base) for o in ([R['outfit']] if R.get('outfit') else []) + [l['name'] for l in R.get('layers', []) if l.get('legs')]])
            if legs: lp = np.concatenate(legs); hem_y = lp[:, 1].min(); t2 = t2[~((p2[t2][:, :, 1].min(1) > hem_y + 0.015) & (cKDTree(lp).query(p2[t2].mean(1))[0] < 0.07))]
        out.add('shoes' if region == SHOE else name, p2, n[src], region, np.c_[place(u2, slot), np.full(len(p2), rough), np.ones(len(p2))], pack(w[src]), t2, layer)
        return p
    def outfit_slot(d0):
        nonlocal outfit_img, outfit_nrm
        di, ao, nr = find(d0, 'diffuse'), find(d0, '_ao'), find(d0, 'normal'); c = di[:, :, :3].astype(float)
        if ao is not None: c *= cv2.resize(ao[:, :, :3], (c.shape[1], c.shape[0])) / 255.0 * 0.75 + 0.25
        for e in R.get('repaint', []):                               # cut out a print, or re-dye one garment of the set: cloth keeps its own folds and weave
            x0, y0, x1, y1 = [int(round(v * c.shape[i % 2 == 0])) for i, v in enumerate(e['rect'])]
            if 'from' in e: fx, fy = int(e['from'][0] * c.shape[1]), int(e['from'][1] * c.shape[0]); c[y0:y1, x0:x1] = c[fy:fy + y1 - y0, fx:fx + x1 - x0]
            if 'color' in e: b = c[y0:y1, x0:x1]; l = b @ [0.3, 0.59, 0.11]; l = l / np.median(l[l < 190] if (l < 190).any() else l); l = 1 + (np.clip(l, 0.3, 1.6) - 1) * e.get('contrast', 0.7); c[y0:y1, x0:x1] = l[:, :, None] * [int(e['color'][i:i + 2], 16) for i in (1, 3, 5)]
        if R.get('outfit_tint'): c = c * np.array([int(R['outfit_tint'][i:i + 2], 16) for i in (1, 3, 5)]) / 255.0
        outfit_img = cv2.resize(np.clip(c, 0, 255).astype(np.uint8), (2048, 2048)); outfit_nrm = cv2.resize(nr[:, :, :3], (2048, 2048), interpolation=cv2.INTER_AREA) if nr is not None else bump(outfit_img, 0.5); return None
    def layer_slot(l):
        def fn(d0):
            nonlocal outfit_img, outfit_nrm
            x, y, sx, sy = [int(round(v * 2048)) for v in l['slot']]; pics = sorted([f for f in glob.glob(f'{d0}/*.png') if not re.search('nor|rough|_ao|spec', os.path.basename(f), re.I)], key=os.path.getsize); c = load_rgba(pics[-1])[:, :, :3]; c = cv2.resize(c, (sx, sy), interpolation=cv2.INTER_AREA).astype(float)
            if l.get('tint'): c = c * np.array([int(l['tint'][i:i + 2], 16) for i in (1, 3, 5)]) / 255.0 * l.get('gain', 1.0)
            nf = [f for f in glob.glob(f'{d0}/*.png') if re.search('normal|_nor', os.path.basename(f), re.I)]; c = np.clip(c, 0, 255).astype(np.uint8)
            if outfit_img is None: outfit_img = np.full((2048, 2048, 3), 90, np.uint8); outfit_nrm = np.full((2048, 2048, 3), (128, 128, 255), np.uint8)
            outfit_img[y:y + sy, x:x + sx] = c; outfit_nrm[y:y + sy, x:x + sx] = cv2.resize(load_rgba(nf[0])[:, :, :3], (sx, sy), interpolation=cv2.INTER_AREA) if nf else bump(c, l.get('relief', 0.5)); return np.array(l['slot'], float)
        return fn
    for l in R.get('layers', []): worn(l['name'], layer_slot(l), 2, CLOTH, l.get('rough', 0.85), l.get('lift', 0.002), l.get('loose', 0))
    sole = 0.0
    for sh in R.get('shoes', []):
        p = worn(sh['name'], lambda d0: put(find(d0, 'diffuse'), 1024, 0, 1024, (find(d0, 'normal') if find(d0, 'normal') is not None else np.zeros((4, 4, 3), np.uint8) + np.array([128, 128, 255], np.uint8))[:, :, :3]), 3, SHOE, 0.45); sole = float(max(0, -p[:, 1].min()))
    if R.get('outfit'): worn(R['outfit'], outfit_slot, 2, CLOTH, R.get('outfit_rough', 0.82), 0.002)

    # Body: whatever is well inside a garment is removed, so cloth can never be poked through; skin next to an edge tucks in under it.
    hid = removed.copy(); tuck = base.copy()
    if R.get('long_robe'): hid |= (base[:, 1] < heads[ix['pelvis']][1] + 0.05) & (np.abs(base[:, 0]) < 0.30)   # legs nobody sees must not cut through the cloth
    if cover_p:
        cp, ok = np.concatenate(cover_p), np.concatenate(cover_ok); dist, i = cKDTree(cp).query(base[used]); hid[used] |= (dist < 0.06) & ok[i]
        near = np.zeros(len(allv)); near[used] = 1 - smoothstep(0.012, 0.03, dist); tuck = base - body_n * (0.009 * near)[:, None]
    keep = ~hid[bt].all(1); bp, buv, t2, src = split_uv(tuck, vt, tris[keep]); bn = body_n[src]
    lips = sample(np.dstack([cv2.imread(f'{M}/textures/mpfb_lips.jpg', 0)] * 3), buv)[:, 0] / 255
    mouth = float((bp[:, 1] * (lips > 0.5)).sum() / max((lips > 0.5).sum(), 1))
    attrs = [bp, bn, buv, W[src], (0.50 - 0.18 * lips)[:, None]]; face = (bp[t2][:, :, 1].min(1) > neck - 0.03)
    ekey = lambda q: np.sort(np.concatenate([q[:, [0, 1]], q[:, [1, 2]], q[:, [2, 0]]]), 1).astype(np.int64) @ np.array([10 ** 7, 1]); shared = np.intersect1d(ekey(t2[face]), ekey(t2[~face]))
    fa, ft = subdivide([x for x in attrs], t2[face], 0.0045, shared)        # a denser face, rounded off along its normals (Phong tessellation)
    n0 = len(bp); nn = fa[1] / np.linalg.norm(fa[1], axis=1, keepdims=True); ht = cKDTree(bp); dd, ii = ht.query(fa[0][n0:], 3); pr = np.stack([fa[0][n0:] - ((fa[0][n0:] - bp[ii[:, k]]) * bn[ii[:, k]]).sum(1)[:, None] * bn[ii[:, k]] for k in range(3)], 0); wq = 1 / (dd.T + 1e-3) ** 2
    ek = np.sort(np.concatenate([ft[:, [0, 1]], ft[:, [1, 2]], ft[:, [2, 0]]]), 1); eu, ec = np.unique(ek, axis=0, return_counts=True); inner = np.ones(len(fa[0])); inner[np.unique(eu[ec == 1])] = 0; inner = inner[n0:, None]     # the border to the coarser neck stays on its straight edges, or slits open there
    fa[0][n0:] += 0.35 * inner * ((pr * wq[:, :, None]).sum(0) / wq.sum(0)[:, None] - fa[0][n0:]); bp, bn, buv, bw, rg = fa; bn = nn; t2 = np.concatenate([t2[~face], ft])
    out.add('body', bp, bn, SKIN, np.c_[place(buv, None), rg, np.ones(len(bp))], pack(bw), t2, 1)
    # only the skin that is still on the body is kept in the picture
    m = np.zeros(skin_img.shape[:2], np.uint8); S = skin_img.shape[0]; cv2.fillPoly(m, list((np.c_[buv[:, 0], 1 - buv[:, 1]][t2] * S).astype(np.int32)), 255); m = cv2.dilate(m, np.ones((25, 25), np.uint8)); skin_img = np.where(m[:, :, None] > 0, skin_img, skin_img[m > 0].mean(0).astype(np.uint8))
    # dark flecks along the seams of the skin photo show up as specks at the collar: take the surrounding skin there
    isl = np.zeros_like(m); cv2.fillPoly(isl, list((np.c_[buv[:, 0], 1 - buv[:, 1]][t2] * S).astype(np.int32)), 255); rim = cv2.dilate(255 - isl, np.ones((25, 25), np.uint8)) > 0
    med = cv2.medianBlur(skin_img, 31); fleck = rim & (skin_img.astype(int).sum(2) < med.astype(int).sum(2) - 60) & (med.astype(int).sum(2) > 330); fleck = cv2.dilate(fleck.astype(np.uint8), np.ones((5, 5), np.uint8)) > 0; skin_img = np.where(fleck[:, :, None], med, skin_img)
    if R.get('skin_tint'): skin_img = np.clip(skin_img * np.array(R['skin_tint']), 0, 255).astype(np.uint8)
    skin_nrm = bump(skin_img, 0.10, 2.6); SC = []

    def proxy(kind, name, slot, region, layer=3, tex=None, tint=None, rough=0.5, lift=0.0, gain=1.0):
        d0 = f'{a.assets}/{kind}/{name}'; p = fit(f'{d0}/{name}.mhclo', base); _, uv, t = read_obj(f'{d0}/{name}.obj')
        img = load_rgba(tex or sorted(glob.glob(f'{d0}/*diffuse.png') + [f for f in glob.glob(f'{d0}/*.png') if 'normal' not in f])[0]).copy(); img = cv2.resize(img, (1024, 1024), interpolation=cv2.INTER_AREA)
        if kind == 'hair': from even_hair import even; img[:, :, :3] = even(img[:, :, :3], img[:, :, 3])
        if tint is not None:                                          # recolour by brightness: keeps every strand, changes the pigment
            l = img[:, :, :3].astype(float).mean(2); on = img[:, :, 3] > 60; l = l / max(l[on].mean(), 1); c = np.array([int(tint[i:i + 2], 16) for i in (1, 3, 5)]); img[:, :, :3] = np.clip(c * (0.35 + 0.65 * l)[:, :, None], 0, 255)
        if kind == 'eyes' and R.get('iris'): px = img[:, :, :3].astype(float); sat = smoothstep(0.12, 0.4, (px.max(2) - px.min(2)) / np.maximum(px.max(2), 1))[:, :, None]; img[:, :, :3] = np.clip(px * (1 - sat + sat * np.array(R['iris'])), 0, 255)
        if gain != 1: img[:, :, 3] = np.clip(img[:, :, 3] * gain, 0, 255)
        on = img[:, :, 3] > 90
        if on.any() and not on.all(): mean = img[on][:, :3].mean(0); bl = cv2.GaussianBlur(np.dstack([img[:, :, :3] * on[:, :, None], on.astype(np.uint8) * 255]).astype(np.float32), (0, 0), 8); fill = np.where(bl[:, :, 3:] > 2, bl[:, :, :3] / np.maximum(bl[:, :, 3:] / 255, 1e-3), mean); img[:, :, :3] = np.where(on[:, :, None], img[:, :, :3], np.clip(fill, 0, 255))   # no dark fringe around strands
        sl = put(img, *slot); vn = normals(p, t[:, :, 0])
        if region == HAIR:
            o = p - (heads[ix['head']] + [0, 0.10, 0.02]); vn[(vn * o).sum(1) < 0] *= -1; _, nb = cKDTree(p).query(p, 20)
            for _ in range(2): vn = vn[nb].mean(1); vn /= np.maximum(np.linalg.norm(vn, axis=1, keepdims=True), 1e-9)
        p = p + vn * lift; p2, u2, t2, src = split_uv(p, uv, t); jw = rigid(len(p2), 'head')
        if kind == 'eyes': jw = np.zeros((len(p2), len(names))); jw[np.arange(len(p2)), np.where(p2[:, 0] > 0, ix['eye_l'], ix['eye_r'])] = 1; jw = pack(jw)
        elif kind != 'hair':                                          # brows, lashes and teeth go exactly where the skin they are bound to goes
            p0 = fit(f'{d0}/{name}.mhclo', base); moved = {id(D): fit(f'{d0}/{name}.mhclo', base + D) - p0 for D in FD.values()}; fw = face_weights(p0, lambda n: moved[id(FD[n])])[src]
            jw = np.zeros((len(p2), len(names))); jw[:, FS] = fw; jw[:, ix['head']] = 1 - fw.sum(1); jw = pack(jw)
        if kind == 'hair':                                            # long hair below the skull follows the neck and upper back
            w = np.zeros((len(p2), len(names))); k = smoothstep(chin - 0.16, chin + 0.01, p2[:, 1]); w[:, ix['head']] = k; w[:, ix['spine_03']] = (1 - k) * 0.6; w[:, ix['neck_01']] = (1 - k) * 0.4; jw = pack(w)
        out.add(kind, p2, vn[src], region, np.c_[place(u2, sl), np.full(len(p2), rough), np.ones(len(p2))], jw, t2, layer)
    # Hair: grown strand by strand (groom.py) through the volume of a CC0 hair shape.
    import groom; rng = np.random.default_rng(11); RB = {'eyebrows': 8}; H = R.get('hair')
    def card_weights(p2, long):
        if long and 'swing_hair_back' in ix: k = smoothstep(heads[ix['swing_hair_back']][1] - 0.10, heads[ix['swing_hair_back']][1] + 0.005, p2[:, 1]); w = np.zeros((len(p2), len(names))); w[:, ix['head']] = 1; return pack(share_out(w, p2, ['swing_hair_back', 'swing_hair_l', 'swing_hair_r'], 1 - k, False))
        return rigid(len(p2), 'head') if not long else pack(np.stack([(k := smoothstep(chin - 0.16, chin + 0.01, p2[:, 1])) * (i == ix['head']) + (1 - k) * (0.6 * (i == ix['spine_03']) + 0.4 * (i == ix['neck_01'])) for i in range(len(names))], 1))
    if H:
        d0 = f"{a.assets}/hair/{H['name']}"; hp = fit(f"{d0}/{H['name']}.mhclo", base); _, huv, ht = read_obj(f"{d0}/{H['name']}.obj"); img = load_rgba(sorted(glob.glob(f'{d0}/*diffuse.png') + [f for f in glob.glob(f'{d0}/*.png') if 'normal' not in f])[0]); centre = heads[ix['head']] + [0, 0.10, 0.02]
        hn = normals(hp, ht[:, :, 0]); o = hp - centre; hn[(hn * o).sum(1) < 0] *= -1; _, nb = cKDTree(hp).query(hp, 20)
        for _ in range(2): hn = groom.unit(hn[nb].mean(1))
        kind = H.get('cut') or {'short04': 'crop', 'afro01': 'afro'}.get(H['name']) or ('long' if H['name'][:4] in ('long', 'bob0', 'bob') or H['name'][:3] == 'bob' else 'short'); put(groom.strips(1024, H['tint'], rng), 0, 0, 1024)
        p3, u3, t3, s3 = split_uv(hp, huv, ht); hm = (bp[:, 1] > chin - 0.02)
        if kind == 'long':
            bob = H['name'][:3] == 'bob'; path, nn, wd, f = groom.traced(p3, hn[s3], u3, t3, img[:, :, 3], H.get('count', 2600 if not bob else 2400), 11 if not bob else 8, rng, 0.0062, 0.010); ao = 0.6 + 0.4 * np.clip(f * 2.5, 0, 1); near = p3[p3[:, 1] > heads[ix['eye_l']][1] + 0.03]; SC.append((bp, buv, t2, np.where(bp[:, 1] > heads[ix['eye_l']][1] + 0.05, np.clip(cKDTree(near).query(bp)[0] - 0.006, 0, 1), 1.0)))
        else:
            vol = groom.volume(p3, u3, t3, img[:, :, 3]); ts = t2[hm[t2].all(1)]; path, nn, wd, thick = groom.short(bp, bn, ts, vol, centre, kind, rng, heads[ix['eye_l']][1], H.get('comb', 'side')); ao = np.broadcast_to(np.interp(np.linspace(0, 1, path.shape[1]), [0, 0.5, 1], [0.35, 0.8, 1.0]), path.shape[:2])
            # the scalp under it takes the colour of the roots, so no skin shows between strands
            root = cKDTree(path[:, 0]).query(bp)[0]; SC.append((bp, buv, t2, root))
        c, n, u, tt, v, who = groom.ribbon(path, nn, wd, rng.integers(0, groom.STRIPS, len(path)).astype(float), rng, 0.0 if kind != 'crop' else 0.3, 1.0); u = np.c_[u[:, 0], u[:, 1]] * 0.996 + 0.002
        RB['hair'] = path.shape[1] * 2; out.add('hair', c, n, HAIR, np.c_[u * 0.5, np.full(len(c), 0.42), np.repeat(ao.reshape(-1), 2)], card_weights(c, kind == 'long'), tt, 3)
        if kind == 'long':                                            # the old shell stays underneath, dark, as the mass of hair one sees between strands
            put(np.dstack([np.full((64, 64, 3), [int(int(H['tint'][i:i + 2], 16) * 0.55) for i in (1, 3, 5)], np.uint8), np.full((64, 64), 255, np.uint8)]), 2048 - 64, 1024, 64) if False else None
            al = cv2.resize(img[:, :, 3], (512, 512), interpolation=cv2.INTER_AREA); sh = np.dstack([np.full((512, 512, 3), [int(int(H['tint'][i:i + 2], 16) * 0.5) for i in (1, 3, 5)], np.uint8), al]); sl = put(sh, 1536, 1536, 512); q = p3 - hn[s3] * 0.0035
            out.add('undercoat', q, hn[s3], HAIR, np.c_[place(u3, sl), np.full(len(q), 0.6), np.full(len(q), 0.45)], card_weights(q, True), t3, 3)
    if R.get('beard'):                                                # grown from the jaw, as thick as asked, moved by the jaw below it
        B = R['beard']; path, nn, wd, rb = groom.beard(bp, bn, t2, heads[ix['eye_l']][1], mouth - 0.047, B, rng); put(groom.strips(512, B['tint'], rng, 9, 1.2), 1536, 1536, 512); c, n, u, tt, v, who = groom.ribbon(path, nn, wd, rng.integers(0, groom.STRIPS, len(path)).astype(float), rng, roll=0.45); ao = np.interp(v, [0, 0.4, 1], [0.45, 0.85, 1.0])
        jw = np.zeros((len(c), len(names))); jw[:] = bw[rb][who]
        if 'swing_beard' in ix: k = np.clip(v * 1.15 - 0.15, 0, 1) * smoothstep(mouth - 0.01, mouth - 0.045, c[:, 1]) * 0.9; jw = jw * (1 - k)[:, None]; jw[:, ix['swing_beard']] += k
        RB['beard'] = path.shape[1] * 2; out.add('beard', c, n, HAIR, np.c_[np.array([0.75, 0.75]) + (u * 0.996 + 0.002) * 0.25, np.full(len(c), 0.5), ao], pack(jw), tt, 3)
        SC.append((bp, buv, t2, cKDTree(path[:, 0]).query(bp)[0], B['tint']))
    # Eyebrows: single hairs, moved by the same bindings as the skin below them.
    d0 = f"{a.assets}/eyebrows/{R['brows']}"; clo = f"{d0}/{R['brows']}.mhclo"; p0 = fit(clo, base); _, uv, t = read_obj(f"{d0}/{R['brows']}.obj"); al = load_rgba(sorted(f for f in glob.glob(f'{d0}/*.png') if 'normal' not in f)[0])[:, :, 3]; vn = normals(p0, t[:, :, 0]); vn[vn[:, 2] < 0] *= -1; p3, u3, t3, s3 = split_uv(p0, uv, t)
    path, nn, wd, (bf, bb) = groom.brows(p3, vn[s3], u3, t3, al, rng, R.get('brow_hairs', 520)); put(groom.strips(512, R.get('brow_color', '#2a1e16'), rng, 7, 0.5), 1024, 1024, 512); c, n, u, tt, v, who = groom.ribbon(path, nn, wd, rng.integers(0, groom.STRIPS, len(path)).astype(float), rng, roll=0.3)
    bm = np.zeros(skin_img.shape[:2], np.float32); _, bi = cKDTree(bp).query(path[:, :3].reshape(-1, 3)); bxy = np.c_[buv[bi, 0], 1 - buv[bi, 1]] * skin_img.shape[0]; np.add.at(bm, (bxy[:, 1].astype(int).clip(0, bm.shape[0] - 1), bxy[:, 0].astype(int).clip(0, bm.shape[1] - 1)), 1.0); bm = cv2.GaussianBlur(bm, (0, 0), 3.2); bm = np.clip(bm / max(np.percentile(bm[bm > 1e-3], 85), 1e-6), 0, 1)[:, :, None] * 0.55; skin_img = np.clip(skin_img * (1 - bm) + np.array([int(R.get('brow_color', '#2a1e16')[i:i + 2], 16) for i in (1, 3, 5)]) * bm, 0, 255).astype(np.uint8)
    moved = {id(D): fit(clo, base + D) - p0 for D in FD.values()}; fw = (face_weights(p0, lambda n: moved[id(FD[n])])[s3][t3[bf]] * bb[:, :, None]).sum(1)[who]; jw = np.zeros((len(c), len(names))); jw[:, FS] = fw; jw[:, ix['head']] = 1 - fw.sum(1)
    out.add('eyebrows', c, n, HAIR, np.c_[np.array([0.5, 0.5]) + (u * 0.996 + 0.002) * 0.25, np.full(len(c), 0.7), np.ones(len(c))], pack(jw), tt, 3)
    proxy('eyelashes', R.get('lashes', 'eyelashes01'), (1536, 1024, 512), CLOTH, tint='#15100d', rough=0.7, gain=1.2)
    proxy('eyes', 'high-poly', (0, 1024, 1024), CLOTH, tex=f"{a.assets}/eyes/materials/{R['eyes']}.png", rough=0.12)
    proxy('teeth', 'teeth_base', (1024, 1536, 512), CLOTH, rough=0.25)
    for (q, quv, qt, root, *own) in SC:                                     # paint the scalp
        S = skin_img.shape[0]; m = np.zeros((S, S), np.float32); w = 1 - smoothstep(0.003, 0.010, root); xy = np.c_[quv[:, 0], 1 - quv[:, 1]] * S
        for k in np.flatnonzero(w[qt].max(1) > 0.02): cv2.fillConvexPoly(m, xy[qt[k]].round().astype(np.int32), float(w[qt[k]].mean()))
        m = cv2.GaussianBlur(m, (0, 0), 5)[:, :, None] * 0.92; c = np.array([int((own[0] if own else H['tint'])[i:i + 2], 16) for i in (1, 3, 5)]) * 0.6; skin_img = np.clip(skin_img * (1 - m) + c * m, 0, 255).astype(np.uint8)
    R['_sole'] = sole

    for q in out.parts:
        if q['name'] in ('hair', 'eyebrows', 'beard') and q['name'] in RB: q['ribbon'] = RB[q['name']]
    out.regroup(split_twist, n_bones)
    P, N, C = np.concatenate(out.P), np.concatenate(out.N), np.concatenate(out.C); Rg, J, Wt, T = np.concatenate(out.R), np.concatenate(out.J), np.concatenate(out.W), np.concatenate(out.T)
    sole = R.get('_sole', 0.0); P[:, 1] += sole; heads[:, 1] += sole; tails[:, 1] += sole
    turn = np.array([-1, 1, -1]); P = P * turn; N = N * turn; heads = heads * turn; tails = tails * turn; Ly = np.concatenate(out.L); hr = (Rg == HAIR) & (Ly == 0); C[hr, :3] *= turn
    if not (np.isfinite(P).all() and np.isfinite(C).all()): sys.exit('non-finite vertex')
    wq = np.round(Wt * 255).astype(int); wq[:, 0] += 255 - wq.sum(1)
    rec = np.zeros(len(P), dtype=[('p', '<f4', 3), ('n', '<i2', 3), ('r', 'i1'), ('l', 'u1'), ('c', '<i2', 4), ('j', 'u1', 4), ('w', 'u1', 4)])
    rec['p'] = P; rec['n'] = np.clip(N * 32767, -32767, 32767); rec['r'] = Rg; rec['l'] = Ly; rec['c'] = np.clip(C * 32767, -32767, 32767); rec['j'] = J; rec['w'] = wq
    jpg = lambda i, q=92: cv2.imencode('.jpg', i[:, :, ::-1] if i.ndim == 3 else i, [cv2.IMWRITE_JPEG_QUALITY, q])[1].tobytes()
    used_l = set(Ly.tolist()); imgs = [('skin', jpg(skin_img)), ('skin_normal', jpg(skin_nrm, 88))] + ([('outfit', jpg(outfit_img)), ('outfit_normal', jpg(outfit_nrm, 88))] if outfit_img is not None else []) + [('atlas', jpg(atlas[:, :, :3])), ('atlas_normal', jpg(atlas_n, 88)), ('atlas_alpha', jpg(atlas[:, :, 3], 88))]
    hdr = json.dumps({'images': [{'name': n, 'bytes': len(b)} for n, b in imgs], 'name': R['name'], 'license': 'body, hair, eyes, shoes: CC0 (MakeHuman/MPFB2); garments: Sailor catalog', 'bones': [{'name': n, 'parent': ix.get(rig[n].get('parent') or '', None) if n in rig else ix[SW[n][0]] if n in SW else ix['head'], 'head': heads[i].round(6).tolist(), 'tail': tails[i].round(6).tolist(), **({} if n in rig or n in SW else {'turn': round(-FB[n][1], 5), 'shift': (FB[n][2] * turn).round(6).tolist()})} for i, n in enumerate(names)] + [{'name': b + '_root', 'parent': ix[rig[b]['parent']], 'head': heads[ix[b]].round(6).tolist(), 'tail': tails[ix[b]].round(6).tolist()} for b in HELP],
                      'verts': len(P), 'tris': len(T), 'parts': out.parts}).encode()
    open(a.out, 'wb').write(b'SACT' + struct.pack('<II', 2, len(hdr)) + hdr + rec.tobytes() + T.astype('<u4').tobytes() + b''.join(b for _, b in imgs))
    print(json.dumps({'parts': out.parts, 'verts': len(P), 'tris': len(T), 'hidden_body_verts': int(hid[used].sum()), 'sole_mm': round(sole * 1000, 1)}))
main()
