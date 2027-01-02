#!/usr/bin/env python3
"""Bake real motion capture onto a Sailor actor's own bones -> one `.motion` file (src/actormotion.rs plays it).

  bake_motion.py motion.json --bvh <dir of CMU .bvh> --actor ava.actor --out human.motion

Source: CMU Graphics Lab Motion Capture Database (mocap.cs.cmu.edu), free for commercial use, BVH conversion by B. Hahne.
Gaits are cut to ONE clean cycle (best-matching start and end), turned to face forward, phase 0 = left foot furthest forward, so walk, jog and run blend in step.
Every clip stores rotations in the actor's own space (metres, facing -Z); feet are solved back onto the ground with two-bone IK during contact."""
import argparse, json, struct, sys
import numpy as np
from scipy.spatial.transform import Rotation as R, Slerp
from scipy.ndimage import gaussian_filter1d
SC = 0.0254 / 0.45                                                  # CMU units -> metres
SRC = {'pelvis': 'Hips', 'spine_01': 'LowerBack', 'spine_02': 'Spine', 'spine_03': 'Spine1', 'neck_01': 'Neck1', 'head': 'Head'}
for s, L in (('l', 'Left'), ('r', 'Right')):
    SRC.update({f'clavicle_{s}': L + 'Shoulder', f'upperarm_{s}': L + 'Arm', f'lowerarm_{s}': L + 'ForeArm', f'hand_{s}': L + 'Hand', f'thigh_{s}': L + 'UpLeg', f'calf_{s}': L + 'Leg', f'foot_{s}': L + 'Foot', f'ball_{s}': L + 'ToeBase'})
NEXT = {'upperarm': ('Arm', 'ForeArm'), 'lowerarm': ('ForeArm', 'Hand'), 'hand': ('ForeArm', 'Hand'), 'thigh': ('UpLeg', 'Leg'), 'calf': ('Leg', 'Foot')}
TURN = np.array([-1.0, 1.0, -1.0])                                  # source faces +Z, the runtime -Z: half turn about Y

def arc(a, b):
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b); c = np.cross(a, b); return R.from_quat(np.r_[c, 1 + a @ b] / np.linalg.norm(np.r_[c, 1 + a @ b]))

class Bvh:
    def __init__(s, f):
        L = open(f).read().split('\n'); s.names, s.par, off, ch, st, end, i = [], [], [], [], [], False, 0
        while L[i].strip() != 'MOTION':
            w = L[i].split(); i += 1
            if not w: continue
            if w[0] in ('ROOT', 'JOINT'): s.names.append(w[1]); s.par.append(st[-1] if st else -1); cur = len(s.names) - 1
            elif w[0] == 'End': end = True
            elif w[0] == '{': st.append(-9 if end else cur)
            elif w[0] == '}': end = end and st.pop() != -9 if end else (st.pop(), False)[1]
            elif w[0] == 'OFFSET' and not end: off.append([float(x) for x in w[1:4]])
            elif w[0] == 'CHANNELS': ch.append(w[2:])
        n = int(L[i + 1].split()[1]); s.fps = 1 / float(L[i + 2].split()[2]); D = np.array([[float(x) for x in l.split()] for l in L[i + 3:i + 3 + n]]); k = 0; loc = []
        for c in ch:
            a = D[:, k:k + len(c)]; k += len(c)
            if len(c) == 6: s.root = a[:, :3] * SC; a = a[:, 3:]; c = c[3:]
            loc.append(R.from_euler(''.join(x[0] for x in c).upper(), a, degrees=True))
        s.G = []; [s.G.append(loc[j] if p < 0 else s.G[p] * loc[j]) for j, p in enumerate(s.par)]
        s.P = np.zeros((n, len(s.par), 3)); s.P[:, 0] = s.root
        for j, p in enumerate(s.par):
            if p >= 0: s.P[:, j] = s.P[:, p] + s.G[p].apply(np.array(off[j]) * SC)
        s.ix = {n: i for i, n in enumerate(s.names)}

class Body:
    def __init__(s, f):
        b = open(f, 'rb').read(); n = struct.unpack('<I', b[8:12])[0]; B = json.loads(b[12:12 + n])['bones']
        s.names = [x['name'] for x in B]; s.par = [-1 if x['parent'] is None else x['parent'] for x in B]; s.head = np.array([x['head'] for x in B]); s.tail = np.array([x['tail'] for x in B]); s.ix = {n: i for i, n in enumerate(s.names)}
        s.leg = s.head[s.ix['thigh_l'], 1] - s.head[s.ix['foot_l'], 1]
    def fk(s, rot, pelvis):
        """rot: {bone: Rotation stack (global, delta from rest)}; returns bone head positions."""
        F = len(pelvis); P = np.zeros((F, len(s.names), 3)); rr = {}
        for i, n in enumerate(s.names):
            p = s.par[i]; rr[i] = rot[n] if n in rot else (rr[p] if p >= 0 else R.identity(F))
            P[:, i] = s.head[i] if p < 0 else (P[:, p] + rr[p].apply(s.head[i] - s.head[p]))
            if n == 'pelvis': P[:, i] = s.head[i] + pelvis
        return P, rr

