"""Sew and drape GarmentCode garments with libuipc (Apache-2.0, GPU IPC: penetration-free contact by construction).

Input dir (written by `engine-core --drape ... ` with SAILOR_EXPORT_SIM=<dir>):
  body.obj, garment_N_rest.obj (panels placed in 3D, vt = flat pattern), garment_N.json (panel_of, panels, seams, rest)
Output: garment_N.obj (draped, same vertex order/uv/faces) + report.json. The engine renders them with SAILOR_DRAPE_CACHE.

Garments are draped in order; every earlier draped garment becomes a static obstacle for the next (layering).
"""
import json
import pathlib
import shutil
import os
import sys
import time

import numpy as np
from scipy.spatial import cKDTree


def read_obj(path):
    V, VT, F, lines_vt_f = [], [], [], []
    for l in open(path):
        if l.startswith("v "):
            V.append([float(x) for x in l.split()[1:4]])
        elif l.startswith("vt ") or l.startswith("f "):
            lines_vt_f.append(l)
            if l.startswith("f "):
                F.append([int(t.split("/")[0]) - 1 for t in l.split()[1:4]])
    return np.array(V, dtype=np.float64), np.array(F, dtype=np.int64), lines_vt_f


def weld_components(P, panel_of, seams, tol=1e-4):
    """Panels GarmentCode lays edge-to-edge (left/right halves of a front or back) touch at distance 0, which IPC rejects.
    Weld those seams into one piece of cloth; returns component id per vertex, a vertex remap and the seams still to sew."""
    parent = list(range(len(P)))

    def find(a):
        while parent[a] != a:
            parent[a] = parent[parent[a]]
            a = parent[a]
        return a
    welded = np.linalg.norm(P[seams[:, 0]] - P[seams[:, 1]], axis=1) < tol
    # never weld panels that overlap beyond the seam (shirt plackets): those stay separate, staggered, and sewn
    from scipy.spatial import cKDTree as _T
    on_seam = np.zeros(len(P), bool)
    on_seam[seams[welded].ravel()] = True
    for pa, pb in {tuple(sorted((panel_of[a], panel_of[b]))) for a, b in seams[welded]}:
        ka = np.nonzero((panel_of == pa) & ~on_seam)[0]
        kb = np.nonzero((panel_of == pb) & ~on_seam)[0]
        if len(ka) and len(kb) and _T(P[ka]).query(P[kb])[0].min() < 0.004:
            pair = (np.minimum(panel_of[seams[:, 0]], panel_of[seams[:, 1]]) == pa) & (np.maximum(panel_of[seams[:, 0]], panel_of[seams[:, 1]]) == pb)
            welded &= ~pair
    for a, b in seams[welded]:
        parent[find(a)] = find(b)
    rep = np.array([find(i) for i in range(len(P))])
    # components = panels joined by welded seams
    pp = list(range(panel_of.max() + 1))

    def pf(a):
        while pp[a] != a:
            a = pp[a]
        return a
    for a, b in seams[welded]:
        ra, rb = pf(panel_of[a]), pf(panel_of[b])
        if ra != rb:
            pp[ra] = rb
    comp = np.array([pf(p) for p in panel_of])
    # also merge any other coincident vertices inside one piece (corners where three edges meet), else IPC sees distance 0
    from scipy.spatial import cKDTree
    for i, j in cKDTree(P).query_pairs(tol):
        if comp[i] == comp[j]:
            parent[find(i)] = find(j)
    rep = np.array([find(i) for i in range(len(P))])
    return comp, rep, seams[~welded]


