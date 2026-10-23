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
  const hero = process.env.HERO || Object.keys(c.models).find(k => c.models[k].anims && c.models[k].anims.some(n => /idle/i.test(n)));
  const snd = Object.keys(c.sounds)[0];
  const tex = Object.keys(c.textures).find(k => c.textures[k].maps && c.textures[k].maps.normal) || Object.keys(c.textures)[0];
  const img = Object.keys(c.images)[0];
  if (!prop || !hero) { console.log("  skip: asset library not installed (run node scripts/fetch-assets.js)"); process.exit(0); }
  ok("referenced() finds only quoted catalog ids", JSON.stringify(A.referenced(`a('${prop}'); b("nope/none"); c(\`${hero}\`)`).models) === JSON.stringify([prop, hero]));
  ok("pack listing shows clips", /anims:/.test(A.listPack(hero.split("/")[0]) || ""));
  const js = `// == Asset smoke ==
const st = document.createElement('div'); st.style.cssText='position:absolute;inset:0'; document.getElementById('app').appendChild(st);
const W = new Studio.World(st, { look:'sunny' });
const t = W.model('${prop}', { pos:[3,0], size:3, solid:true });
const k = W.actor('${hero}', { pos:[0,0], height:1.8 });
W.player(k, { speed:4 });
const scaled = W.model('${prop}', { pos:[-3,0], size:1.5, scale:2 });
${tex ? `const surface = Studio.material('${tex}', {repeat:[2,2]}); const box = new Studio.THREE.Mesh(new Studio.THREE.BoxGeometry(2,2,2), surface); W.add(box,{pos:[0,1,-4]});` : ""}
${img ? `const uiImage = Studio.image('${img}'); uiImage.style.cssText='position:absolute;top:60px;left:12px;width:48px;height:48px'; st.appendChild(uiImage);` : ""}
W.loop(() => {});
window.__assetsTest = {W,k,t,scaled,${tex ? "surface," : ""}${img ? "uiImage," : ""}};
Studio.assets.ready().then(() => { window.__done = { meshes: (() => { let n=0; W.scene.traverse(o => { if (o.isMesh) n++; }); return n; })(), anims: k.anims.length, playing: !!k.mixer, h: +new Studio.THREE.Box3().setFromObject(k).getSize(new Studio.THREE.Vector3()).y.toFixed(2) }; });`;
  const spec = { genre: "open", title: "Assets", theme: { font: Object.keys(require("../src/spec.js").FONTS)[0], palette: { bg: "#fff7e8", surface: "#ffffff", ink: "#2a2018", accent: "#2f8cff", art1: "#d8352f", art2: "#7fbf4d", art3: "#e8c45c", scene: "#cfe6f2" } }, game: { files: { js } } };
  // Include one sound for the later real mute/playback interaction.
  spec.game.files.js += snd ? `\nwindow.__testSoundId='${snd}';` : "";
  const assembled = assemble(spec, { qa: true });
  ok("assembly reports no omitted assets", assembled.assetErrors.length === 0, assembled.assetErrors);
  const inl = JSON.parse((assembled.html.match(/__SAILOR_ASSETS__=(\{.*?\});<\/script>/s) || [])[1] || "{}"), ids = Object.entries(inl).filter(([k]) => k !== "meta").flatMap(([,o]) => Object.keys(o)).sort();
  const expected = Object.values(A.referenced(spec.game.files.js)).flat().sort();
  ok("only named assets and required maps are inlined", JSON.stringify(ids) === JSON.stringify(expected), ids);
  const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await (await b.newContext({ viewport: { width: 1280, height: 1800 } })).newPage();
  const errs = [], net = []; page.on("pageerror", e => errs.push(e.message)); page.on("console", m => { if (m.type() === "error" && !/fonts\.g/.test(m.text())) errs.push(m.text()); });
  page.on("request", r => { if (!/^(data|blob|about):/.test(r.url()) && !/fonts\.g/.test(r.url())) net.push(r.url()); });
  await page.setContent(assembled.html, { waitUntil: "load" });
  await page.waitForFunction(() => window.__done, null, { timeout: 20000 }).catch(() => {});
  await page.waitForTimeout(600);
  const d = await page.evaluate(() => window.__done || null);
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  ok("library models load into the scene", d && d.meshes > 5, d);
  ok("character animations play", d && d.anims > 3 && d.playing, d);
  ok("height option scales the hero to meters", d && Math.abs(d.h - 1.8) < 0.25, d);
  const dimensions = await page.evaluate(() => { const T=Studio.THREE, a=window.__assetsTest; return {size:new T.Box3().setFromObject(a.t).getSize(new T.Vector3()).toArray(), scaled:new T.Box3().setFromObject(a.scaled).getSize(new T.Vector3()).toArray(),colliders:a.W.solids.length}; });
  ok("model scale is applied exactly once", Math.abs(Math.max(...dimensions.scaled)-3)<.01, dimensions);
  ok("solid model adds exactly one finite collider", dimensions.colliders===1, dimensions);
  const z = await page.evaluate(() => window.__assetsTest.k.position.z);
  await page.keyboard.down("s");
  await page.waitForFunction(before => Math.abs(window.__assetsTest.k.position.z-before)>.1, z, {timeout:8000}).catch(() => {});
  await page.keyboard.up("s");
  const moved = await page.evaluate(() => {const a=window.__assetsTest; return {z:a.k.position.z,x:a.k.position.x,speed:a.k.speed};});
  ok("animated hero responds to keyboard without invalid collision positions", Number.isFinite(moved.x)&&Math.abs(moved.z-z)>.1, moved);
  if (tex) {
    const state = await page.evaluate(() => {const m=window.__assetsTest.surface;return {loaded:!!m.map.image&&m.map.image.width>0,normal:!!m.normalMap&&m.normalMap.colorSpace===Studio.THREE.NoColorSpace,repeat:m.map.repeat.toArray(),pending:Studio.assets.pending()};});
    ok("material maps load and linear normals stay linear", state.loaded && (!c.textures[tex].maps || state.normal), state);
    ok("textures are included in readiness", state.pending===0 && JSON.stringify(state.repeat)==="[2,2]", state);
  }
  if (img) ok("UI image is decoded before ready resolves", await page.evaluate(() => window.__assetsTest.uiImage.naturalWidth>0));
  if (snd) {
    await page.evaluate(() => {Kit.setSound(false); window.__mutedSound=Studio.sound(window.__testSoundId);});
    ok("muted games cannot start library audio", await page.evaluate(() => window.__mutedSound===null));
    await page.evaluate(() => {Kit.setSound(true); const b=document.createElement('button'); b.textContent='Play library sound'; b.onclick=()=>{window.__playingSound=Studio.sound(window.__testSoundId,{loop:true});}; document.body.appendChild(b);});
    await page.getByRole('button',{name:'Play library sound'}).click();
    await page.waitForFunction(() => window.__playingSound && window.__playingSound.readyState>=2 && !window.__playingSound.paused, null, {timeout:10000});
    ok("library audio decodes and plays after user input", await page.evaluate(() => !window.__playingSound.paused));
    await page.evaluate(() => Kit.setSound(false));
    ok("mute silences already playing library audio", await page.evaluate(() => window.__playingSound.muted));
  }
  const removal = await page.evaluate(() => {const a=window.__assetsTest; const before=a.W.updaters.length; a.k.dispose(); return {before,after:a.W.updaters.length,removed:a.k.parent===null};});
  await page.waitForTimeout(100);
  ok("retired actors remove their updater and animation tracking", removal.removed&&removal.after===removal.before-1&&await page.evaluate(() => !window.__assetsTest.W.assetModels.includes(window.__assetsTest.k)),removal);
  await page.setViewportSize({width:390,height:780}); await page.waitForTimeout(150);
  ok("canvas stays framed on a phone", await page.evaluate(() => {const c=document.querySelector('.st-canvas');return c.clientWidth>0&&c.clientWidth<=390&&c.clientHeight>0;}));
  if (process.env.SHOT) { await page.evaluate(() => window.__assetsTest.W.scene.add(window.__assetsTest.k)); await page.screenshot({path:process.env.SHOT.replace(/\.png$/, "-phone.png")}); }
  ok("no network requests", net.length === 0, net.slice(0, 3));
  ok("no page errors", errs.length === 0, errs.slice(0, 3));
  ok("no hidden asset loading errors", await page.evaluate(() => Studio.assets.errors().length===0));
  await b.close();
  console.log(pass + " passed, " + fail + " failed"); process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
