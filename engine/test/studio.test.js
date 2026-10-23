// Sailor Studio chassis: assembles the Sunny Ranch exemplar as a real open game and plays it in Chromium.
const fs = require("fs"); const path = require("path");
const { chromium } = require(process.env.PW_PATH || "playwright");
const { assemble } = require("../src/assemble.js");
const ex = f => fs.readFileSync(path.join(__dirname, "..", "library", "examples", "sunny-ranch", f), "utf8");
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log("  ok  ", n); } else { fail++; console.log("  FAIL", n, d === undefined ? "" : d); } };
(async () => {
  const spec = { genre: "open", title: "Sunny Ranch", theme: { font: Object.keys(require("../src/spec.js").FONTS || { Nunito: 1 })[0] || "Nunito", palette: { bg: "#fff7e8", surface: "#ffffff", ink: "#2a2018", accent: "#2f8cff", art1: "#d8352f", art2: "#7fbf4d", art3: "#e8c45c", scene: "#cfe6f2" } }, game: { files: { js: ex("game.js"), css: ex("style.css") } } };
  const { html } = assemble(spec, { qa: true });
  ok("Studio and three.js are inlined", /Studio=\{World/.test(html.replace(/\s/g, "")) || html.includes("root.Studio = {"));
  ok("no external scripts", !/<script[^>]+src=/.test(html));
  const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await (await b.newContext({ viewport: { width: 390, height: 780 }, deviceScaleFactor: 1 })).newPage();
  const errs = []; page.on("pageerror", e => errs.push(e.message)); page.on("console", m => { if (m.type() === "error") errs.push(m.text()); });
  await page.setContent(html, { waitUntil: "load" });
  await page.waitForTimeout(2500);
  const st = () => page.evaluate(() => window.Kit && Kit.__hooks ? Kit.__hooks.state() : (window.__SAILOR_HOOKS__ ? window.__SAILOR_HOOKS__.state() : null));
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  const s0 = await page.evaluate(() => ({ studio: !!window.Studio, three: !!window.THREE, quest: !!document.querySelector(".st-quest"), coins: document.querySelector(".st-coins b") && document.querySelector(".st-coins b").textContent }));
  ok("Studio world boots", s0.studio && s0.three, s0);
  ok("HUD shows coins and quest", s0.quest && s0.coins === "40", s0);
  const draws = await page.evaluate(() => { const c = document.querySelector(".st-canvas"); return c && c.width > 0; });
  ok("3D canvas renders", draws);
  const fx = await page.evaluate(async () => {
    const d = document.createElement("div"); d.style.cssText = "position:absolute;inset:0;width:300px;height:300px"; document.body.appendChild(d);
    const W = new Studio.World(d, { mood: "dungeon", tufts: 0 }); const r = { exposure: W.renderer.toneMapping === THREE.ACESFilmicToneMapping && W.renderer.toneMappingExposure, soft: W.renderer.shadowMap.type === THREE.PCFSoftShadowMap };
    W.setMood("neon"); r.neonRim = W.rim.intensity; r.neonFog = W.scene.fog.far;
    const before = W.scene.children.length; ["dust", "sparks", "sparkles", "poof", "confetti", "hit"].forEach(k => W.vfx([0, 0], k)); r.spawned = W.scene.children.length - before;
    W.shake(.8, .3); r.trauma0 = W._trauma;
    for (let i = 0; i < 150; i++) { for (let j = W.updaters.length - 1; j >= 0; j--) W.updaters[j](1 / 60, i / 60); W.step(1 / 60, i / 60); }
    r.left = W.scene.children.length - before; r.trauma1 = W._trauma; r.live = W._vfxLive; return r;
  });
  ok("dungeon mood uses filmic exposure 1.25 and soft shadows", fx.exposure === 1.25 && fx.soft, fx);
  ok("neon mood switches live with rim light and fog", fx.neonRim === 1.6 && fx.neonFog === 95, fx);
  ok("each VFX kind spawns particles", fx.spawned === 10 + 16 + 20 + 14 + 40 + 10, fx);
  ok("VFX particles clean up after their life", fx.left === 0 && fx.live === 0, fx);
  ok("shake decays to rest", fx.trauma0 === .8 && fx.trauma1 === 0, fx);
  ok("no page errors", errs.length === 0, errs.slice(0, 3));
  await b.close();
  console.log(pass + " passed, " + fail + " failed"); process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
