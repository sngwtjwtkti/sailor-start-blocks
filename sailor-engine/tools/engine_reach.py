#!/usr/bin/env python3
"""How much of the engine can a running game actually reach?
Walks module references from the game runtime (game, game2d, sim, renderer, web) over non-test code and lists every module no game can touch.
  python3 sailor-engine/tools/engine_reach.py [--min PERCENT]   exits 1 when reach falls below PERCENT (use as a CI ratchet)"""
import glob, os, re, sys
S = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../engine-core/src'); src = {}
for f in glob.glob(S + '/**/*.rs', recursive=True):
    rel = os.path.relpath(f, S)
    if rel.endswith('tests.rs') or rel in ('lib.rs', 'main.rs'): continue
    t = open(f).read(); i = re.search(r'#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub )?mod \w+ *\{', t)
    m = rel.split('/')[0].replace('.rs', ''); src[m] = src.get(m, '') + re.sub(r'//.*', '', t[:i.start()] if i else t) + '\n'
L = {m: t.count('\n') for m, t in src.items()}
D = {m: {n for n in src if n != m and (re.search(r'(?<![\w.])' + n + '::', t) or re.search(r'use (?:crate|super)::[^;]*\b' + n + r'\b', t))} for m, t in src.items()}
seen = {'game', 'game2d', 'sim', 'renderer', 'web'}; q = list(seen)
while q:
    for n in D[q.pop()] - seen: seen.add(n); q.append(n)
a, b = sum(L[m] for m in seen), sum(L.values()); pct = 100 * a / b
print(f'{a} of {b} non-test lines reachable from a running game: {pct:.1f}%')
print('unreachable:', ', '.join(f'{m} ({L[m]})' for m in sorted(set(L) - seen, key=lambda m: -L[m])))
if '--min' in sys.argv and pct < float(sys.argv[sys.argv.index('--min') + 1]): sys.exit(1)
