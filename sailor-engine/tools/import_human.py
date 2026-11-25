#!/usr/bin/env python3
"""Bake the CC0 MakeHuman base mesh, its morph targets and skin weights into Sailor's human pack.

Usage: import_human.py <makehuman checkout>/makehuman/data <out human.pack>
The pack is little-endian:
  b"SHUM" u32 version
  u32 nv, nv*3 f32 positions (MakeHuman decimetres, +Z forward)
  u32 nq, nq*4 u32 body quads
  u32 nv, nv*(4 u8 joints + 4 u8 weights) mapped to the Sailor rig (helpers copy their nearest body vertex)
  u32 nsurfaces, each: u16 name len, name, u32 nq, nq*4 u32 quads   (tights, skirt and eyelash proxies)
  u32 ngroups, each: u16 name len, name, u32 n, n*u32 vertex ids   (joint centres, eye/hair helpers)
  u32 ntargets, each: u16 name len, name, f32 scale, u32 n, n*(u32 id, 3*i16 delta/scale)
All assets are CC0 (makehumancommunity/makehuman LICENSE.ASSETS.md).
"""
import json, os, struct, sys
src, out = sys.argv[1], sys.argv[2]
V, F, g = [], {}, None
for l in open(os.path.join(src, '3dobjs/base.obj')):
    if l.startswith('v '): V.append([float(x) for x in l.split()[1:4]])
    elif l.startswith('g '): g = l.split()[1]
    elif l.startswith('f '): F.setdefault(g, []).append([int(x.split('/')[0]) - 1 for x in l.split()[1:]])
body = F['body']; nbody = 1 + max(i for f in body for i in f)
# MakeHuman bone -> Sailor rig joint. MakeHuman .L is +X; Sailor faces -Z, so after the 180 degree turn .L is the rig's -X side (3,4,5 / 9,10,11).
def joint(b):
    side = 0 if b.endswith('.L') else 1 if b.endswith('.R') else None
    n = b.split('.')[0]
    arm = [3, 4, 5] if side == 0 else [6, 7, 8]; leg = [9, 10, 11] if side == 0 else [12, 13, 14]
    if n.startswith(('upperarm', 'shoulder')): return arm[0]
    if n.startswith('lowerarm'): return arm[1]
    if n.startswith(('wrist', 'finger', 'metacarpal')): return arm[2]
    if n.startswith('upperleg'): return leg[0]
    if n.startswith('lowerleg'): return leg[1]
    if n.startswith(('foot', 'toe')): return leg[2]
    if n in ('root', 'spine05', 'spine04', 'spine03', 'pelvis'): return 0
    if n in ('spine02', 'spine01', 'clavicle', 'breast'): return 1
    return 2  # neck, head, jaw, face, eyes, tongue
w = json.load(open(os.path.join(src, 'rigs/default_weights.mhw')))['weights']
acc = [dict() for _ in range(len(V))]
for b, lst in w.items():
    j = joint(b)
    for i, x in lst:
        if i < nbody: acc[i][j] = acc[i].get(j, 0.0) + x
import numpy as np
B = np.array(V[:nbody])
for i in range(nbody, len(V)):
    acc[i] = acc[int(np.argmin(((B - np.array(V[i])) ** 2).sum(1)))]
skin = bytearray()
for a in acc:
    top = sorted(a.items(), key=lambda kv: -kv[1])[:4] or [(0, 1.0)]
    s = sum(x for _, x in top); q = [round(255 * x / s) for _, x in top]; q[0] += 255 - sum(q)
    js = [j for j, _ in top] + [0] * (4 - len(top)); q += [0] * (4 - len(q))
    skin += bytes(js) + bytes(q)
groups = {k: sorted({i for f in v for i in f}) for k, v in F.items() if k.startswith(('joint-', 'helper-l-eye', 'helper-r-eye', 'helper-hair', 'helper-l-eyelashes', 'helper-r-eyelashes'))}
groups = {k: v for k, v in groups.items() if 'toe' not in k and 'finger' not in k}
T = os.path.join(src, 'targets')
names = []
for age in ('child', 'young', 'old'):
    for sex in ('female', 'male'): names.append(f'macrodetails/universal-{sex}-{age}-averagemuscle-averageweight')
for sex in ('female', 'male'):
    for v in ('averagemuscle-minweight', 'averagemuscle-maxweight', 'maxmuscle-averageweight', 'minmuscle-averageweight'): names.append(f'macrodetails/universal-{sex}-young-{v}')
    for eth in ('african', 'asian', 'caucasian'): names.append(f'macrodetails/{eth}-{sex}-young')
    names.append(f'macrodetails/proportions/{sex}-young-averagemuscle-averageweight-idealproportions')
for d in ('head', 'eyes', 'nose', 'mouth', 'chin', 'cheek', 'forehead', 'eyebrows', 'neck', 'ears'):
    names += sorted(f'{d}/{f[:-7]}' for f in os.listdir(os.path.join(T, d)) if f.endswith('.target'))
names += sorted(f'expression/units/caucasian/{f[:-7]}' for f in os.listdir(os.path.join(T, 'expression/units/caucasian')) if f.endswith('.target'))
def target(n):
    rows = []
    for l in open(os.path.join(T, n + '.target')):
        p = l.split()
        if len(p) == 4 and not l.startswith('#'): rows.append((int(p[0]), float(p[1]), float(p[2]), float(p[3])))
    return rows
o = bytearray(b'SHUM') + struct.pack('<I', 2)
o += struct.pack('<I', len(V)) + b''.join(struct.pack('<3f', *p) for p in V)
o += struct.pack('<I', len(body)) + b''.join(struct.pack('<4I', *f) for f in body)
o += struct.pack('<I', len(V)) + skin
surf = [k for k in sorted(F) if k in ('helper-tights', 'helper-skirt') or 'eyelashes' in k]
o += struct.pack('<I', len(surf))
for k in surf:
    o += struct.pack('<H', len(k)) + k.encode() + struct.pack('<I', len(F[k])) + b''.join(struct.pack('<4I', *f) for f in F[k])
o += struct.pack('<I', len(groups))
for k, ids in sorted(groups.items()):
    o += struct.pack('<H', len(k)) + k.encode() + struct.pack('<I', len(ids)) + struct.pack(f'<{len(ids)}I', *ids)
o += struct.pack('<I', len(names))
for n in names:
    rows = target(n); m = max((max(abs(r[1]), abs(r[2]), abs(r[3])) for r in rows), default=1.0) or 1.0; s = m / 32767.0
    short = n.split('/')[-1] if not n.startswith('macrodetails/proportions') else 'proportions-' + n.split('/')[-1]
    o += struct.pack('<H', len(short)) + short.encode() + struct.pack('<fI', s, len(rows))
    o += b''.join(struct.pack('<I3h', i, round(x / s), round(y / s), round(z / s)) for i, x, y, z in rows)
open(out, 'wb').write(o)
print(f'{out}: {len(V)} vertices, {len(body)} quads, {len(groups)} groups, {len(names)} targets, {len(o)/1e6:.2f} MB')
