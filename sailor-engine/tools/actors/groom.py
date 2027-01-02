"""Grown hair. Instead of a textured shell, thousands of thin ribbons, each carrying a handful of painted strands, are rooted on the scalp and combed through the volume
that a CC0 hair shape describes. `grow(...)` returns ribbons for the head, `brows(...)` for the eyebrows, `strips(...)` paints the strands themselves."""
import cv2, numpy as np
from scipy.spatial import cKDTree

STRIPS = 8
unit = lambda v: v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)

def strips(size, color, rng, strands=15, wave=2.2):
    """RGBA picture, `size` square, of STRIPS columns: strands from root (top) to tip (bottom), each with its own shade, ending at its own length."""
    k = 2; S = size * k; w = S // STRIPS; col = np.zeros((S, S, 3), np.float32); cov = np.zeros((S, S), np.float32); c = np.array([int(color[i:i + 2], 16) for i in (1, 3, 5)], np.float32); y = np.arange(0, S, 8)
    for s in range(STRIPS):
        tone = 0.86 + 0.28 * ((s * 5) % STRIPS) / (STRIPS - 1); n = strands - s % 3 * 3; lay_c = np.zeros((S, w, 3), np.float32); lay_a = np.zeros((S, w), np.float32)
        for q in range(n):
            x0 = (q + 0.5 + rng.uniform(-0.4, 0.4)) / n * w * 0.84 + w * 0.08; end = S * np.clip(rng.normal(0.86, 0.13), 0.5, 0.985); mid = w * 0.5; t = y / S; pull = np.clip(t * S / end, 0, 1) ** 2.2 * 0.55
            x = (x0 + (mid - x0) * pull + np.sin(t * rng.uniform(4, 10) + rng.uniform(0, 6)) * wave * k * t); x = np.clip(x, 3, w - 4); g = tone * rng.uniform(0.72, 1.32); hue = 1 + rng.uniform(-0.05, 0.05); m = y < end
            pts = np.stack([x[m], y[m]], 1); tip = len(pts)
            for a in range(0, tip - 1, 6):
                u = a / tip; th = max(1, int(round(rng.uniform(2.3, 3.6) * k * (1 - 0.65 * u ** 2)))); seg = pts[a:a + 8].round().astype(np.int32); shade = c * g * (0.80 + 0.34 * u); cv2.polylines(lay_c, [seg], False, (float(shade[0] * hue), float(shade[1]), float(shade[2] / hue)), th, cv2.LINE_AA); cv2.polylines(lay_a, [seg], False, 1.0, th, cv2.LINE_AA)
        x = s * w; col[:, x:x + w] = lay_c; cov[:, x:x + w] = lay_a
    bl = cv2.GaussianBlur(np.dstack([col * (cov > 0.5)[:, :, None], (cov > 0.5).astype(np.float32)]), (0, 0), 9); fill = np.where(bl[:, :, 3:] > 0.01, bl[:, :, :3] / np.maximum(bl[:, :, 3:], 1e-3), c); col = np.where((cov > 0.6)[:, :, None], col, fill)
    out = np.dstack([np.clip(col, 0, 255), np.clip(cov, 0, 1) * 255]); return cv2.resize(out, (size, size), interpolation=cv2.INTER_AREA).astype(np.uint8)

def poisson(p, t, n, rng, weight=None):
    """`n` evenly spread points on a mesh: many random ones, thinned until none sit close together."""
    a = np.linalg.norm(np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]]), axis=1) * 0.5
    if weight is not None: a = a * weight
    m = n * 6; f = rng.choice(len(t), m, p=a / a.sum()); u, v = rng.random(m), rng.random(m); o = u + v > 1; u[o], v[o] = 1 - u[o], 1 - v[o]; b = np.stack([1 - u - v, u, v], 1); q = (p[t[f]] * b[:, :, None]).sum(1)
    r = np.sqrt(a.sum() / n) * 0.72; tree = cKDTree(q); alive = np.ones(m, bool); near = tree.query_ball_point(q, r)
    for i in range(m):
        if alive[i]: alive[near[i]] = False; alive[i] = True
    k = np.where(alive)[0]; return q[k], f[k], b[k]

