"""Sew and drape GarmentCode garments with libuipc (Apache-2.0, GPU IPC: penetration-free contact by construction).

Input dir (written by `engine-core --drape ... ` with SAILOR_EXPORT_SIM=<dir>):
  body.obj, garment_N_rest.obj (panels placed in 3D, vt = flat pattern), garment_N.json (panel_of, panels, seams, rest)
Output: garment_N.obj (draped, same vertex order/uv/faces) + report.json. The engine renders them with SAILOR_DRAPE_CACHE.

Garments are draped in order; every earlier draped garment becomes a static obstacle for the next (layering).
"""
import json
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


def separate_panels(P, panel_of, obstacle_v, obstacle_n, clearance=0.02, log=print):
    """GarmentCode lays panels near the body but some cut through it (back trouser panels, sleeves).
    IPC needs an intersection-free start, so push each flat panel along +-z (its plane normal) until it clears the obstacle."""
    tree = cKDTree(obstacle_v)
    P = P.copy()
    for pi in np.unique(panel_of):
        k = panel_of == pi
        sign = 1.0 if P[k, 2].mean() >= 0 else -1.0
        moved = 0.0
        for _ in range(200):
            d, i = tree.query(P[k])
            sd = np.einsum("ij,ij->i", P[k] - obstacle_v[i], obstacle_n[i])
            if d.min() >= clearance and (sd > 0).all():
                break
            P[k, 2] += sign * 0.005
            moved += 0.005
        if moved:
            log(f"  panel {pi}: moved {moved*100:.1f} cm along {'+' if sign > 0 else '-'}z to clear the body")
    return P


def vertex_normals(V, F):
    n = np.zeros_like(V)
    fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
    for c in range(3):
        np.add.at(n, F[:, c], fn)
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def drape_one(gi, d, obstacle_V, obstacle_F, out_dir, max_frames=420, log=print):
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
    rest = np.array(meta["rest"], dtype=np.float64)
    seams = np.array(meta["seams"], dtype=np.int64)
    on = vertex_normals(obstacle_V, obstacle_F)
    P = separate_panels(P, panel_of, obstacle_V, on, log=log)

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
    ct.insert(seam_a, seam_b, 0, 1e9, True)

    shell, bend, empty, spc, svs = StrainLimitingBaraffWitkinShell(), DiscreteShellBending(), Empty(), SoftPositionConstraint(), SoftVertexStitch()
    stretch = ElasticModuli2D.youngs_poisson(5e4, 0.49)
    shear = ElasticModuli2D.youngs_poisson(1e1, 0.49)

    # one geometry per panel (rest = the flat pattern, so the drape is measured against real fabric)
    garment_obj = scene.objects().create(f"garment_{gi}")
    panels, slots, local = [], [], np.full(len(P), -1, dtype=np.int64)
    for pi in np.unique(panel_of):
        vid = np.nonzero(panel_of == pi)[0]
        local[vid] = np.arange(len(vid))
        fm = np.all(panel_of[F] == pi, axis=1)
        pf = local[F[fm]]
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
    for a, b in seams:
        pa, pb = panel_of[a], panel_of[b]
        if pa > pb:
            a, b, pa, pb = b, a, pb, pa
        groups.setdefault((pa, pb), []).append([local[a], local[b]])
    stitch_obj = scene.objects().create("stitches")
    for (pa, pb), pairs in groups.items():
        ids = np.array(pairs, dtype=np.int32)
        try:
            sg = svs.create_geometry((slots[slot_of[pa]], slots[slot_of[pb]]), ids, (seam_a, seam_b), 1000.0)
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

    def current():
        X = P.copy()
        for (pi, vid), s in zip(panels, slots):
            X[vid] = np.asarray(s.geometry().positions().view()).reshape(-1, 3)
        return X

    t0, settled, gap = time.time(), None, None
    for f in range(max_frames):
        world.advance()
        world.retrieve()
        if f % 20 == 19 or f == max_frames - 1:
            X = current()
            gap = np.linalg.norm(X[seams[:, 0]] - X[seams[:, 1]], axis=1).max() * 1000
            log(f"  frame {f+1}: max seam gap {gap:.1f} mm, {time.time()-t0:.0f}s")
            if settled is None and gap < 6.0:
                settled = f
            if settled is not None and f - settled >= 90:
                break
    X = current()
    with open(f"{out_dir}/garment_{gi}.obj", "w") as o:
        for p in X:
            o.write(f"v {p[0]:.6f} {p[1]:.6f} {p[2]:.6f}\n")
        o.writelines(vtf)
    st = np.linalg.norm(X[F[:, 0]] - X[F[:, 1]], axis=1) / np.maximum(np.linalg.norm(rest[F[:, 0]] - rest[F[:, 1]], axis=1), 1e-9)
    return X, F, {"garment": gi, "frames": f + 1, "seconds": round(time.time() - t0, 1), "max_seam_gap_mm": round(float(gap), 2),
                  "max_edge_stretch": round(float(st.max()), 3), "sewn": settled is not None}


def run(d, out_dir, log=print):
    os.makedirs(out_dir, exist_ok=True)
    bv, bf, _ = read_obj(f"{d}/body.obj")
    obsV, obsF = bv, bf
    report, n = [], 0
    while os.path.exists(f"{d}/garment_{n}_rest.obj"):
        n += 1
    for gi in range(n):
        log(f"garment {gi}")
        X, F, r = drape_one(gi, d, obsV, obsF, out_dir, log=log)
        log(f"  -> {r}")
        report.append(r)
        obsF = np.vstack([obsF, F + len(obsV)])
        obsV = np.vstack([obsV, X])
    json.dump(report, open(f"{out_dir}/uipc_report.json", "w"), indent=1)
    return report


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
