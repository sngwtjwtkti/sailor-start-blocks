"use strict";
// Mobile polish pillars (baked AO, camera feel, squash & stretch, collect-to-HUD, bloom + grading) and the physics library,
// exercised in a real Chromium page assembled exactly like a shipped game.
const { chromium } = require(process.env.PW_PATH || "playwright");
const { assemble } = require("../src/assemble.js");
let pass = 0, fail = 0; const ok = (n, c, d) => { if (c) { pass++; console.log("  ok  ", n); } else { fail++; console.log("  FAIL", n, d === undefined ? "" : JSON.stringify(d)); } };
const js = `(async function(){ const stage = document.createElement("div"); stage.style.cssText = "position:absolute;inset:0"; document.getElementById("app").appendChild(stage);
  const W = new Studio.World(stage, { mood: "sunny" }); window.__W = W; const P = await Studio.physics(W); window.__P = P; P.ground(); W.loop(() => {}); window.__ready = true; })();`;
(async () => {
  const spec = { genre: "open", title: "Polish Lab", theme: { font: "Nunito", palette: { bg: "#fff7e8", surface: "#ffffff", ink: "#2a2018", accent: "#2f8cff", art1: "#d8352f", art2: "#7fbf4d", art3: "#e8c45c", scene: "#cfe6f2" } }, game: { files: { js, css: "" } } };
  const { html } = assemble(spec, { qa: true });
  ok("physics library is inlined", html.includes("P.vehicle") && html.includes("P.ragdoll"));
  const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await (await b.newContext({ viewport: { width: 390, height: 780 } })).newPage();
  const errs = []; page.on("pageerror", e => errs.push(e.message)); page.on("console", m => { if (m.type() === "error") errs.push(m.text()); });
  await page.setContent(html, { waitUntil: "load" });
  await page.waitForFunction(() => window.__ready, null, { timeout: 15000 });
  const r = await page.evaluate(async () => {
    const W = window.__W, P = window.__P, T = Studio.THREE, o = {};
    const tick = n => { for (let i = 0; i < n; i++) { for (let j = W.updaters.length - 1; j >= 0; j--) W.updaters[j](1 / 60, i / 60); W.time = (W.time || 0) + 1 / 60; W.step(1 / 60, W.time); } };
    // default store look: bloom + warm grading + baked AO
    o.bloom = W.dna.glow.bloom; o.grade = W.dna.color.grade; o.post = W._postOn;
    const m = new T.Mesh(new T.BoxGeometry(1, 2, 1, 1, 4, 1), new T.MeshStandardMaterial({ color: "#ffffff" })); W.scene.add(m); tick(2);
    const c = m.geometry.attributes.color; o.aoBottom = c && c.getX(0) !== undefined ? Math.min(...Array.from({ length: c.count }, (_, i) => c.getX(i))) : null; o.aoTop = c ? Math.max(...Array.from({ length: c.count }, (_, i) => c.getX(i))) : null;
    o.vertexColors = m.material.vertexColors; o.bloomRT = !!(W._pp && W._pp.b1);
    W.setStyle({ preset: "cinematic", color: { grade: "teal-orange" }, glow: { bloom: 1.2 } }); o.teal = W._pp.mat.uniforms.gain.value.x > 1 && W._pp.mat.uniforms.bloom.value === 1.2;
    // camera feel: FOV punch decays, recoil kick settles
    const f0 = W.camera.fov; W.punch(10); tick(5); o.fovUp = W.camera.fov - f0; tick(120); o.fovBack = Math.abs(W.camera.fov - f0);
    W.kick([0, 1, 0]); o.kick0 = W._kick.length(); tick(60); o.kick1 = W._kick.length();
    // squash & stretch keeps volume and settles back
    const hero = new T.Mesh(new T.SphereGeometry(.5), new T.MeshStandardMaterial()); W.scene.add(hero);
    W.squash(hero, -.4); tick(3); o.sq = [hero.scale.x, hero.scale.y]; o.vol = hero.scale.x * hero.scale.y * hero.scale.z; tick(180); o.rest = hero.scale.y;
    W.collect(hero, { value: 5 }); o.collected = true;
    // physics library
    const crates = P.tower([4, 0, 0], { rows: 4, cols: 2 }); const ball = P.spawn("ball", [0, 6, 0]); tick(120); o.ballY = ball.position()[1];
    o.towerStanding = crates.every(b => b.position()[1] > .3);
    P.explode([4, 0.5, 0], { radius: 6, force: 40 }); tick(30); o.blasted = crates.some(b => b.speed() > 1 || b.position()[1] > 3);
    const a = P.spawn("box", [-6, 6, 0], { type: "fixed", size: [.3, .3, .3] }), bob = P.spawn("ball", [-4, 6, 0], { radius: .3 }); P.joint(a, bob, { type: "rope", length: 2 }); tick(120);
    const bp = bob.position(); o.ropeLen = Math.hypot(bp[0] + 6, bp[1] - 6, bp[2]);
    const rd = P.ragdoll([8, 2, 4]); tick(90); o.ragdollParts = rd.parts.length; o.ragdollFell = rd.head.position()[1] < 2.5;
    const hm = new T.Object3D(); hm.position.set(0, .2, 8); W.scene.add(hm); const ch = P.character(hm, { speed: 5 }); for (let i = 0; i < 60; i++) { ch.update(1 / 60, { x: 1, z: 0 }, false); tick(1); } o.charMoved = hm.position.x > 1.5; o.grounded = ch.grounded;
    const car = new T.Mesh(new T.BoxGeometry(1.6, .5, 3), new T.MeshStandardMaterial()); car.position.set(-8, 1.5, 10); W.scene.add(car); const v = P.vehicle(car); tick(60); const z0 = car.position.z;
    for (let i = 0; i < 90; i++) { v.drive(1, 0, 0); tick(1); } o.carDrove = Math.abs(car.position.z - z0) > .5;
    const pieces = P.shatter(P.spawn("crate", [10, .6, -6]).node, { pieces: 8, life: 0 }); o.pieces = pieces.length;
    P.water({ y: 2 }); const buoy = P.spawn("box", [14, 1, 14], { size: [1, 1, 1] }); tick(240); o.floatY = buoy.position()[1];
    o.overlap = P.overlap([14, buoy.position()[1], 14], 1).length;
    o.fps = W.stats.draws > 0;
    return o;
  });
  ok("store look has bloom, warm grade and post pass", r.bloom > 0 && r.grade === "warm" && r.post && r.bloomRT, r);
  ok("baked AO darkens the base, keeps the top bright", r.aoBottom < .75 && r.aoTop > .9 && r.vertexColors, r);
  ok("any grade + bloom amount is applied", r.teal, r);
  ok("FOV punch zooms then settles", r.fovUp > 2 && r.fovBack < .5, r);
  ok("recoil kick settles", r.kick0 > .9 && r.kick1 < .01, r);
  ok("squash preserves volume and springs back", r.sq[1] < .95 && r.sq[0] > 1 && Math.abs(r.vol - 1) < .05 && Math.abs(r.rest - 1) < .01, r);
  ok("bodies fall and land", r.ballY < 1 && r.ballY > .2, r);
  ok("towers stand, explosions throw them", r.towerStanding && r.blasted, r);
  ok("rope joint holds length", r.ropeLen <= 2.15, r);
  ok("ragdoll collapses", r.ragdollParts === 6 && r.ragdollFell, r);
  ok("character controller walks on ground", r.charMoved && r.grounded, r);
  ok("vehicle drives", r.carDrove, r);
  ok("shatter breaks into pieces", r.pieces === 8, r);
  ok("water floats bodies", r.floatY > 1.2, r);
  ok("overlap query finds bodies", r.overlap >= 1, r);
  ok("no page errors", errs.length === 0, errs);
  await b.close();
  console.log(pass + " passed, " + fail + " failed"); process.exit(fail ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