def ribbon(path, nrm, width, strip, rng, v0=0.0, v1=1.0, roll=0.5):
    """path: R x K x 3 centre lines. Two vertices per step; the ribbon lies on the hair's surface with a random roll."""
    R, K, _ = path.shape; d = unit(np.gradient(path, axis=1)); side = unit(np.cross(d, nrm)); up = unit(np.cross(side, d)); a = rng.normal(0, roll, R)[:, None, None]; side = side * np.cos(a) + up * np.sin(a)
    s = np.linspace(0, 1, K); taper = np.interp(s, [0, 0.15, 0.7, 1], [0.8, 1, 0.95, 0.55])[None, :, None]; w = width[:, None, None] * 0.5 * taper; P = np.stack([path - side * w, path + side * w], 2)                 # R K 2 3
    U = np.empty((R, K, 2, 2)); U[..., 0] = ((strip[:, None] + np.array([0.04, 0.96])[None]) / STRIPS)[:, None, :]; U[..., 1] = (v0 + (v1 - v0) * s)[None, :, None]; N = np.repeat(nrm[:, :, None], 2, 2)
    i = (np.arange(R)[:, None] * K + np.arange(K - 1)[None]) * 2; i = i.reshape(-1); T = np.concatenate([np.stack([i, i + 2, i + 1], 1), np.stack([i + 1, i + 2, i + 3], 1)]); return P.reshape(-1, 3), N.reshape(-1, 3), U.reshape(-1, 2), T, np.tile(np.repeat(s, 2), R), np.repeat(np.arange(R), K * 2)

def volume(hp, huv, ht, alpha):
    """Dense points on the part of the hair shape that is really hair."""
    rng = np.random.default_rng(3); a = np.linalg.norm(np.cross(hp[ht[:, 1]] - hp[ht[:, 0]], hp[ht[:, 2]] - hp[ht[:, 0]]), axis=1); f = rng.choice(len(ht), 60000, p=a / a.sum()); u, v = rng.random(60000), rng.random(60000); o = u + v > 1; u[o], v[o] = 1 - u[o], 1 - v[o]; b = np.stack([1 - u - v, u, v], 1)
    q = (hp[ht[f]] * b[:, :, None]).sum(1); uv = (huv[ht[f]] * b[:, :, None]).sum(1); h, w = alpha.shape; return q[alpha[((1 - uv[:, 1]) * (h - 1)).clip(0, h - 1).astype(int), (uv[:, 0] * (w - 1)).clip(0, w - 1).astype(int)] > 120]

def hairline(p, eye, zc):
    """Height above (+) or below (-) the hairline: over the forehead, in at the temples, down the sideburns, round the ears, along the nape."""
    a = np.degrees(np.arctan2(np.abs(p[:, 0]), p[:, 2] - zc)); line = np.interp(a, [0, 22, 40, 52, 62, 69, 79, 83, 110, 117, 132, 180], [0.050, 0.053, 0.047, 0.024, -0.002, -0.026, -0.030, 0.020, 0.014, -0.022, -0.052, -0.060]); return p[:, 1] - eye - line

