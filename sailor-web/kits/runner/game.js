/* Sailor kit: runner — 3-lane endless runner driven entirely by window.__SPEC. Uses chassis/postfx.js + chassis/models.js. */
(function () {
"use strict";
const T = THREE, $ = id => document.getElementById(id);
const SPEC = window.__SPEC;
const CFG = { win: SPEC.rules.win.distance, lives: SPEC.rules.lose.lives, v0: SPEC.player.speed, v1: SPEC.player.maxSpeed, gap: SPEC.track.gap, coinEvery: SPEC.track.coinEvery };
const LANES = [-2.2, 0, 2.2], GRAV = 34, JUMP = 12.5;
const hash = location.hash, LOW = /low/.test(hash) || matchMedia("(pointer:coarse)").matches;
const rnd = (a, b) => a + Math.random() * (b - a), clamp = (v, a, b) => Math.max(a, Math.min(b, v)), lerp = (a, b, t) => a + (b - a) * t;
const TH = SailorModels.theme(SPEC.arena.theme);

// ---------- renderer / scene ----------
const cv = $("c");
const renderer = new T.WebGLRenderer({ canvas: cv, antialias: !LOW, powerPreference: "high-performance", preserveDrawingBuffer: /still/.test(hash) });
renderer.info.autoReset = false; renderer.setPixelRatio(Math.min(devicePixelRatio || 1, LOW ? 1.5 : 2));
renderer.shadowMap.enabled = true; renderer.shadowMap.type = T.PCFSoftShadowMap;
renderer.outputColorSpace = T.SRGBColorSpace; renderer.toneMapping = T.ACESFilmicToneMapping; renderer.toneMappingExposure = 1.05;
const scene = new T.Scene(); scene.background = new T.Color("#8fd3ff"); scene.fog = new T.Fog(TH.fog, 30, 120);
const camera = new T.PerspectiveCamera(62, 1, .1, 200);
scene.add(new T.HemisphereLight("#dff3ff", "#6a9a4a", 1.6));
const sun = new T.DirectionalLight("#fff1d0", 2.4); sun.castShadow = true; sun.shadow.mapSize.set(LOW ? 1024 : 2048, LOW ? 1024 : 2048); sun.shadow.bias = -.0004;
Object.assign(sun.shadow.camera, { left: -10, right: 10, top: 14, bottom: -10, near: 1, far: 70 }); scene.add(sun, sun.target);
const FX = SailorFX.create(renderer, scene, camera, { low: LOW, post: !/nopost/.test(hash) });
FX.setSky({ top: TH.skyTop, hor: TH.skyHor });
const mat = (c, o = {}) => new T.MeshStandardMaterial(Object.assign({ color: c, roughness: .7, metalness: 0 }, o));

// ---------- world: ground + road (planes follow the player, textures tile on a snapped period) ----------
function groundTex() {
  const s = 512, c = document.createElement("canvas"); c.width = c.height = s; const g = c.getContext("2d");
  g.fillStyle = TH.base; g.fillRect(0, 0, s, s);
  for (let i = 0; i < 8000; i++) { const x = Math.random() * s, y = Math.random() * s, l = rnd(3, 9); g.strokeStyle = TH.ground[(i % 4) + 1]; g.globalAlpha = .55; g.lineWidth = 1.2; g.beginPath(); g.moveTo(x, y); g.lineTo(x + rnd(-2, 2), y - l); g.stroke(); }
  for (let i = 0; i < 60; i++) { g.globalAlpha = .9; g.fillStyle = TH.flowers[i % TH.flowers.length]; g.beginPath(); g.arc(Math.random() * s, Math.random() * s, 1.6, 0, 7); g.fill(); }
  const t = new T.CanvasTexture(c); t.wrapS = t.wrapT = T.RepeatWrapping; t.repeat.set(8, 8); t.colorSpace = T.SRGBColorSpace; t.anisotropy = 4; return t;
}
const GP = 300 / 8; // ground tile period in world units
const ground = new T.Mesh(new T.PlaneGeometry(300, 300), new T.MeshStandardMaterial({ map: groundTex(), roughness: 1 })); ground.rotation.x = -Math.PI / 2; ground.receiveShadow = true; scene.add(ground);
function roadTex() {
  const w = 256, h = 256, c = document.createElement("canvas"); c.width = w; c.height = h; const g = c.getContext("2d");
  g.fillStyle = "#4a4d57"; g.fillRect(0, 0, w, h);
  for (let i = 0; i < 2500; i++) { g.fillStyle = `rgba(${rnd(0, 255) | 0},${rnd(0, 255) | 0},${rnd(0, 255) | 0},.05)`; g.fillRect(Math.random() * w, Math.random() * h, 3, 3); }
  g.fillStyle = "#e9e4cf"; for (const x of [w / 3, 2 * w / 3]) g.fillRect(x - 3, 20, 6, h * .5);
  g.fillStyle = "#f0c64a"; g.fillRect(2, 0, 6, h); g.fillRect(w - 8, 0, 6, h);
  const t = new T.CanvasTexture(c); t.wrapS = t.wrapT = T.RepeatWrapping; t.repeat.set(1, 30); t.colorSpace = T.SRGBColorSpace; t.anisotropy = 8; return t;
}
const road = new T.Mesh(new T.PlaneGeometry(7.4, 120), new T.MeshStandardMaterial({ map: roadTex(), roughness: .85 })); road.rotation.x = -Math.PI / 2; road.position.y = .02; road.receiveShadow = true; scene.add(road);
const verge = new T.Mesh(new T.BoxGeometry(.5, .12, 120), mat(TH.patch, { roughness: 1 })), verge2 = verge.clone(); verge.position.set(-3.95, .06, 0); verge2.position.set(3.95, .06, 0); scene.add(verge, verge2);
// side props (recycled instanced trees/rocks)
const PN = LOW ? 22 : 36, props = [];
const trunkI = new T.InstancedMesh(new T.CylinderGeometry(.35, .5, 2.4, 6), mat("#6b4a2b"), PN);
const crownG = TH.tree === "pine" ? new T.ConeGeometry(1.7, 4.4, 8) : TH.tree === "cactus" ? new T.CapsuleGeometry(.55, 2.6, 4, 8) : new T.IcosahedronGeometry(2.1, 1);
const crownI = new T.InstancedMesh(crownG, mat("#ffffff", { roughness: .85 }), PN); trunkI.castShadow = crownI.castShadow = true; trunkI.frustumCulled = crownI.frustumCulled = false; scene.add(trunkI, crownI);
const col = new T.Color(), dm = new T.Object3D();
function placeProp(i, z) { const side = i % 2 ? 1 : -1, x = side * rnd(6.5, 22), s = rnd(.9, 1.7); props[i] = { x, z, s };
  dm.position.set(x, 1.2 * s, z); dm.scale.setScalar(s); dm.rotation.set(0, 0, 0); dm.updateMatrix(); trunkI.setMatrixAt(i, dm.matrix);
  dm.position.set(x, 3.3 * s, z); dm.scale.set(s * rnd(.9, 1.2), s * rnd(.85, 1.1), s * rnd(.9, 1.2)); dm.rotation.y = rnd(0, 6); dm.updateMatrix(); crownI.setMatrixAt(i, dm.matrix);
  col.setHSL(rnd(TH.hue[0], TH.hue[1]), rnd(TH.hue[2], TH.hue[3]), rnd(TH.hue[4], TH.hue[5])); crownI.setColorAt(i, col); }
for (let i = 0; i < PN; i++) placeProp(i, -i * (130 / PN) + 10);
function recycleProps(pz) { let ch = false; for (let i = 0; i < PN; i++) if (props[i].z > pz + 14) { placeProp(i, pz - 110 - rnd(0, 12)); ch = true; } if (ch) { trunkI.instanceMatrix.needsUpdate = crownI.instanceMatrix.needsUpdate = true; crownI.instanceColor.needsUpdate = true; } }
trunkI.instanceMatrix.needsUpdate = crownI.instanceMatrix.needsUpdate = true; crownI.instanceColor.needsUpdate = true;

// ---------- player ----------
const hero = SailorModels.enemy(SPEC.player.character); hero.scale.setScalar(SPEC.player.scale || 1); const holder = new T.Group(); hero.rotation.y = Math.PI; holder.add(hero); scene.add(holder);
holder.traverse(m => { if (m.isMesh) m.castShadow = true; });
const U = hero.userData;
const P = { x: 0, lane: 1, y: 0, vy: 0, z: 0, slide: 0, inv: 0, speed: 0, lean: 0 };
let state = "playing", time = 0, shake = 0, flash = 0, coins = 0, lives = CFG.lives, dist = 0, hitStop = 0, pulseT = 0, nextZ = -30, nextCoinZ = -20, runT = 0;

// ---------- obstacles + coins ----------
const OB = [], WOOD = mat(TH.fence, { roughness: .9 }), RED = mat("#d6453a", { roughness: .55 }), STRIPE = mat("#f4c430", { roughness: .5 });
const GEO = { low: new T.BoxGeometry(1.7, .8, 1.1), tall: new T.BoxGeometry(1.8, 2.5, 1), post: new T.BoxGeometry(.25, 2.4, .25), bar: new T.BoxGeometry(2.0, .45, .4) };
function makeObs(kind, lane, z) {
  const g = new T.Group(); g.position.set(LANES[lane], 0, z); let hh;
  if (kind === "low") { const m = new T.Mesh(GEO.low, WOOD); m.position.y = .4; g.add(m); const s = new T.Mesh(new T.BoxGeometry(1.74, .12, 1.14), STRIPE); s.position.y = .8; g.add(s); hh = .8; }
  else if (kind === "tall") { const m = new T.Mesh(GEO.tall, RED); m.position.y = 1.25; g.add(m); const s = new T.Mesh(new T.BoxGeometry(1.84, .3, 1.04), STRIPE); s.position.y = 1.7; g.add(s); hh = 2.5; }
  else { for (const sx of [-.95, .95]) { const p = new T.Mesh(GEO.post, WOOD); p.position.set(sx, 1.2, 0); g.add(p); } const b = new T.Mesh(GEO.bar, RED); b.position.y = 1.55; g.add(b); const s = new T.Mesh(new T.BoxGeometry(2.04, .12, .44), STRIPE); s.position.y = 1.8; g.add(s); hh = 2.4; }
  g.traverse(m => { if (m.isMesh) m.castShadow = true; }); scene.add(g); OB.push({ g, kind, lane, z, hit: false }); }
const coinI = new T.InstancedMesh(new T.CylinderGeometry(.42, .42, .12, 16).rotateX(Math.PI / 2), mat("#ffd21f", { roughness: .25, metalness: .8, emissive: "#a06a00", emissiveIntensity: .5 }), 90); coinI.frustumCulled = false; scene.add(coinI);
const CN = []; // {lane,z,y,alive}
function spawnRow() {
  const gap = Math.max(CFG.gap, P.speed * .9); nextZ -= gap;
  const kinds = SPEC.track.obstacles, kind = kinds[(Math.random() * kinds.length) | 0], r = Math.random();
  let lanes; if (kind === "tall") lanes = r < .4 ? [(Math.random() * 3) | 0] : (() => { const free = (Math.random() * 3) | 0; return [0, 1, 2].filter(l => l !== free); })(); else lanes = r < .5 ? [(Math.random() * 3) | 0] : r < .8 ? [0, 1, 2].filter(l => l !== ((Math.random() * 3) | 0)) : [0, 1, 2];
  for (const l of lanes) makeObs(kind, l, nextZ);
  // a coin line in a passable lane between this row and the next (and arc over low ones)
  const free = [0, 1, 2].filter(l => !lanes.includes(l)); const cl = free.length ? free[(Math.random() * free.length) | 0] : 1;
  for (let k = 0; k < CFG.coinEvery; k++) { const cz = nextZ + gap * .25 + k * 1.6 + (lanes.length === 3 ? 0 : 0); if (CN.length < 90) CN.push({ lane: cl, z: cz, y: kind === "low" && lanes.length === 3 ? 1.6 : 1.1, alive: true }); }
}

// ---------- particles (instanced) ----------
const POOLN = 200, fx = [], partGeo = new T.IcosahedronGeometry(.12, 0);
const pool = new T.InstancedMesh(partGeo, new T.MeshBasicMaterial({ color: "#ffffff" }), POOLN); pool.frustumCulled = false; pool.count = POOLN; { const z = new T.Matrix4().makeScale(0, 0, 0); for (let i = 0; i < POOLN; i++) pool.setMatrixAt(i, z); pool.setColorAt(0, new T.Color(1, 1, 1)); } scene.add(pool);
const free = Array.from({ length: POOLN }, (_, i) => i), pcol = new T.Color(), pmat = new T.Matrix4(), pq = new T.Quaternion(), pv = new T.Vector3(), ps = new T.Vector3();
function burst(x, y, z, color, n, speed, up = 4, life = .7, size = 1) { for (let i = 0; i < n && free.length; i++) { const a = Math.random() * 6.28, s = rnd(.3, 1) * speed, sc = rnd(.6, 1.5) * size, slot = free.pop(); pcol.set(color); pool.setColorAt(slot, pcol); pool.instanceColor.needsUpdate = true; fx.push({ slot, x, y, z, s0: sc, sc, vx: Math.cos(a) * s, vy: rnd(up * .4, up), vz: Math.sin(a) * s, life, max: life }); } }
function updateParts(dt) { for (let i = fx.length - 1; i >= 0; i--) { const p = fx[i]; p.life -= dt; if (p.life <= 0) { pmat.makeScale(0, 0, 0); pool.setMatrixAt(p.slot, pmat); free.push(p.slot); fx.splice(i, 1); continue; } p.vy -= 14 * dt; p.x += p.vx * dt; p.y = Math.max(.05, p.y + p.vy * dt); p.z += p.vz * dt; const f = p.life / p.max; pv.set(p.x, p.y, p.z); ps.setScalar(Math.max(.01, p.s0 * (.3 + .7 * f))); pmat.compose(pv, pq, ps); pool.setMatrixAt(p.slot, pmat); } pool.instanceMatrix.needsUpdate = true; }
const texts = [], vtmp = new T.Vector3();
function floatText(str, wx, wy, wz, cls = "") { const el = document.createElement("div"); el.className = "ft " + cls; el.textContent = str; $("ui").appendChild(el); texts.push({ el, wx, wy, wz, t: 0 }); }
function updateTexts(dt) { for (let i = texts.length - 1; i >= 0; i--) { const t = texts[i]; t.t += dt; t.wy += dt * 1.6; vtmp.set(t.wx, t.wy, t.wz).project(camera); t.el.style.transform = `translate(${(vtmp.x * .5 + .5) * innerWidth}px,${(-vtmp.y * .5 + .5) * innerHeight}px) translate(-50%,-50%)`; t.el.style.opacity = clamp(1.6 - t.t, 0, 1); if (t.t > 1.4) { t.el.remove(); texts.splice(i, 1); } } }

// ---------- audio ----------
let AC = null; const sfxOn = !/mute/.test(hash);
function audioInit() { if (AC || !sfxOn) return; try { AC = new (window.AudioContext || window.webkitAudioContext)(); } catch (e) { AC = null; } }
function tone(freq, dur, type = "sine", vol = .2, slide = 0, delay = 0) { if (!AC) return; const t = AC.currentTime + delay, o = AC.createOscillator(), g = AC.createGain(); o.type = type; o.frequency.setValueAtTime(freq, t); if (slide) o.frequency.exponentialRampToValueAtTime(Math.max(30, freq + slide), t + dur); g.gain.setValueAtTime(vol, t); g.gain.exponentialRampToValueAtTime(.001, t + dur); o.connect(g); g.connect(AC.destination); o.start(t); o.stop(t + dur + .02); }
function sfx(n) { if (!AC) return; if (n === "coin") { tone(988, .09, "square", .08); tone(1319, .16, "square", .08, 0, .07); } else if (n === "jump") tone(300, .2, "triangle", .12, 380); else if (n === "slide") tone(260, .18, "sawtooth", .06, -160); else if (n === "hit") { tone(120, .4, "sawtooth", .25, -80); tone(70, .3, "square", .2); } else if (n === "win") [523, 659, 784, 1047].forEach((f, i) => tone(f, .35, "triangle", .2, 0, i * .12)); else if (n === "lose") [392, 330, 262, 196].forEach((f, i) => tone(f, .4, "sawtooth", .15, 0, i * .18)); }

// ---------- input ----------
function act(a) { if (state !== "playing") return; audioInit(); if (a === "L") P.lane = Math.max(0, P.lane - 1); else if (a === "R") P.lane = Math.min(2, P.lane + 1); else if (a === "U" && P.y <= .01) { P.vy = JUMP; P.slide = 0; sfx("jump"); burst(P.x, .2, P.z, "#e8e0c8", 6, 2.5, 3); } else if (a === "D") { P.slide = .75; if (P.y > .01) P.vy = -18; sfx("slide"); } }
addEventListener("keydown", e => { audioInit(); const k = e.code; if (k === "ArrowLeft" || k === "KeyA") act("L"); else if (k === "ArrowRight" || k === "KeyD") act("R"); else if (k === "ArrowUp" || k === "KeyW" || k === "Space") { act("U"); e.preventDefault(); } else if (k === "ArrowDown" || k === "KeyS") act("D"); else if ((k === "Enter" || k === "KeyR") && state !== "playing") reset(); });
let sx0 = 0, sy0 = 0, sid = -1;
addEventListener("touchstart", e => { audioInit(); const t = e.changedTouches[0]; sid = t.identifier; sx0 = t.clientX; sy0 = t.clientY; }, { passive: true });
addEventListener("touchmove", e => { for (const t of e.changedTouches) if (t.identifier === sid) { const dx = t.clientX - sx0, dy = t.clientY - sy0; if (Math.hypot(dx, dy) > 26) { if (Math.abs(dx) > Math.abs(dy)) act(dx < 0 ? "L" : "R"); else act(dy < 0 ? "U" : "D"); sx0 = t.clientX; sy0 = t.clientY; } } }, { passive: true });
let md = null; addEventListener("mousedown", e => { if (e.target.id === "again") return; audioInit(); md = [e.clientX, e.clientY]; }); addEventListener("mouseup", e => { if (!md) return; const dx = e.clientX - md[0], dy = e.clientY - md[1]; md = null; if (Math.hypot(dx, dy) > 26) { if (Math.abs(dx) > Math.abs(dy)) act(dx < 0 ? "L" : "R"); else act(dy < 0 ? "U" : "D"); } else act("U"); });
$("again").addEventListener("click", () => { audioInit(); reset(); });

// ---------- HUD ----------
$("hudlabel").textContent = SPEC.hud && SPEC.hud.label || "Distance";
function hud() { $("sq").textContent = `${Math.min(CFG.win, Math.floor(dist))}m`; $("sqbar").style.width = (clamp(dist / CFG.win, 0, 1) * 100) + "%"; let h = ""; for (let i = 0; i < CFG.lives; i++) h += `<span class="${i < lives ? "on" : "off"}">❤️</span>`; $("hearts").innerHTML = h; $("coins").textContent = `${SPEC.track.coinEmoji} ${coins}`; }
function showMsg(t) { const m = $("msg"); m.textContent = t; m.classList.remove("show"); void m.offsetWidth; m.classList.add("show"); }
function reset() {
  OB.splice(0).forEach(o => scene.remove(o.g)); CN.length = 0; fx.splice(0).forEach(p => { pmat.makeScale(0, 0, 0); pool.setMatrixAt(p.slot, pmat); free.push(p.slot); }); texts.splice(0).forEach(t => t.el.remove());
  Object.assign(P, { x: 0, lane: 1, y: 0, vy: 0, z: 0, slide: 0, inv: 0, speed: CFG.v0, lean: 0 }); nextZ = -30; nextCoinZ = -20; state = "playing"; time = 0; shake = 0; flash = 0; coins = 0; lives = CFG.lives; dist = 0; hitStop = 0; runT = 0;
  for (let i = 0; i < 6; i++) spawnRow(); $("end").classList.remove("show"); $("hint").style.opacity = .9; hud(); showMsg(SPEC.text.start);
}
function endGame(win) { state = win ? "won" : "lost"; sfx(win ? "win" : "lose"); $("endt").textContent = win ? SPEC.text.win : SPEC.text.lose; $("ends").textContent = `${Math.floor(dist)}m · ${SPEC.track.coinEmoji} ${coins}`; $("end").className = "show " + (win ? "win" : "lose"); if (win) burst(P.x, 2, P.z, "#ffd21f", 40, 9, 10, 1.6, 1.4); }

// ---------- sim ----------
function step(dt) {
  if (hitStop > 0) { hitStop -= dt; dt *= .1; }
  time += dt;
  if (state === "playing") {
    P.speed = Math.min(CFG.v1, P.speed + (CFG.v1 - CFG.v0) / 90 * dt * 3 * (P.inv > 0 ? .3 : 1)); P.z -= P.speed * dt; dist = -P.z; runT += dt * (6 + P.speed * .5);
    P.x = lerp(P.x, LANES[P.lane], 1 - Math.pow(.0005, dt)); P.lean = lerp(P.lean, (LANES[P.lane] - P.x) * .25, .2);
    if (P.y > 0 || P.vy > 0) { P.vy -= GRAV * dt; P.y += P.vy * dt; if (P.y <= 0) { P.y = 0; P.vy = 0; burst(P.x, .15, P.z, "#e8e0c8", 5, 2, 2); } }
    if (P.slide > 0) P.slide -= dt; if (P.inv > 0) P.inv -= dt;
    while (nextZ > P.z - 95) spawnRow();
    // obstacles
    for (let i = OB.length - 1; i >= 0; i--) { const o = OB[i];
      if (o.z > P.z + 12) { scene.remove(o.g); OB.splice(i, 1); continue; }
      if (!o.hit && P.inv <= 0 && Math.abs(o.z - P.z) < .75 && Math.abs(LANES[o.lane] - P.x) < 1.05) {
        const hitIt = o.kind === "tall" || (o.kind === "low" && P.y < .75) || (o.kind === "bar" && P.slide <= 0 && P.y < 1.2) ;
        if (o.kind === "bar" && P.slide <= 0 && P.y >= 1.2) continue;
        if (hitIt) { o.hit = true; lives--; P.inv = 1.6; P.speed *= .6; shake = .9; flash = 1; hitStop = .12; pulseT = 1; sfx("hit"); burst(P.x, 1.2, P.z, "#ff6a4a", 16, 6, 6); floatText("OUCH!", P.x, 2.4, P.z, "bad"); hud(); if (lives <= 0) { endGame(false); break; } }
      } }
    // coins
    for (let i = CN.length - 1; i >= 0; i--) { const c = CN[i]; if (!c.alive || c.z > P.z + 10) { CN.splice(i, 1); continue; }
      if (Math.abs(c.z - P.z) < 1.1 && Math.abs(LANES[c.lane] - P.x) < 1.1 && Math.abs(c.y - (P.y + 1)) < 1.3) { c.alive = false; coins++; sfx("coin"); burst(LANES[c.lane], c.y, c.z, "#ffd21f", 6, 3, 4, .5, .8); if (coins % 5 === 0) floatText(`${SPEC.track.coinEmoji} ${coins}`, P.x, 2.6, P.z, "big"); hud(); } }
    if (dist >= CFG.win && state === "playing") endGame(true);
    if (((dist * 4) | 0) !== (((dist - P.speed * dt) * 4) | 0)) hud();
  }
  // pose the hero
  const sw = Math.sin(runT) * (P.y > .05 ? .3 : 1), air = P.y > .05;
  holder.position.set(P.x, P.y, P.z); holder.rotation.z = -P.lean; const sl = P.slide > 0 && !air ? .55 : 1; hero.scale.y = lerp(hero.scale.y, (SPEC.player.scale || 1) * sl, .3); hero.position.y = P.slide > 0 && !air ? -.1 : 0;
  if (U.legs) { U.legs[0].rotation.x = sw * .9; U.legs[1].rotation.x = -sw * .9; } if (U.arms) { U.arms[0].rotation.x = air ? -2.2 : -sw * .9; U.arms[1].rotation.x = air ? -2.2 : sw * .9; } if (U.tail) U.tail.rotation.z = Math.sin(runT * .7) * .5;
  hero.visible = P.inv <= 0 || ((time * 14) | 0) % 2 === 0; hero.position.y += Math.abs(Math.sin(runT)) * (air ? 0 : .1);
  // coins spin
  let n = 0; for (const c of CN) { dm.position.set(LANES[c.lane], c.y + Math.sin(time * 4 + c.z) * .08, c.z); dm.rotation.set(0, time * 3 + c.z, 0); dm.scale.setScalar(1); dm.updateMatrix(); if (n < 90) coinI.setMatrixAt(n++, dm.matrix); } dm.scale.setScalar(0); dm.updateMatrix(); for (let i = n; i < 90; i++) coinI.setMatrixAt(i, dm.matrix); coinI.instanceMatrix.needsUpdate = true; dm.rotation.set(0, 0, 0);
  // world follows
  ground.position.set(0, 0, Math.round(P.z / GP) * GP); road.position.z = Math.round(P.z / 4) * 4 - 20; verge.position.z = verge2.position.z = road.position.z; recycleProps(P.z);
  sun.position.set(P.x + 14, 30, P.z + 10); sun.target.position.set(P.x, 0, P.z - 6);
  shake = Math.max(0, shake - dt * 2.4); flash = Math.max(0, flash - dt * 2.2);
  const cx = P.x * .6 + (Math.random() - .5) * shake * .5, cy = 5.6 + P.y * .35 + (Math.random() - .5) * shake * .4;
  camera.position.set(lerp(camera.position.x, cx, .12), lerp(camera.position.y, cy, .1), P.z + 9.5); camera.lookAt(P.x * .5, 1.2 + P.y * .3, P.z - 9);
  $("flash").style.opacity = flash * .7; updateParts(dt);
}

// ---------- loop ----------
function resize() { const w = innerWidth, h = innerHeight; renderer.setSize(w, h, false); camera.aspect = w / h; camera.fov = w / h < .8 ? 70 : 62; camera.updateProjectionMatrix(); }
addEventListener("resize", resize); resize();
let last = performance.now(), fpsAcc = 0, fpsN = 0, fps = 60, started = false;
function frame(now) {
  requestAnimationFrame(frame);
  let dt = (now - last) / 1000; last = now; if (!isFinite(dt) || dt < 0) dt = 1 / 60; dt = Math.min(dt, 1 / 20);
  fpsAcc += dt; fpsN++; if (fpsAcc > 1) { fps = Math.round(fpsN / fpsAcc); fpsAcc = 0; fpsN = 0; if (/fps/.test(hash)) $("fps").textContent = fps + " fps"; }
  step(state === "playing" ? dt : dt * .35); updateTexts(dt); FX.update({ time, speed01: clamp(P.speed / CFG.v1, 0, 1) ** 1.5, shake, flash, pulse: pulseT }); pulseT = Math.max(0, pulseT - dt * 4); renderer.info.reset(); FX.render();
  if (!started) { started = true; $("loading").style.display = "none"; setTimeout(() => $("hint").style.opacity = 0, 6000); }
}
// ---------- test hooks ----------
function pilot() { // look ahead: pick the lane whose next obstacle is farthest / clear, then jump or slide when needed
  if (state !== "playing") return;
  const ahead = OB.filter(o => o.z < P.z + .5 && o.z > P.z - 22 && !o.hit);
  const danger = l => { let d = 1e9; for (const o of ahead) if (o.lane === l) d = Math.min(d, P.z - o.z); return d; };
  const kindAt = l => { let d = 1e9, k = null; for (const o of ahead) if (o.lane === l && P.z - o.z < d) { d = P.z - o.z; k = o.kind; } return k; };
  const cur = P.lane, ck = kindAt(cur), cd = danger(cur);
  if (ck === "tall" && cd < 16) { let best = cur, bd = -1; for (const l of [cur - 1, cur + 1, cur]) if (l >= 0 && l <= 2) { const k = kindAt(l), d = danger(l); const ok = k !== "tall"; const score = ok ? 1e3 + d : d - 100; if (score > bd) { bd = score; best = l; } } if (best < cur) act("L"); else if (best > cur) act("R"); }
  else if (ck === "low" && cd < 5.5 && P.y <= .01) act("U"); else if (ck === "bar" && cd < 5 && P.slide <= 0) act("D");
  else if (!ck) { const t = CN.find(c => c.alive && c.z < P.z && c.z > P.z - 14); if (t && t.lane !== cur && !kindAt(t.lane)) act(t.lane < cur ? "L" : "R"); }
}
window.__mrr = { pilot, get state() { return { calls: renderer.info.render.calls, tris: renderer.info.render.triangles, geos: renderer.info.memory.geometries, tex: renderer.info.memory.textures, state, progress: Math.floor(dist), squashed: coins, hits: CFG.lives - lives, lives, obstacles: OB.length, fps, x: +P.x.toFixed(1), z: +P.z.toFixed(1), speed: +P.speed.toFixed(1) }; },
  step: n => { for (let i = 0; i < n; i++) step(1 / 60); FX.update({ time, speed01: clamp(P.speed / CFG.v1, 0, 1) ** 1.5, shake, flash }); renderer.info.reset(); FX.render(); }, auto: () => {}, setStick: () => {}, shot: () => cv.toDataURL("image/png") };
reset(); camera.position.set(0, 4.4, 8.5); requestAnimationFrame(frame);
})();