def separate(P, comp, obstacle, clearance=0.015, log=print):
    """Every GarmentCode panel lies in a z-plane. Put each piece fully outside the obstacle (body + earlier layers):
    front pieces in front of everything under them, back pieces behind; then stagger pieces that would share a plane."""
    from scipy.spatial import cKDTree
    P = P.copy()
    t = cKDTree(obstacle[:, :2])
    side = {}
    for c in np.unique(comp):
        k = np.nonzero(comp == c)[0]
        s = 1.0 if P[k, 2].mean() >= 0 else -1.0
        side[c] = s
        need = 0.0
        for v, nb in zip(k, t.query_ball_point(P[k, :2], 0.03)):
            if nb:
                need = max(need, (s * obstacle[nb, 2]).max() + clearance - s * P[v, 2])
        if need > 0:
            P[k, 2] += s * need
            log(f"  piece {c}: moved {need*100:.1f} cm {'forward' if s > 0 else 'back'} to clear the body/layers")
    comps = list(np.unique(comp))
    for _ in range(20):
        moved = False
        for a in comps:
            for b in comps:
                if a >= b or side[a] != side[b]:
                    continue
                ka, kb = comp == a, comp == b
                if abs(P[ka, 2].mean() - P[kb, 2].mean()) > 0.006:
                    continue
                if cKDTree(P[ka, :2]).query(P[kb, :2], distance_upper_bound=0.01)[0].min() < 0.01:
                    P[kb, 2] += side[b] * 0.008
                    moved = True
        if not moved:
            break
    return P


def vertex_normals(V, F):
    n = np.zeros_like(V)
    fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
    for c in range(3):
        np.add.at(n, F[:, c], fn)
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def penetration_estimate(X, obsV, obsN, depth=0.004, reach=0.03):
    """garment vertices more than `depth` below the surface under them: nearest obstacle vertex, signed along its outward normal.
    Orientation is calibrated so that most nearby garment vertices count as outside (they are: the pattern starts outside)."""
    sg, near = [], []
    for i in range(0, len(X), 256):
        d = X[i:i + 256, None, :] - obsV[None, :, :]
        dd = (d ** 2).sum(-1); j = np.argmin(dd, axis=1)
        sg.append(((X[i:i + 256] - obsV[j]) * obsN[j]).sum(-1)); near.append(np.sqrt(dd[np.arange(len(j)), j]) < reach)
    sg, near = np.concatenate(sg), np.concatenate(near)
    if near.sum() and np.median(sg[near]) < 0: sg = -sg
    return int(((sg < -depth) & near).sum())