def short(bp, bn, bt, vol, centre, style, rng, eye, comb_way='side'):
    """Short hair: roots on the scalp, each strand rises into the volume and then follows the comb."""
    n, lo, hi, width, K = {'crop': (6500, 0.006, 0.011, 0.0042, 3), 'afro': (5200, 0.03, 0.07, 0.0060, 9)}.get(style, (6500, 0.020, 0.058, 0.0054, 5))
    skull = bp[bp[:, 1] > eye]; zc = (skull[:, 2].min() + skull[:, 2].max()) * 0.5; centre = np.array([0, eye + 0.015, zc]); tree = cKDTree(vol); mid = bp[bt].mean(1); on = (hairline(mid, eye, zc) > -0.006) & (mid[:, 1] > eye - 0.08) & (np.abs(mid[:, 0]) < np.abs(skull[:, 0]).max() + 0.004)
    q, f, b = poisson(bp, bt[on], n, rng); t = bt[on]; above = hairline(q, eye, zc); keep = above + rng.normal(0, 0.0035, len(q)) > 0; q, f, b, above = q[keep], f[keep], b[keep], above[keep]
    nr = unit((bn[t[f]] * b[:, :, None]).sum(1)); d, i = tree.query(q, 6); thick = ((vol[i] - q[:, None]) * nr[:, None]).sum(2).max(1); thick = np.where(d[:, 0] < 0.09, np.clip(thick, 0.009, 0.08), 0.009); edge = np.clip(above / 0.03, 0, 1); thick = thick * (0.45 + 0.55 * edge); R = len(q); u = unit(q - centre)
    # The comb: from a whorl at the back of the crown, down the sides and the back, forward and across from the parting on top.
    whorl = unit(np.array([0.10, 0.80, -0.55])); away = u - whorl * (u @ whorl)[:, None]; top = np.clip((u[:, 1] - 0.35) / 0.45, 0, 1) * np.clip((u[:, 2] + 0.55) / 0.5, 0, 1); part = np.where(u[:, 0] > 0.28, 1.0, -1.0)
    comb = unit(away) * (1 - top)[:, None] + np.array([0, -0.55, -0.05]) * (1 - top)[:, None] + (np.stack([part * 0.75, np.zeros(R), np.full(R, 0.62)], 1) if comb_way == 'side' else np.stack([part * 0.62, np.full(R, 0.35), np.full(R, -0.62)], 1)) * top[:, None]; comb += rng.normal(0, 0.16, (R, 3)); comb = unit(comb - nr * (comb * nr).sum(1)[:, None])
    L = np.clip(thick * 2.6, lo, hi) * rng.uniform(0.75, 1.2, R); lift = np.clip(thick, 0.004, 0.05) * rng.uniform(0.35, 1.12, R); s = np.linspace(0, 1, K); path = np.empty((R, K, 3)); nn = np.empty((R, K, 3)); p = q - nr * 0.002; path[:, 0] = p; nn[:, 0] = nr; skin = cKDTree(bp); phase = rng.uniform(0, 6.28, R); rad = rng.uniform(0.002, 0.005, R); dr = comb
    if style == 'afro':
        side = comb; other = np.cross(nr, side); turns = rng.uniform(1.2, 2.6, R) * 6.28
        for k in range(K): a = phase + turns * s[k]; path[:, k] = q + nr * (thick * rng.uniform(0.97, 1.0, R) * s[k] * np.clip(rng.uniform(0.9, 1.02, R), 0, 1.02))[:, None] + (side * np.cos(a)[:, None] + other * np.sin(a)[:, None]) * (rad * np.clip(s[k] * 4, 0, 1) * 1.5)[:, None]; nn[:, k] = nr
        return path, nn, width * rng.uniform(0.8, 1.3, R), thick
    for k in range(1, K):
        p = p + dr * (L / (K - 1))[:, None]; _, j = skin.query(p); nk = unit(bn[j] * 0.6 + unit(p - centre) * 0.4); h = ((p - bp[j]) * bn[j]).sum(1); want = lift * np.interp(s[k], [0, 0.35, 0.75, 1], [0, 0.85, 1.0, 0.82]) + 0.0012; p = p + bn[j] * (want - h)[:, None]; path[:, k] = p; nn[:, k] = nk; dr = unit(dr - nk * (dr * nk).sum(1)[:, None] + rng.normal(0, 0.06, (R, 3)))
    return path, nn, width * rng.uniform(0.8, 1.35, R), thick

