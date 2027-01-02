#!/usr/bin/env python3
"""build_site.py <pkg dir> <out dir> <covers dir> game...: a page with several games that share one engine, one cast and one prop library.
Every large file is raw deflate (`.bin`), unpacked in the browser; `manifest.json` lists sizes so loading shows real progress."""
import json, os, subprocess, sys, zlib, shutil
pkg, out, covers, games = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]; here = os.path.dirname(os.path.abspath(__file__)); eng = f'{here}/../engine-core'
for d in ('a', 'g', 'c'): os.makedirs(f'{out}/{d}', exist_ok=True)
man = {}
def pack(src, name):
    b = open(src, 'rb').read(); dst = f'{out}/a/{name}.bin'
    if not (os.path.exists(dst) and os.path.getmtime(dst) >= os.path.getmtime(src)):
        c = zlib.compressobj(9, zlib.DEFLATED, -15); open(dst, 'wb').write(c.compress(b) + c.flush())
    man[name] = [os.path.getsize(dst)]
pack(f'{pkg}/engine_core_bg.wasm', 'engine'); info = []
for n in games:
    g = json.load(open(f'{eng}/games/{n}.json')); t = g['templates'].values(); json.dump(g, open(f'{out}/g/{n}.json', 'w'), separators=(',', ':'))
    need = ['engine']
    for k, c in json.loads(subprocess.run([f'{eng}/target/release/engine-core', '--files-needed', f'{eng}/games/{n}.json'], capture_output=True, text=True, check=True).stdout):
        need.append(f'{k}-{c}'); pack(f"{eng}/assets/{dict(actor='actors', motion='actors', prop='props')[k]}/{c}.{k}", need[-1])
    if os.path.exists(f'{covers}/{n}.jpg'): shutil.copy(f'{covers}/{n}.jpg', f'{out}/c/{n}.jpg')
    info.append([n, g['name'], need])
# Props travel in kits: one file for every set of games that share them.
use = {}
for i in info:
    for x in i[2]:
        if x[:5] == 'prop-' or x[:7] == 'motion-': use.setdefault(x, []).append(i[0])
sets = {}
for x, g in sorted(use.items()): sets.setdefault(tuple(g), []).append(x)
k = 0; keep = set()
for g, xs in sorted(sets.items(), key=lambda s: str(s)):
    while xs:
        data = b''; k += 1
        while xs and len(data) + man[xs[0]][0] < 28e6: x = xs.pop(0); man[x] += [f'kit{k}', len(data)]; data += open(f'{out}/a/{x}.bin', 'rb').read()
        open(f'{out}/a/kit{k}.bin', 'wb').write(data); keep.add(f'kit{k}.bin')
send = sorted(keep | {f'{x}.bin' for x in man if len(man[x]) == 1}); json.dump(send, open(f'{out}/send.json', 'w'))
glue = open(f'{pkg}/engine_core.js').read().replace('export { initSync, __wbg_init as default };', 'export { __wbg_init as init };').replace('import.meta.url', 'location.href'); open(f'{out}/engine.js', 'w').write(glue)
t = open(f'{here}/player.template.html').read()
def r(a, b):
    global t
    assert a in t, a[:80]; t = t.replace(a, b, 1)
r('/*__GLUE__*/', 'import * as GLUE from "./engine.js"; window.__sailorGlue = GLUE;')
r('const WASM_B64="__WASM__";\n', '')
r('let GAME=__GAME__;', 'const MAN=__MAN__, GAMES=__GAMES__; let GAME="";')
r('(async()=>{\n  try{', 'const NEED=new Map();let goal=0,have=0;const show=()=>{const k=goal?Math.min(have/goal,1):0;$("bar").firstElementChild.style.cssText=`animation:none;width:${(k*100).toFixed(1)}%`;$("sub").textContent=`${(have/1048576).toFixed(0)} of ${(goal/1048576).toFixed(0)} MB`};\nconst inflate=async s=>new Uint8Array(await new Response(s.pipeThrough(new DecompressionStream("deflate-raw"))).arrayBuffer());\nconst get=async(n,count)=>{const q=await fetch(`a/${n}.bin`);if(!q.ok)throw new Error(n+" "+q.status);const rd=q.body.getReader();return new ReadableStream({async pull(c){const{done,value}=await rd.read();if(done)return c.close();if(count){have+=value.length;show()}c.enqueue(value)}})};\nconst KIT={};const file=async n=>{const[size,kit,at]=MAN[n];if(!kit)return inflate(await get(n,true));KIT[kit]??=(async()=>new Uint8Array(await new Response(await get(kit,true)).arrayBuffer()))();const b=await KIT[kit];return inflate(new Blob([b.subarray(at,at+size)]).stream())};\nconst play=async id=>{$("pick").remove();$("msg").classList.remove("hide");$("t").textContent=GAMES.find(g=>g[0]===id)[1];\n  try{\n    GAME=await (await fetch(`g/${id}.json`)).text();{const ks=new Set();for(const n of GAMES.find(g=>g[0]===id)[2]){const[s,k]=MAN[n];if(k)ks.add(k);else goal+=s}for(const k of ks)goal+=Object.values(MAN).reduce((a,m)=>m[1]===k?a+m[0]:a,0)}show();')
r('await step("decoding engine");const bytes=b64(WASM_B64);await step("compiling engine");', 'const bytes=await file("engine");')
r('await mod.default({module_or_path:bytes});await step("engine compiled");', 'await mod.default({module_or_path:bytes});')
r('const r=await fetch(`${base}/${where[k]}/${n}.${k}`);if(!r.ok)throw new Error(r.status);const b=new Uint8Array(await r.arrayBuffer());', 'const b=await file(`${k}-${n}`);')
r('$("sub").textContent=`loading the world ${++done} / ${need.length} (${(got/1048576).toFixed(1)} MB)`', 'done++')
r('if(parentGame===null&&parent!==window) await new Promise(r=>setTimeout(r,300));', '$("t").textContent="Building the world";$("sub").textContent="The first time takes up to a minute";$("bar").firstElementChild.style.cssText="";')
r('sailorError:s},"*")}\n})();', 'sailorError:s},"*")}\n};\nfor(const b of document.querySelectorAll("[data-play]"))b.onclick=()=>play(b.dataset.play);if(!navigator.gpu)$("nogpu").hidden=false;{const h=location.hash.slice(1).split(",")[0];if(GAMES.some(g=>g[0]===h)&&/auto/.test(location.hash))play(h)}')
r('<title>Sailor Player</title>', '<title>Sailor Arcade</title><meta name="claude:search" content="A playable arcade of 3D games made with the Sailor engine, running in the browser on WebGPU: a medieval village quest, sword fights in a fortress, a haunted manor by lantern light, a lamplighter in the rain and a naval battle. Pick a game and play with keyboard and mouse.">')
r('touch-action:none;', ''); r('<canvas id="c"></canvas>', open(f'{here}/picker.html').read() + '<canvas id="c" style="touch-action:none"></canvas>'); r('<div id="msg">', '<div id="msg" class="hide">')
t = t.replace('__MAN__', json.dumps(man, separators=(',', ':'))).replace('__GAMES__', json.dumps(info)); cards = ''
open(f'{out}/index.html', 'w').write(t); print(len(os.listdir(f'{out}/a')), 'packed files,', round(sum(v[0] for v in man.values()) / 1e6), 'MB;', {i[0]: round(sum(man[x][0] for x in i[2]) / 1e6) for i in info})