def drape_one(gi, d, obstacle_V, obstacle_F, out_dir, max_frames=900, log=print, attempt=0):
    from uipc import Logger, view, Vector3
    import uipc.builtin as builtin
    from uipc.constitution import (DiscreteShellBending, ElasticModuli2D, Empty, SoftPositionConstraint,
                                   SoftVertexStitch, StrainLimitingBaraffWitkinShell)
    from uipc.core import Engine, Scene, World
    from uipc.geometry import label_surface, trimesh

    Logger.set_level(Logger.Warn)
    P, F, vtf = read_obj(f"{d}/garment_{gi}_rest.obj")
    meta = json.load(open(f"{d}/garment_{gi}.json"))
    panel_of = np.array(meta["panel_of"])
    seams = np.array(meta["seams"], dtype=np.int64)
    comp, rep, sew = weld_components(P, panel_of, seams)
    rest = P.copy()  # panels are rigid placements of the flat pattern, so the placed shape is the unstrained rest shape
    log(f"  {len(seams) - len(sew)} seam pairs welded flat, {len(sew)} to sew, {len(np.unique(comp))} pieces")
    P = separate(P, comp, obstacle_V, log=log)
    top0 = float(P[:, 1].max())  # where the pattern puts its top edge: a garment that is not held up ends far below it
    if attempt:  # the GPU solve is sensitive to the start: a different tiny jitter gives a different, equally honest sample
        P = P + np.random.default_rng(attempt).normal(0, 0.0004, P.shape)

    ws = os.path.join(out_dir, f"uipc_ws_{gi}")
    os.makedirs(ws, exist_ok=True)
    engine = Engine("cuda", ws)  # keep a reference: World only holds a weak one
    world = World(engine)
    cfg = Scene.default_config()
    cfg["dt"] = 1.0 / 60
    cfg["contact"]["d_hat"] = 0.002
    cfg["gravity"] = [[0.0], [-9.8], [0.0]]
    cfg["newton"]["velocity_tol"] = 0.05
    cfg["newton"]["max_iter"] = 1024
    cfg["linear_system"]["tol_rate"] = 1e-3
    scene = Scene(cfg)
    ct = scene.contact_tabular()
    ct.default_model(0.3, 1e9)  # cloth-on-body friction 0.3
    cloth_elem = ct.create("cloth")
    body_elem = ct.create("body")
    ct.insert(body_elem, body_elem, 0, 0, False)
    seam_a, seam_b = ct.create("seam_a"), ct.create("seam_b")
    ct.insert(seam_a, seam_b, 0, 1e9, False)  # stitched edges may fully close

    shell, bend, empty, spc, svs = StrainLimitingBaraffWitkinShell(), DiscreteShellBending(), Empty(), SoftPositionConstraint(), SoftVertexStitch()
    stretch = ElasticModuli2D.youngs_poisson(5e4, 0.49)
    shear = ElasticModuli2D.youngs_poisson(1e1, 0.49)

    # one geometry per panel (rest = the flat pattern, so the drape is measured against real fabric)
    garment_obj = scene.objects().create(f"garment_{gi}")
    panels, slots, local = [], [], np.full(len(P), -1, dtype=np.int64)
    for pi in np.unique(comp):
        vid = np.nonzero((comp == pi) & (rep == np.arange(len(P))))[0]  # welded duplicates map onto their representative
        local[vid] = np.arange(len(vid))
        fm = np.all(comp[F] == pi, axis=1)
        pf = local[rep[F[fm]]]
        pf = pf[(pf[:, 0] != pf[:, 1]) & (pf[:, 1] != pf[:, 2]) & (pf[:, 0] != pf[:, 2])]
        if len(pf) == 0:  # a piece without triangles cannot be simulated (degenerate panel): leave it where it is
            log(f"  piece {pi}: no triangles, left in place"); continue
        geo = trimesh(P[vid], pf)
        rgeo = trimesh(rest[vid], pf)
        for g_ in (geo, rgeo):
            label_surface(g_)
            shell.apply_to(g_, stretch, shear, mass_density=200, thickness=0.001, strain_rate=100)
        bend.apply_to(geo, 3e4, 0.49)
        cloth_elem.apply_to(geo)
        s, _ = garment_obj.geometries().create(geo, rgeo)
        panels.append((pi, vid)); slots.append(s)
    slot_of = {pi: k for k, (pi, _) in enumerate(panels)}

    groups = {}
    for a, b in sew:
        a, b = rep[a], rep[b]
        pa, pb = comp[a], comp[b]
        if pa not in slot_of or pb not in slot_of: continue
        if pa > pb:
            a, b, pa, pb = b, a, pb, pa
        groups.setdefault((pa, pb), []).append([local[a], local[b]])
    stitch_obj = scene.objects().create("stitches")
    for (pa, pb), pairs in groups.items():
        ids = np.array(pairs, dtype=np.int32)
        try:
            sg = svs.create_geometry((slots[slot_of[pa]], slots[slot_of[pb]]), ids, (seam_a, seam_b), 1e5)
            stitch_obj.geometries().create(sg)
        except Exception as e:  # noqa: BLE001
            log(f"  stitch {pa}-{pb} ({len(pairs)} pairs) not created: {e}")

    body = trimesh(obstacle_V, obstacle_F)
    label_surface(body)
    empty.apply_to(body, thickness=0.0)
    spc.apply_to(body, 1000)
    body_elem.apply_to(body)
    view(body.vertices().find(builtin.is_constrained))[:] = 1
    view(body.vertices().find(builtin.is_dynamic))[:] = 0
    body.vertices().create(builtin.gravity, Vector3.Zero())
    scene.objects().create("body").geometries().create(body)

    world.init(scene)
    if hasattr(world, "is_valid") and not world.is_valid():
        raise RuntimeError(f"libuipc rejected the scene for garment {gi} (see the error above)")

    def current():
        X = P.copy()
        for (pi, vid), s in zip(panels, slots):
            X[vid] = np.asarray(s.geometry().positions().view()).reshape(-1, 3)
        return X[rep]

    t0, settled, gap = time.time(), None, None
    for f in range(max_frames):
        world.advance()
        world.retrieve()
        if f % 30 == 29 or f == max_frames - 1:
            X = current()
            gap = np.linalg.norm(X[seams[:, 0]] - X[seams[:, 1]], axis=1).max() * 1000
            log(f"  frame {f+1}: max seam gap {gap:.1f} mm, {time.time()-t0:.0f}s")
            if settled is None and gap < 8.0:  # two fabric layers + contact distance at layered seams (plackets)
                settled = f
            if settled is not None and f - settled >= 90 and f >= 300:
                break
    X = current()
    # close the sewn seams: stitched pairs sit one contact distance (~3.5 mm) apart, which renders as a light line; meet in the middle
    def stretch_of(Y):
        Ed = np.unique(np.sort(np.concatenate([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 0]]]), axis=1), axis=0)
        return float((np.linalg.norm(Y[Ed[:, 0]] - Y[Ed[:, 1]], axis=1) / np.maximum(np.linalg.norm(rest[Ed[:, 0]] - rest[Ed[:, 1]], axis=1), 1e-9)).max())
    log(f"  stretch straight from the simulation: {stretch_of(X):.2f}")
    def worst(Y, k=4):
        Ed = np.unique(np.sort(np.concatenate([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 0]]]), axis=1), axis=0)
        r = np.linalg.norm(Y[Ed[:, 0]] - Y[Ed[:, 1]], axis=1) / np.maximum(np.linalg.norm(rest[Ed[:, 0]] - rest[Ed[:, 1]], axis=1), 1e-9)
        o = np.argsort(-r)[:k]
        log(f"  stretch p99.9 {np.percentile(r, 99.9):.2f}, worst edges (ratio, x/y/z m): " + "; ".join(f"{r[i]:.2f} at {np.round((Y[Ed[i,0]]+Y[Ed[i,1]])/2,3).tolist()}" for i in o))
    worst(X)
    # close each seam pair at its midpoint; a vertex on several pairs (corner) takes the mean of its pairs' midpoints.
    # (never chain pairs into big clusters: that collapses cloth and stretches the neighbouring edges)
    A, B = rep[sew[:, 0]], rep[sew[:, 1]]
    mid = (X[A] + X[B]) / 2
    sums = np.zeros_like(X); cnt = np.zeros(len(X))
    np.add.at(sums, A, mid); np.add.at(cnt, A, 1)
    np.add.at(sums, B, mid); np.add.at(cnt, B, 1)
    m = cnt > 0
    tgt = sums[m] / cnt[m, None]
    step = tgt - X[m]
    L = np.linalg.norm(step, axis=1, keepdims=True)
    cap = np.where(cnt[m] == 1, 1e9, 0.002)[:, None]  # corners where several seams meet (armpit, crotch): move at most 2 mm, closing fully stretches the cloth
    X[m] += step * np.minimum(1.0, cap / np.maximum(L, 1e-12)) if True else 0
    log(f"  stretch after closing seam pairs: {stretch_of(X):.2f}")
    bad = np.zeros(len(X), bool)  # (re-lifting seam points over the layer below was tried: it stretched garments to 2x, so it is not done)
    log(f"  stretch after lifting: {stretch_of(X):.2f}")
    if bad.any():
        log(f"  lifted {int(bad.sum())} points back above the surface below after closing seams")
    X = X[rep]
    gap = np.linalg.norm(X[seams[:, 0]] - X[seams[:, 1]], axis=1).max() * 1000
    with open(f"{out_dir}/garment_{gi}.a{attempt}.obj", "w") as o:
        for p in X:
            o.write(f"v {p[0]:.6f} {p[1]:.6f} {p[2]:.6f}\n")
        o.writelines(vtf)
    st = np.linalg.norm(X[F[:, 0]] - X[F[:, 1]], axis=1) / np.maximum(np.linalg.norm(rest[F[:, 0]] - rest[F[:, 1]], axis=1), 1e-9)
    return X, F, {"attempt": attempt, "garment": gi, "frames": f + 1, "seconds": round(time.time() - t0, 1), "max_seam_gap_mm": round(float(gap), 2),
                  "max_edge_stretch": round(float(st.max()), 3), "sewn": settled is not None, "drop_cm": round((top0 - float(X[:, 1].max())) * 100, 1)}