def traced(hp, hn, huv, ht, alpha, count, K, rng, width, loose):
    """Long hair: strands run down the picture of the hair shape, so every line of it becomes a path in space."""
    h, w = alpha.shape; S = 1024; pos = np.zeros((S, S, 3), np.float32); nor = np.zeros((S, S, 3), np.float32); has = np.zeros((S, S), bool); px = np.stack([huv[:, 0] * (S - 1), (1 - huv[:, 1]) * (S - 1)], 1)
    for t in ht:
        a = px[t]; lo = np.floor(a.min(0)).astype(int).clip(0, S - 1); hi = np.ceil(a.max(0)).astype(int).clip(0, S - 1); xx, yy = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1)); m = np.array([[a[1, 0] - a[0, 0], a[2, 0] - a[0, 0]], [a[1, 1] - a[0, 1], a[2, 1] - a[0, 1]]]); det = np.linalg.det(m)
        if abs(det) < 1e-9: continue
        r = np.linalg.solve(m, np.stack([xx.ravel() - a[0, 0], yy.ravel() - a[0, 1]])); ok = (r[0] > -0.02) & (r[1] > -0.02) & (r.sum(0) < 1.02); X, Y = xx.ravel()[ok], yy.ravel()[ok]; b = np.stack([1 - r[0] - r[1], r[0], r[1]])[:, ok]; pos[Y, X] = (b.T[:, :, None] * hp[t][None]).sum(1); nor[Y, X] = (b.T[:, :, None] * hn[t][None]).sum(1); has[Y, X] = True
    has &= cv2.resize(alpha, (S, S)) > 110; runs = []
    for x in range(S):
        e = np.flatnonzero(np.diff(np.r_[0, has[:, x].astype(int), 0]))
        for a, b in zip(e[::2], e[1::2]):
            if b - a > 24: runs.append((x, a, b - 1, np.linalg.norm(np.diff(pos[a:b:8, x], axis=0), axis=1).sum()))
    runs = np.array(runs); wide = np.array([np.linalg.norm(pos[(int(r[1]) + int(r[2])) // 2, min(int(r[0]) + 1, S - 1)] - pos[(int(r[1]) + int(r[2])) // 2, int(r[0])]) for r in runs]); wide = np.clip(np.where(wide > 0.01, 0.0005, wide), 1e-5, 0.01); pick = runs[rng.choice(len(runs), count, p=wide * runs[:, 3] / (wide * runs[:, 3]).sum())]
    R = count; s = np.linspace(0, 1, K); start = rng.uniform(0, 1, R) ** 1.6 * 0.45; end = np.clip(rng.normal(0.99, 0.05, R), 0.7, 1.0); end = np.where(rng.random(R) < 0.35, rng.uniform(0.6, 1.0, R), end); f = start[:, None] + (end - start)[:, None] * s; Y = pick[:, 1:2] + f * (pick[:, 2] - pick[:, 1])[:, None]; X = np.broadcast_to(pick[:, :1], Y.shape); Yi = Y.round().astype(int); Xi = X.astype(int)
    P = pos[Yi, Xi].astype(float); N = unit(nor[Yi, Xi].astype(float)); off = rng.uniform(-0.25, 1.0, R) * loose; wav = rng.uniform(3, 7, R)[:, None] * s + rng.uniform(0, 6.28, R)[:, None]; side = unit(np.cross(np.gradient(P, axis=1), N)); P = P + N * (off[:, None] * np.sin(np.pi * np.clip(s * 0.9 + 0.08, 0, 1)) + 0.0015)[:, :, None] + side * (np.sin(wav) * 0.0022 * (0.3 + s))[:, :, None]; return P, N, width * rng.uniform(0.8, 1.4, R), f

def brows(p, n, uv, t, alpha, rng, count=900):
    """Eyebrow hairs rooted where the drawn brow is dark: upright near the nose, sweeping outwards along the brow."""
    q, f, b = poisson(p, t, 9000, rng); u = (uv[t[f]] * b[:, :, None]).sum(1); h, w = alpha.shape; a = alpha[((1 - u[:, 1]) * (h - 1)).clip(0, h - 1).astype(int), (u[:, 0] * (w - 1)).clip(0, w - 1).astype(int)] / 255.0
    dens = np.clip(cKDTree(q[a > 0.35]).query_ball_point(q, 0.0016, return_length=True) / 10.0, 0, 1) if (a > 0.35).any() else a; k = np.flatnonzero(dens > 0.12); k = rng.choice(k, min(count, len(k)), replace=False, p=dens[k] / dens[k].sum()); q, f, b = q[k], f[k], b[k]; nr = unit((n[t[f]] * b[:, :, None]).sum(1)); sgn = np.sign(q[:, 0]); ax = np.abs(q[:, 0]); lo, hi = np.percentile(ax, [2, 98]); g = np.clip((ax - lo) / (hi - lo), 0, 1)
    d = np.stack([sgn * (0.25 + 1.1 * g), 1.0 - 1.45 * g, np.zeros(len(q))], 1); d += rng.normal(0, 0.17, d.shape); d = unit(d - nr * (d * nr).sum(1)[:, None]); L = (0.0090 - 0.0020 * g) * rng.uniform(0.75, 1.25, len(q)); s = np.linspace(0, 1, 4); path = q[:, None] + d[:, None] * (L[:, None] * s)[:, :, None] + nr[:, None] * (0.0004 + 0.0016 * np.sin(s * 2.4))[None, :, None]; return path, np.repeat(nr[:, None], 4, 1), np.full(len(q), 0.0024), (f, b)
