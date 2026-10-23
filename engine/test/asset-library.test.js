// Asset library: a Studio game that names library ids gets exactly those assets inlined, loads real models and
// animated characters in Chromium under the game CSP, and makes no network requests. Skips when no library is installed.
const fs = require("fs"); const path = require("path");
const { chromium } = require(process.env.PW_PATH || "playwright");
const { assemble } = require("../src/assemble.js");
const A = require("../src/asset-library.js");
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log("  ok  ", n); } else { fail++; console.log("  FAIL", n, d === undefined ? "" : d); } };
(async () => {
  const c = A.catalog();
  const prop = process.env.PROP || Object.keys(c.models).find(k => !c.models[k].anims);
  const hero = Object.keys(c.models).find(k => c.models[k].anims && c.models[k].anims.some(n => /idle/i.test(n)));
  const snd = Object.keys(c.sounds)[0];
  if (!prop || !hero) { console.log("  skip: asset library not installed (run node scripts/fetch-assets.js)"); process.exit(0); }
  ok("referenced() finds only quoted catalog ids", JSON.stringify(A.referenced(`a('${prop}'); b("nope/none"); c(\`${hero}\`)`).models) === JSON.stringify([prop, hero]));
  ok("pack listing shows clips", /anims:/.test(A.listPack(hero.split("/")[0]) || ""));
  const js = `// == Asset smoke ==
const st = document.createElement('div'); st.style.cssText='position:absolute;inset:0'; document.getElementById('app').appendChild(st);
const W = new Studio.World(st, { look:'sunny' });
const t = W.model('${prop}', { pos:[3,0], size:3, solid:true });
const k = W.actor('${hero}', { pos:[0,0], height:1.8 });
W.player(k, { speed:4 });
${snd ? `Studio.sound('${snd}', { volume: 0 });` : ""}
W.loop(() => {});
Studio.assets.ready().then(() => { window.__done = { meshes: (() => { let n=0; W.scene.traverse(o => { if (o.isMesh) n++; }); return n; })(), anims: k.anims.length, playing: !!k.mixer, h: +new Studio.THREE.Box3().setFromObject(k).getSize(new Studio.THREE.Vector3()).y.toFixed(2) }; });`;
  const spec = { genre: "open", title: "Assets", theme: { font: Object.keys(require("../src/spec.js").FONTS)[0], palette: { bg: "#fff7e8", surface: "#ffffff", ink: "#2a2018", accent: "#2f8cff", art1: "#d8352f", art2: "#7fbf4d", art3: "#e8c45c", scene: "#cfe6f2" } }, game: { files: { js } } };
  const { html } = assemble(spec, { qa: true });
  const inl = JSON.parse((html.match(/__SAILOR_ASSETS__=(\{.*?\});<\/script>/s) || [])[1] || "{}"), ids = Object.values(inl).flatMap(o => Object.keys(o)).sort();
  ok("only named assets are inlined", JSON.stringify(ids) === JSON.stringify([prop, hero].concat(snd ? [snd] : []).sort()), ids);
  const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await (await b.newContext({ viewport: { width: 390, height: 780 } })).newPage();
  const errs = [], net = []; page.on("pageerror", e => errs.push(e.message)); page.on("console", m => { if (m.type() === "error" && !/fonts\.g/.test(m.text())) errs.push(m.text()); });
  page.on("request", r => { if (!/^(data|blob|about):/.test(r.url()) && !/fonts\.g/.test(r.url())) net.push(r.url()); });
  await page.setContent(html, { waitUntil: "load" });
  await page.waitForFunction(() => window.__done, null, { timeout: 20000 }).catch(() => {});
  await page.waitForTimeout(600);
  const d = await page.evaluate(() => window.__done || null);
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  ok("library models load into the scene", d && d.meshes > 5, d);
  ok("character animations play", d && d.anims > 3 && d.playing, d);
  ok("height option scales the hero to meters", d && Math.abs(d.h - 1.8) < 0.25, d);
  ok("no network requests", net.length === 0, net.slice(0, 3));
  ok("no page errors", errs.length === 0, errs.slice(0, 3));
  await b.close();
  console.log(pass + " passed, " + fail + " failed"); process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
