// Visual DNA: every art-direction preset compiles and renders in Chromium, looks measurably different, and custom DNA is sanitized.
const fs = require("fs"); const path = require("path");
const { chromium } = require(process.env.PW_PATH || "playwright");
const { assemble } = require("../src/assemble.js");
const ex = f => fs.readFileSync(path.join(__dirname, "..", "library", "examples", "sunny-ranch", f), "utf8");
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log("  ok  ", n); } else { fail++; console.log("  FAIL", n, d === undefined ? "" : JSON.stringify(d).slice(0, 400)); } };
(async () => {
  const spec = { genre: "open", title: "Style Lab", theme: { font: "Nunito", palette: { bg: "#fff7e8", surface: "#ffffff", ink: "#2a2018", accent: "#2f8cff", art1: "#d8352f", art2: "#7fbf4d", art3: "#e8c45c", scene: "#cfe6f2" } }, game: { files: { js: ex("game.js"), css: ex("style.css") } } };
  const { html } = assemble(spec, { qa: true });
  const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await (await b.newContext({ viewport: { width: 390, height: 780 }, deviceScaleFactor: 1 })).newPage();
  const errs = []; page.on("pageerror", e => errs.push(e.message)); page.on("console", m => { if (m.type() === "error" || /THREE\.WebGLProgram|shader/i.test(m.text())) errs.push(m.text()); });
  await page.setContent(html, { waitUntil: "load" }); await page.waitForTimeout(1500);
  const r = await page.evaluate(async () => {
    const d = document.createElement("div"); d.style.cssText = "position:absolute;left:0;top:0;width:240px;height:240px;z-index:99"; document.body.appendChild(d);
    const W = new Studio.World(d, { mood: "warm", tufts: 0 }), K = Studio.kit;
    W.add(K.barn({}), { pos: [0, -3] }); W.add(K.tree({ seed: 2 }), { pos: [-5, 1] }); W.add(K.rock({}), { pos: [4, 2] });
    const sample = () => { W.render(); const g = W.renderer.getContext(), px = new Uint8Array(4 * 24 * 24), out = [];
      const c = document.createElement("canvas"); c.width = 24; c.height = 24; const x = c.getContext("2d"); x.drawImage(W.canvas, 0, 0, 24, 24); const im = x.getImageData(0, 0, 24, 24).data;
      let sum = 0, uniq = new Set(); for (let i = 0; i < im.length; i += 4) { out.push(im[i], im[i + 1], im[i + 2]); sum += im[i] + im[i + 1] + im[i + 2]; uniq.add((im[i] >> 3) + "," + (im[i + 1] >> 3) + "," + (im[i + 2] >> 3)); } return { px: out, mean: sum / out.length, uniq: uniq.size }; };
    W.renderer.preserveDrawingBuffer = true;
    const res = {}; const names = Studio.World.styles();
    for (const n of names) { W.setStyle(n); W.render(); res[n] = sample(); res[n].post = !!W._postOn; res[n].mat = (() => { let m = null; W.scene.traverse(o => { if (!m && o.isMesh && o !== W.sky && o !== W.groundMesh && !o.userData.isHull) m = o.material.type; }); return m; })(); let hulls = 0; W.scene.traverse(o => { if (o.userData.isHull && o.visible) hulls++; }); res[n].hulls = hulls; res[n].px = res[n].px; }
    const diff = (a, b) => { let s = 0; for (let i = 0; i < a.length; i++) s += Math.abs(a[i] - b[i]); return s / a.length; };
    const base = res.store.px, dist = {}; for (const n of names) dist[n] = Math.round(diff(base, res[n].px) * 10) / 10;
    let minPair = 1e9, pair = ""; for (let i = 0; i < names.length; i++) for (let j = i + 1; j < names.length; j++) { const v = diff(res[names[i]].px, res[names[j]].px); if (v < minPair) { minPair = v; pair = names[i] + "~" + names[j]; } }
    // custom DNA from a reference image, with junk values that must be sanitized
    W.setStyle({ lighting: { model: "cel", bands: 99 }, outline: { mode: "hull", width: 5, color: "nope" }, color: { palette: ["#3d5a54", "#ff2a4b", "nope", "#16181b"], lock: 7, posterize: -3 }, surface: { grain: 9, pixel: 50 }, motion: { fps: 1000 } });
    const s = W.style();
    // stepped cadence: mixers only advance on steps
    W.setStyle({ preset: "claymation" }); let steps = 0; const fake = { mixer: { update: () => steps++ }, parent: W.scene, _assetWorld: W }; W.assetModels.push(fake); W.scene.children.push(fake);
    for (let i = 0; i < 60; i++) { W.updaters; Studio.__tick ? 0 : 0; }
    return { names, dist, minPair: Math.round(minPair * 10) / 10, pair, info: Object.fromEntries(names.map(n => [n, { post: res[n].post, mat: res[n].mat, hulls: res[n].hulls, uniq: res[n].uniq }])), s, gbUniq: res.gameboy.uniq, noirSat: res.noir.px };
  });
  ok("at least 16 art-direction presets", r.names.length >= 16, r.names);
  ok("every preset renders different from the default store look", r.names.filter(n => n !== "store").every(n => r.dist[n] > 2), r.dist);
  ok("no two presets look the same", r.minPair > 1.5, { min: r.minPair, pair: r.pair });
  ok("cel presets swap to toon shading", r.info.anime.mat === "MeshToonMaterial" && r.info["theatrical-noir"].mat === "MeshToonMaterial", r.info);
  ok("flat presets swap to unlit shading", r.info["retro-ps1"].mat === "MeshBasicMaterial", r.info["retro-ps1"]);
  ok("pbr presets keep original materials (store adds only bloom + grading)", r.info.store.mat === "MeshStandardMaterial" && r.info.store.post && r.info.store.hulls === 0, r.info.store);
  ok("hull outlines attach to meshes", r.info.anime.hulls > 5 && r.info.store.hulls === 0, r.info);
  ok("gameboy palette lock collapses colors", r.gbUniq <= 12, r.gbUniq);
  { let gray = true; const p = r.noirSat; for (let i = 0; i < p.length; i += 3) if (Math.abs(p[i] - p[i + 1]) > 6 || Math.abs(p[i + 1] - p[i + 2]) > 6) { gray = false; break; } ok("noir is fully desaturated", gray); }
  ok("junk custom DNA is clamped", r.s.lighting.bands === 8 && r.s.outline.width === .2 && r.s.outline.color === "#16181b" && r.s.color.palette.length === 3 && r.s.color.lock === 1 && r.s.color.posterize === 2 && r.s.surface.grain === 1 && r.s.surface.pixel === 8 && r.s.motion.fps === 60, r.s);
  const cad = await page.evaluate(() => { const d = document.createElement("div"); d.style.cssText = "position:absolute;width:100px;height:100px"; document.body.appendChild(d);
    const W = new Studio.World(d, { style: "claymation", tufts: 0 }); let n = 0; const g = new Studio.THREE.Group(); g.mixer = { update: () => n++ }; g._assetWorld = W; W.scene.add(g); W.assetModels.push(g);
    let frames = 0, q = [], now = performance.now(); const raf = window.requestAnimationFrame; window.requestAnimationFrame = f => { q.push(f); return 1; };
    W.loop(() => frames++); for (let k = 0; k < 61; k++) { const f = q.shift(); if (f) f(now += 1000 / 60); } window.requestAnimationFrame = raf;
    return { n, frames, preset: d.getAttribute("data-style") }; });
  ok("motion on twos: 12fps animation steps while the loop runs smoothly", cad.frames === 61 && cad.n >= 11 && cad.n <= 13 && cad.preset === "claymation", cad);
  if (process.env.SHOTS) for (const n of ["store", "theatrical-noir", "anime", "comic-halftone", "watercolor", "retro-ps1", "gameboy", "neon-synthwave", "woodblock", "noir"]) {
    await page.evaluate(n => { const W = window.__lab || (window.__lab = new Studio.World(Object.assign(document.body.appendChild(document.createElement("div")), { style: "position:absolute;left:0;top:0;width:390px;height:780px;z-index:100" }), { mood: "warm" })); if (!W._k) { W._k = 1; const K = Studio.kit; W.add(K.barn({}), { pos: [0, -3] }); W.add(K.tree({ seed: 2 }), { pos: [-5, 1] }); W.add(K.tree({ kind: "pine", seed: 4 }), { pos: [6, -2] }); W.add(K.rock({}), { pos: [4, 2] }); W.add(K.fence(8), { pos: [0, 4] }); W.cam.dist = 34; W._snapCamera(); } W.setStyle(n); W.render(); }, n);
    await page.screenshot({ path: path.join(process.env.SHOTS, n + ".png") });
  }
  ok("no shader or page errors", errs.length === 0, errs.slice(0, 3));
  await b.close(); console.log(pass + " passed, " + fail + " failed"); process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