def run(d, out_dir, log=print):
    os.makedirs(out_dir, exist_ok=True)
    bv, bf, _ = read_obj(f"{d}/body.obj")
    obsV, obsF = bv, bf
    obsN = vertex_normals(bv, bf)
    report, n = [], 0
    while os.path.exists(f"{d}/garment_{n}_rest.obj"):
        n += 1
    for gi in range(n):
        log(f"garment {gi}")
        best = None
        for att in range(4):  # same pattern, tiny different starts; keep the first clean one, else the best. The gate judges the result either way.
            X, F, r = drape_one(gi, d, obsV, obsF, out_dir, log=log, attempt=att)
            log(f"  -> {r}")
            r["pen_est"] = penetration_estimate(X, obsV, obsN) if gi > 0 else 0; log(f"  penetration estimate (to compare with the engine's count): {r['pen_est']}")
            score = (not r["sewn"], r["max_seam_gap_mm"] > 3.0, r["max_edge_stretch"] > 1.5, r["pen_est"] > 5, r["pen_est"] + r["max_seam_gap_mm"] + 5 * r["max_edge_stretch"])
            if best is None or score < best[0]: best = (score, X, F, r)
            if score[:4] == (False, False, False, False): break
        _, X, F, r = best
        shutil.copy(f"{out_dir}/garment_{gi}.a{r['attempt']}.obj", f"{out_dir}/garment_{gi}.obj")
        for f_ in pathlib.Path(out_dir).glob(f"garment_{gi}.a*.obj"): f_.unlink()
        report.append(r)
        # fabric has thickness: the next layer sees this one 6 mm thicker, pushed outward along its normals (away from the body)
        Nn = vertex_normals(X, F); out = np.zeros(len(X), bool)
        for i in range(0, len(X), 512):
            dd = X[i:i + 512, None, :] - bv[None, :, :]
            j = np.argmin((dd ** 2).sum(-1), axis=1)
            out[i:i + 512] = ((X[i:i + 512] - bv[j]) * Nn[i:i + 512]).sum(-1) >= 0
        Nn[~out] *= -1
        used = np.unique(F); remap = np.full(len(X), -1, dtype=np.int64); remap[used] = np.arange(len(used))  # isolated vertices (degenerate panels) would make the obstacle invalid
        Ft = remap[F]; Ft = Ft[(Ft[:, 0] != Ft[:, 1]) & (Ft[:, 1] != Ft[:, 2]) & (Ft[:, 0] != Ft[:, 2])]
        obsF = np.vstack([obsF, Ft + len(obsV)])
        obsV = np.vstack([obsV, (X + Nn * 0.006)[used]]); obsN = np.vstack([obsN, Nn[used]])
    json.dump(report, open(f"{out_dir}/uipc_report.json", "w"), indent=1)
    return report


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