def retarget(bv, body, fr):
    """Global bone rotations (delta from the actor's rest) and pelvis offset for source frames `fr`; frame 0 of every CMU BVH is the T-pose."""
    leg = lambda f: bv.P[f, bv.ix['LeftUpLeg'], 1] - bv.P[f, bv.ix['LeftFoot'], 1]; k = body.leg / leg(0); rot = {}
    for b, j in SRC.items():
        d = bv.G[bv.ix[j]][fr] * bv.G[bv.ix[j]][0].inv(); q = d.as_quat(); q[:, [0, 2]] *= -1; d = R.from_quat(q)   # conjugate by the half turn
        st = b[:-2]
        if st in NEXT:
            side = 'Left' if b.endswith('_l') else 'Right'; a, c = (bv.ix[side + x] for x in NEXT[st]); tp = (bv.P[0, c] - bv.P[0, a]) * TURN
            bn = body.ix[b if st != 'hand' else 'lowerarm' + b[-2:]]; d = d * arc(body.tail[bn] - body.head[bn], tp)
        rot[b] = d
    pel = (bv.root[fr] - bv.root[0]) * k * TURN; stand = bv.P[0, 0, 1]; pel[:, 1] = (bv.root[fr][:, 1] - stand) * k
    return rot, pel, k

def level_head(rot, down=4):
    """Subjects hold their chins differently in the calibration pose: bring the clip's average gaze to just under the horizon."""
    f = rot['head'].apply([0, 0, -1.0]).mean(0); a = np.arctan2(f[1], np.hypot(f[0], f[2])) + np.radians(down)
    for b, k in (('head', 1.0), ('neck_01', 0.5)): r = rot[b]; ax = r.apply([1.0, 0, 0]); ax[:, 1] = 0; ax /= np.linalg.norm(ax, axis=1, keepdims=True); rot[b] = R.from_rotvec(-a * k * ax) * r

def yaw(rot, pel, a):
    q = R.from_rotvec([0, a, 0]); return {b: q * r for b, r in rot.items()}, q.apply(pel)

def leg_ik(body, rot, P, side, target):
    """Bend hip and knee so the ankle lands on `target`, keeping the knee's own plane; the foot keeps its rotation."""
    t, c, f = (body.ix[x + side] for x in ('thigh_', 'calf_', 'foot_')); l1 = np.linalg.norm(body.head[c] - body.head[t]); l2 = np.linalg.norm(body.head[f] - body.head[c]); th, ca = [], []
    for i in range(len(P)):
        H, K, A = P[i, t], P[i, c], P[i, f]; T = target[i]; v = T - H; d = np.clip(np.linalg.norm(v), abs(l1 - l2) + 1e-3, (l1 + l2) * 0.9985); u = v / np.linalg.norm(v)
        b = K - H; b = b - u * (b @ u); b = b / np.linalg.norm(b) if np.linalg.norm(b) > 1e-4 else np.array([0, 0, -1.0])
        x = (l1 * l1 - l2 * l2 + d * d) / (2 * d); y = np.sqrt(max(l1 * l1 - x * x, 0)); K2 = H + u * x + b * y; A2 = H + u * d
        th.append(arc(K - H, K2 - H).as_quat()); ca.append(arc(A - K, A2 - K2).as_quat())
    rot['thigh_' + side] = R.from_quat(np.array(th)) * rot['thigh_' + side]; rot['calf_' + side] = R.from_quat(np.array(ca)) * rot['calf_' + side]

def contacts(P, body, fps, ground, speed):
    out = []
    for s in 'lr':
        f, b = P[:, body.ix['foot_' + s]], P[:, body.ix['ball_' + s]]; v = np.linalg.norm(np.gradient(b, axis=0), axis=1) * fps; h = np.minimum(f[:, 1] - body.head[body.ix['foot_' + s], 1], b[:, 1] - body.head[body.ix['ball_' + s], 1]) - ground
        out.append((v < max(0.45, 0.32 * speed)) & (h < 0.05))
    return np.array(out, float).T

def resample(rot, pel, src_t, dst_t):
    return {b: Slerp(src_t, r)(np.clip(dst_t, src_t[0], src_t[-1])) for b, r in rot.items()}, np.stack([np.interp(dst_t, src_t, pel[:, k]) for k in range(3)], 1)

