#!/usr/bin/env python3
"""build_player.py <pkg dir> <game.json> <out.html>: one self-contained HTML page that plays a Sailor game."""
import base64, json, sys
pkg, game, out = sys.argv[1:4]
b = lambda p: base64.b64encode(open(p, "rb").read()).decode()
t = open(__file__.replace("build_player.py", "player.template.html")).read()
glue = open(f"{pkg}/engine_core.js").read()
assert "</script" not in glue
glue = glue.replace("export class Player", "class Player").replace("export function ", "function ").replace("export { initSync, __wbg_init as default };", "window.__sailorGlue = { init: __wbg_init, start, files_needed, provide_actor, provide_motion, provide_prop };").replace("import.meta.url", "location.href")
t = t.replace("__WASM__", b(f"{pkg}/engine_core_bg.wasm")).replace("/*__GLUE__*/", glue)
t = t.replace("__GAME__", json.dumps(open(game).read()))
open(out, "w").write(t)
print(out, len(t))
