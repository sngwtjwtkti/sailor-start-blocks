#!/usr/bin/env python3
"""Sailor benchmark: prompts -> specs -> built games -> autopilot playthrough -> checks -> report.json + contact sheet.
Usage: run_bench.py prompts.txt [--out DIR] [--sim-seconds 45]
Checks per game (all must pass):
  valid_spec    spec passes compiler/spec_schema.validate
  size_ok       built page <= 4 MB
  no_errors     no console errors / page errors
  starts        game state reachable and 'playing'
  progress      autopilot kills >= 3 within the sim time (the mechanic works)
  budget_calls  draw calls per frame <= 150
  budget_tris   triangles per frame <= 200000
  not_blank     screenshot has real color variance (not black/white/flat)
  can_end       win or lose reachable when the autopilot keeps playing (<= 4 sim minutes)
"""
import sys, os, json, time, base64, subprocess, argparse, io
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(ROOT, "compiler"))
from spec_from_prompt import spec_from_prompt
from spec_schema import validate
from playwright.sync_api import sync_playwright

CHASSIS = os.path.join(ROOT, "chassis"); GAME = os.path.join(ROOT, "games", "monkey-road-rage")
THREE = os.environ.get("SAILOR_THREE", os.path.join(ROOT, "..", "engine", "library", "vendor", "three.iife.js"))

def build(spec, path):
    sh = open(os.path.join(GAME, "shell.html")).read(); three = open(THREE).read()
    game = "\n".join(open(os.path.join(p)).read() for p in (os.path.join(CHASSIS, "postfx.js"), os.path.join(CHASSIS, "models.js"), os.path.join(GAME, "game.js")))
    html = sh.replace("/*SPEC*/", json.dumps(spec, ensure_ascii=False)).replace("/*THREE*/", three.replace("</script", "<\\/script")).replace("/*GAME*/", game.replace("</script", "<\\/script"))
    open(path, "w").write(html); return len(html.encode())

def stats(png):
    try:
        from PIL import Image; im = Image.open(io.BytesIO(png)).convert("RGB").resize((64, 96)); px = list(im.getdata()); n = len(px)
        m = [sum(p[i] for p in px) / n for i in range(3)]; var = sum(sum((p[i] - m[i]) ** 2 for p in px) / n for i in range(3)) / 3
        return {"mean": [round(x) for x in m], "var": round(var)}
    except Exception as e: return {"error": str(e)}

def play(page, sim_seconds, want_end):
    page.evaluate("__mrr.step(1)"); best = None; log = []
    steps = int(sim_seconds * 60 / 6); t_end = None
    for i in range(steps):
        page.evaluate("__mrr.pilot();__mrr.step(6)")
        if i % 30 == 0: log.append(page.evaluate("__mrr.state"))
        st = page.evaluate("__mrr.state")
        if st["state"] != "playing": t_end = i * 6 / 60; break
    st = page.evaluate("__mrr.state")
    return st, log, t_end

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("prompts"); ap.add_argument("--out", default="/tmp/sailor-bench"); ap.add_argument("--sim-seconds", type=float, default=45); ap.add_argument("--max-end", type=float, default=240); ap.add_argument("--limit", type=int, default=0); a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    prompts = [l.strip() for l in open(a.prompts) if l.strip() and not l.startswith("#")]
    if a.limit: prompts = prompts[:a.limit]
    results = []
    with sync_playwright() as p:
        b = p.chromium.launch(executable_path=os.environ.get("CHROME", "/usr/bin/google-chrome"), headless=True, args=["--no-sandbox", "--use-angle=swiftshader", "--use-gl=angle", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"])
        for i, pr in enumerate(prompts):
            r = {"id": i + 1, "prompt": pr, "checks": {}, "notes": []}; t0 = time.time()
            spec = spec_from_prompt(pr); probs = validate(spec); r["checks"]["valid_spec"] = not probs
            if probs: r["notes"] += probs; results.append(r); continue
            html = os.path.join(a.out, f"g{i+1:02d}.html"); size = build(spec, html); r["size_kb"] = round(size / 1024); r["checks"]["size_ok"] = size <= 4 * 1024 * 1024
            pg = b.new_page(viewport={"width": 390, "height": 780}, has_touch=True); errs = []
            pg.on("console", lambda m, errs=errs: errs.append(m.text[:200]) if m.type == "error" and "GPU stall" not in m.text else None); pg.on("pageerror", lambda e, errs=errs: errs.append("PAGEERROR " + str(e)[:200]))
            try:
                pg.goto("file://" + html + "#still"); pg.wait_for_function("window.__mrr&&window.__mrr.state.state==='playing'", timeout=30000); r["checks"]["starts"] = True
                st, log, t_end = play(pg, a.sim_seconds, True); r["final"] = st
                r["checks"]["progress"] = st["squashed"] >= 3
                calls = max([l["calls"] for l in log] + [st["calls"]]); tris = max([l["tris"] for l in log] + [st["tris"]]); r["calls"], r["tris"] = calls, tris
                r["checks"]["budget_calls"] = calls <= 150; r["checks"]["budget_tris"] = tris <= 200000
                png = base64.b64decode(pg.evaluate("__mrr.shot()").split(",")[1]); open(os.path.join(a.out, f"g{i+1:02d}.png"), "wb").write(png)
                s = stats(png); r["shot"] = s; r["checks"]["not_blank"] = s.get("var", 0) > 300
                ended = st["state"] != "playing"; sim_extra = 0
                while not ended and sim_extra < a.max_end:  # keep playing up to 4 sim minutes
                    for _ in range(40): pg.evaluate("__mrr.pilot();__mrr.step(6)")
                    sim_extra += 40 * 6 / 60; ended = pg.evaluate("__mrr.state.state") != "playing"
                r["checks"]["can_end"] = ended; r["ended_state"] = pg.evaluate("__mrr.state.state")
            except Exception as e: r["notes"].append("exception: " + str(e)[:160]); r["checks"].setdefault("starts", False)
            r["checks"]["no_errors"] = not errs; r["notes"] += errs[:3]; r["seconds"] = round(time.time() - t0); r["pass"] = all(r["checks"].values()); results.append(r); pg.close()
            print(f"[{i+1}/{len(prompts)}] {'PASS' if r['pass'] else 'FAIL'} {pr[:60]}  {json.dumps({k:v for k,v in r['checks'].items() if not v})}", flush=True)
        b.close()
    passed = sum(1 for r in results if r.get("pass")); rep = {"total": len(results), "passed": passed, "rate": round(passed / max(1, len(results)), 3), "results": results}
    json.dump(rep, open(os.path.join(a.out, "report.json"), "w"), indent=1, ensure_ascii=False)
    print(f"\nPASSED {passed}/{len(results)}  report: {os.path.join(a.out, 'report.json')}"); sys.exit(0 if passed == len(results) else 1)
main()