def ground_of(P, body): return np.percentile(np.minimum(P[:, body.ix['ball_l'], 1] - body.head[body.ix['ball_l'], 1], P[:, body.ix['ball_r'], 1] - body.head[body.ix['ball_r'], 1]), 4)

def gait(c, bv, body):
    fr = np.arange(3, len(bv.root)); rot, pel, k = retarget(bv, body, fr); fps = bv.fps
    level_head(rot)
    a0, a1 = [int(x * fps) for x in c.get('range', [0, len(fr) / fps])]; a1 = min(a1, len(fr)); d = pel[a1 - 1] - pel[a0]; rot, pel = yaw(rot, pel, -np.arctan2(-d[0], -d[2]))   # travel -> -Z
    J = [body.ix[x] for x in ('hand_l', 'hand_r', 'foot_l', 'foot_r', 'calf_l', 'calf_r', 'head', 'lowerarm_l', 'lowerarm_r')]; P, _ = body.fk(rot, pel); rel = P[:, J] - P[:, [body.ix['pelvis']]]; vel = np.gradient(rel, axis=0) * fps * 0.08
    F = np.concatenate([rel, vel], 1).reshape(len(rel), -1); lo, hi = [int(x * fps) for x in c['cycle']]; best = (9e9, 0, 0)
    for L in range(lo, hi + 1):
        if a1 - L - 1 <= a0: break
        e = np.linalg.norm(F[a0:a1 - L] - F[a0 + L:a1], axis=1); go = np.linalg.norm((pel[a0 + L:a1] - pel[a0:a1 - L])[:, [0, 2]], axis=1) / (L / fps); e = np.where(go < c.get('min_speed', 0.0), 9e8, e); i = e.argmin()
        if e[i] < best[0]: best = (e[i], a0 + i, L)
    e, s, L = best; N = 48; t = np.arange(L + 1) / L; w = np.arange(N) / N
    rot = {b: r[s:s + L + 1] for b, r in rot.items()}; pel = pel[s:s + L + 1]; d = pel[-1] - pel[0]; rot, pel = yaw(rot, pel, -np.arctan2(-d[0], -d[2])); speed = np.linalg.norm((pel[-1] - pel[0])[[0, 2]]) / (L / fps)
    drift = pel[-1] - pel[0]; pel = pel - np.outer(t, drift) ; pel[:, [0, 2]] -= pel[:, [0, 2]].mean(0)
    for b in rot:                                                    # spread the small start/end mismatch over the cycle
        dq = (rot[b][-1].inv() * rot[b][0]).as_rotvec(); rot[b] = rot[b] * R.from_rotvec(np.outer(t - 0.5, dq))
    rot, pel = resample(rot, pel, t, w); P, _ = body.fk(rot, pel); z = P[:, body.ix['foot_l'], 2] - P[:, body.ix['foot_r'], 2]; r0 = int(z.argmin())
    rot = {b: r[(np.arange(N) + r0) % N] for b, r in rot.items()}; pel = np.roll(pel, -r0, 0)
    P, _ = body.fk(rot, pel); pel[:, 1] -= ground_of(P, body); P, _ = body.fk(rot, pel)
    step = speed * (L / fps) / N; W = P.copy(); W[:, :, 2] -= (np.arange(N) * step)[:, None]           # world path: contacts are judged where the foot really moves
    W3 = np.concatenate([W + [0, 0, N * step], W, W - [0, 0, N * step]]); con = contacts(W3, body, N / (L / fps), 0, speed)[N:2 * N]
    for si, sd in enumerate('lr'):
        f = body.ix['foot_' + sd]; tg = P[:, f].copy(); on = con[:, si] > 0
        if on.any() and not on.all():                               # plant: one fixed world spot per stance, eased in and out
            st = np.where(on & ~np.roll(on, 1))[0]
            for a in st:
                n = 0
                while on[(a + n) % N] and n < N: n += 1
                idx = [(a + q) % N for q in range(n)]; wz = np.array([P[i, f, 2] - q * step for q, i in enumerate(idx)]); wx = np.array([P[i, f, 0] for i in idx]); cz, cx = np.median(wz), np.median(wx)
                for q, i in enumerate(idx): e = min(1, (q + 1) / 3, (n - q) / 3); tg[i, 2] += e * (cz + q * step - tg[i, 2]); tg[i, 0] += e * (cx - tg[i, 0])
        tg[:, 1] = np.maximum(tg[:, 1], body.head[f, 1] - 0.005); leg_ik(body, rot, P, sd, tg)
    return dict(name=c['name'], kind='gait', speed=speed, secs=L / fps, loop=True), rot, pel, con, e

def still(c, bv, body):
    fps = bv.fps; a, b = [int(x * fps) for x in c['range']]; fr = np.arange(max(a, 2), min(b, len(bv.root))); rot, pel, _ = retarget(bv, body, fr)
    level_head(rot) if not (c.get('jump') or c.get('roll')) else None
    if c.get('roll'):                                                # the game carries the body: travel -> -Z, then taken out
        d = pel[-1] - pel[0]; rot, pel = yaw(rot, pel, -np.arctan2(-d[0], -d[2])); pel[:, [0, 2]] -= np.linspace(pel[0], pel[-1], len(pel))[:, [0, 2]]
    f = rot['pelvis'].apply([0, 0, -1.0]).mean(0); rot, pel = (rot, pel) if c.get('roll') else yaw(rot, pel, -np.arctan2(-f[0], -f[2]) + np.radians(c.get('turn', 0)))
    if c.get('center_head'):                                         # remove a subject's habitual head tilt, keep half of the living movement
        for b in ('neck_01', 'head'): m = rot[b].mean(); rot[b] = R.from_rotvec((rot[b] * m.inv()).as_rotvec() * 0.5)
    pel[:, [0, 2]] -= pel[:, [0, 2]].mean(0) if c.get('loop') else pel[0, [0, 2]]
    q = c.get('rate', 1.0); n = int(len(fr) / fps * 30 / q); src = np.arange(len(fr)) / fps / q; rot, pel = resample(rot, pel, src, np.arange(n) / 30.0)
    if c.get('loop'):                                                # cross-fade the tail into the head
        m = min(24, n // 3); w = np.linspace(0, 1, m); w = w * w * (3 - 2 * w)
        for b in rot:
            q = rot[b].as_quat(); h, t = q[:m].copy(), q[n - m:]; h[(h * t).sum(1) < 0] *= -1; x = t * (1 - w[:, None]) + h * w[:, None]; q[:m] = x / np.linalg.norm(x, axis=1, keepdims=True); rot[b] = R.from_quat(q[:n - m])
        pel[:m] = pel[n - m:] * (1 - w[:, None]) + pel[:m] * w[:, None]; pel = pel[:n - m]
    P, _ = body.fk(rot, pel); pel[:, 1] -= ground_of(P, body); P, _ = body.fk(rot, pel); con = contacts(P, body, 30, 0, 0) * (0 if c.get('roll') else 1)
    for sd in 'lr': f = body.ix['foot_' + sd]; tg = P[:, f].copy(); tg[:, 1] = np.maximum(tg[:, 1], body.head[f, 1] - 0.004); leg_ik(body, rot, P, sd, tg)
    return dict(name=c['name'], kind='jump' if c.get('jump') else 'still', speed=0.0, secs=len(pel) / 30.0, loop=bool(c.get('loop')), **({'hit': round((c['hit'] - c['range'][0]) / q, 3)} if 'hit' in c else {})), rot, pel, con, 0

def main():
    ap = argparse.ArgumentParser(); ap.add_argument('spec'); [ap.add_argument(x, required=True) for x in ('--bvh', '--actor', '--out')]; a = ap.parse_args()
    body = Body(a.actor); bones = [b for b in body.names if b in SRC]; heads, blob = [], b''
    for c in json.load(open(a.spec))['clips']:
        h, rot, pel, con, e = (gait if 'cycle' in c else still)(c, Bvh(f"{a.bvh}/{c['src']}.bvh"), body); n = len(pel)
        q = np.stack([rot[b].as_quat() for b in bones], 1)
        for i in range(1, n): fl = (q[i] * q[i - 1]).sum(1) < 0; q[i][fl] *= -1
        P, _ = body.fk(rot, pel); h.update(frames=n, src='CMU ' + c['src']); heads.append(h)
        for i in range(n): blob += np.round(q[i] * 32767).astype('<i2').tobytes() + pel[i].astype('<f4').tobytes() + bytes([int(con[i, 0] > 0), int(con[i, 1] > 0), 0, 0])
        low = min(P[:, body.ix['ball_' + s], 1].min() - body.head[body.ix['ball_' + s], 1] for s in 'lr')
        print(f"{h['name']:>8} {h['src']}: {n} frames, {h['secs']:.2f} s, {h['speed']:.2f} m/s, loop error {e:.3f}, contact {con.mean(0).round(2)}, lowest toe {low*100:.1f} cm")
    hdr = json.dumps({'bones': bones, 'clips': heads, 'license': 'CMU Graphics Lab Motion Capture Database: free for commercial use'}).encode(); open(a.out, 'wb').write(b'SMOT' + struct.pack('<II', 1, len(hdr)) + hdr + blob); print(len(blob) // 1024, 'KB')
if __name__ == '__main__': main()
