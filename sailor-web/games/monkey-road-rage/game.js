// Monkey Road Rage — Three.js. Drive the car, squash monkeys, dodge their bananas. 4 banana hits = lose, 12 squashed = win.
(() => {
"use strict";
const T = THREE, $ = id => document.getElementById(id);
const SPEC = window.__SPEC;
const CFG = { half: SPEC.arena.half, win: SPEC.rules.win.kills, maxHits: SPEC.rules.lose.hits, maxMonkeys: SPEC.enemy.maxAlive, totalMonkeys: SPEC.enemy.total, spawnEvery: SPEC.enemy.spawnEvery, throwEvery: SPEC.enemy.throw.every, bananaHitR: SPEC.projectile.hitRadius, throwRange: SPEC.enemy.throw.range, maxSpeed: SPEC.player.maxSpeed };
document.title = SPEC.title; document.getElementById("hudlabel").textContent = SPEC.enemy.nouns + " " + SPEC.enemy.verb; document.getElementById("brake").textContent = SPEC.text.brake;
const hash = location.hash, LOW = /low/.test(hash) || (matchMedia("(pointer:coarse)").matches);
const rnd = (a, b) => a + Math.random() * (b - a), clamp = (v, a, b) => Math.max(a, Math.min(b, v)), lerp = (a, b, t) => a + (b - a) * t;
const angDiff = (a, b) => { let d = (b - a) % (Math.PI * 2); if (d > Math.PI) d -= Math.PI * 2; if (d < -Math.PI) d += Math.PI * 2; return d; };

// ---------- renderer / scene ----------
const cv = $("c");
const renderer = new T.WebGLRenderer({ canvas: cv, antialias: !LOW, powerPreference: "high-performance", preserveDrawingBuffer: /still/.test(hash) });
renderer.setPixelRatio(Math.min(devicePixelRatio || 1, LOW ? 1.5 : 2));
renderer.shadowMap.enabled = true; renderer.shadowMap.type = T.PCFSoftShadowMap;
renderer.outputColorSpace = T.SRGBColorSpace; renderer.toneMapping = T.ACESFilmicToneMapping; renderer.toneMappingExposure = 1.05;
const scene = new T.Scene();
const SKY = new T.Color("#8fd3ff"); scene.background = SKY; scene.fog = new T.Fog("#bcdcf5", 45, 130);
const camera = new T.PerspectiveCamera(58, 1, .1, 200);
scene.add(new T.HemisphereLight("#dff3ff", "#6a9a4a", 1.6));
const sun = new T.DirectionalLight("#fff1d0", 2.4); sun.position.set(18, 30, 12); sun.castShadow = true;
sun.shadow.mapSize.set(LOW ? 1024 : 2048, LOW ? 1024 : 2048); sun.shadow.bias = -0.0004;
Object.assign(sun.shadow.camera, { left: -16, right: 16, top: 16, bottom: -16, near: 1, far: 80 }); scene.add(sun, sun.target);


const FX = SailorFX.create(renderer, scene, camera, { low: LOW, post: !/nopost/.test(hash) });
const mat = (c, o = {}) => new T.MeshStandardMaterial(Object.assign({ color: c, roughness: .7, metalness: 0 }, o));
const shadowed = o => { o.traverse(m => { if (m.isMesh) { m.castShadow = true; } }); return o; };

// ---------- ground (procedural grass texture) ----------
function grassTexture() {
  const s = 512, c = document.createElement("canvas"); c.width = c.height = s; const g = c.getContext("2d");
  g.fillStyle = "#5faa3c"; g.fillRect(0, 0, s, s);
  for (let i = 0; i < 9000; i++) { const x = Math.random() * s, y = Math.random() * s, l = rnd(3, 9); g.strokeStyle = ["#4f9a32", "#74bb4a", "#69b043", "#468a2c"][i % 4]; g.globalAlpha = .55; g.lineWidth = 1.2; g.beginPath(); g.moveTo(x, y); g.lineTo(x + rnd(-2, 2), y - l); g.stroke(); }
  for (let i = 0; i < 70; i++) { g.globalAlpha = .9; g.fillStyle = ["#ffffff", "#ffe36b", "#ff9ec0"][i % 3]; g.beginPath(); g.arc(Math.random() * s, Math.random() * s, 1.6, 0, 7); g.fill(); }
  const t = new T.CanvasTexture(c); t.wrapS = t.wrapT = T.RepeatWrapping; t.repeat.set(10, 10); t.colorSpace = T.SRGBColorSpace; t.anisotropy = 4; return t;
}
const H = CFG.half;
const ground = new T.Mesh(new T.PlaneGeometry(400, 400), new T.MeshStandardMaterial({ map: grassTexture(), roughness: 1 })); ground.rotation.x = -Math.PI / 2; ground.receiveShadow = true; scene.add(ground);
// dirt patches inside the arena
for (let i = 0; i < 6; i++) { const m = new T.Mesh(new T.CircleGeometry(rnd(2, 4), 24), new T.MeshStandardMaterial({ color: "#a47a4a", roughness: 1 })); m.rotation.x = -Math.PI / 2; m.position.set(rnd(-H + 5, H - 5), .02, rnd(-H + 5, H - 5)); m.scale.x = rnd(1, 1.6); m.receiveShadow = true; scene.add(m); }
// wooden fence around the arena
{
  const post = new T.BoxGeometry(.5, 1.5, .5), rail = new T.BoxGeometry(2.1, .22, .16), wood = mat("#b98a52", { roughness: .9 });
  const n = Math.round((H * 2) / 2);
  const posts = new T.InstancedMesh(post, wood, (n + 1) * 4), rails = new T.InstancedMesh(rail, wood, n * 4 * 2); let pi = 0, ri = 0; const d = new T.Object3D();
  for (let side = 0; side < 4; side++) for (let i = 0; i <= n; i++) {
    const u = -H + i * 2, p = side === 0 ? [u, -H] : side === 1 ? [u, H] : side === 2 ? [-H, u] : [H, u];
    d.position.set(p[0], .75, p[1]); d.rotation.set(0, 0, 0); d.scale.set(1, 1, 1); d.updateMatrix(); posts.setMatrixAt(pi++, d.matrix);
    if (i < n) for (const hy of [.55, 1.1]) { const q = side < 2 ? [u + 1, p[1]] : [p[0], u + 1]; d.position.set(q[0], hy, q[1]); d.rotation.y = side < 2 ? 0 : Math.PI / 2; d.updateMatrix(); rails.setMatrixAt(ri++, d.matrix); }
  }
  posts.count = pi; rails.count = ri; posts.castShadow = rails.castShadow = true; scene.add(posts, rails);
}
// trees and rocks outside the arena (single merged draw each)
{
  const trunk = new T.CylinderGeometry(.35, .5, 2.4, 6), crown = new T.IcosahedronGeometry(2.1, 1), rock = new T.DodecahedronGeometry(1, 0);
  const N = LOW ? 34 : 60, trunks = new T.InstancedMesh(trunk, mat("#6b4a2b"), N), crowns = new T.InstancedMesh(crown, mat("#ffffff", { roughness: .85 }), N), rocks = new T.InstancedMesh(rock, mat("#8d9096", { roughness: .95 }), 24);
  const d = new T.Object3D(), col = new T.Color();
  for (let i = 0; i < N; i++) {
    const a = Math.random() * 7, r = H + rnd(3, 30), x = Math.cos(a) * r, z = Math.sin(a) * r, s = rnd(.9, 1.7);
    d.position.set(x, 1.2 * s, z); d.scale.set(s, s, s); d.rotation.set(0, 0, 0); d.updateMatrix(); trunks.setMatrixAt(i, d.matrix);
    d.position.set(x, 3.3 * s, z); d.scale.set(s * rnd(.9, 1.2), s * rnd(.85, 1.1), s * rnd(.9, 1.2)); d.rotation.y = Math.random() * 6; d.updateMatrix(); crowns.setMatrixAt(i, d.matrix);
    col.setHSL(rnd(.24, .34), rnd(.5, .65), rnd(.3, .42)); crowns.setColorAt(i, col);
  }
  for (let i = 0; i < 24; i++) { const a = Math.random() * 7, r = H + rnd(2, 20), s = rnd(.5, 1.6); d.position.set(Math.cos(a) * r, s * .5, Math.sin(a) * r); d.scale.set(s, s * .7, s); d.rotation.set(rnd(0, 3), rnd(0, 3), 0); d.updateMatrix(); rocks.setMatrixAt(i, d.matrix); }
  trunks.castShadow = crowns.castShadow = rocks.castShadow = true; scene.add(trunks, crowns, rocks);
  // a few bushes inside the arena corners for life
  const bush = new T.IcosahedronGeometry(.9, 1), bushes = new T.InstancedMesh(bush, mat("#3f8f2e", { roughness: .9 }), 14);
  for (let i = 0; i < 14; i++) { const a = (i / 14) * 6.28, x = Math.cos(a) * (H - 1.8) * rnd(.9, 1), z = Math.sin(a) * (H - 1.8) * rnd(.9, 1); d.position.set(clamp(x, -H + 1.5, H - 1.5), .7, clamp(z, -H + 1.5, H - 1.5)); d.scale.setScalar(rnd(.8, 1.3)); d.rotation.set(0, 0, 0); d.updateMatrix(); bushes.setMatrixAt(i, d.matrix); }
  bushes.castShadow = true; scene.add(bushes);
}

// ---------- the car ----------
function roundedBox(w, h, d, r, mt) { const s = new T.Shape(), x = -w / 2, y = -h / 2; s.moveTo(x + r, y); s.lineTo(x + w - r, y); s.quadraticCurveTo(x + w, y, x + w, y + r); s.lineTo(x + w, y + h - r); s.quadraticCurveTo(x + w, y + h, x + w - r, y + h); s.lineTo(x + r, y + h); s.quadraticCurveTo(x, y + h, x, y + h - r); s.lineTo(x, y + r); s.quadraticCurveTo(x, y, x + r, y);
  const g = new T.ExtrudeGeometry(s, { depth: d - r, bevelEnabled: true, bevelThickness: r * .5, bevelSize: r * .5, bevelSegments: 2, curveSegments: 4 }); g.translate(0, 0, -(d - r) / 2); return new T.Mesh(g, mt); }
function buildCar() {
  const car = new T.Group(), body = new T.Group(); car.add(body);
  const paint = mat("#e8322b", { roughness: .35, metalness: .25 }), dark = mat("#26282e", { roughness: .6 }), glass = mat("#9fd6ff", { roughness: .1, metalness: .6, transparent: true, opacity: .85 }), chrome = mat("#dfe4ea", { roughness: .2, metalness: .9 });
  const lower = roundedBox(2.0, .75, 3.9, .22, paint); lower.position.y = .72; body.add(lower);
  const cab = roundedBox(1.7, .75, 2.0, .28, paint); cab.position.set(0, 1.28, -.25); body.add(cab);
  const win = roundedBox(1.74, .5, 1.5, .18, glass); win.position.set(0, 1.34, -.25); win.scale.set(1.02, 1, 1.0); body.add(win);
  const stripe = new T.Mesh(new T.BoxGeometry(.5, .04, 3.7), mat("#ffffff", { roughness: .4 })); stripe.position.set(0, 1.12, 0); body.add(stripe);
  const bump = (z) => { const b = new T.Mesh(new T.BoxGeometry(2.0, .22, .22), chrome); b.position.set(0, .5, z); body.add(b); }; bump(2.0); bump(-2.0);
  const hl = mat("#fff6c2", { emissive: "#ffe9a0", emissiveIntensity: 1.2 }), tl = mat("#ff3b3b", { emissive: "#ff2020", emissiveIntensity: .9 });
  for (const sx of [-.7, .7]) { const l = new T.Mesh(new T.SphereGeometry(.2, 10, 8), hl); l.position.set(sx, .85, 2.0); l.scale.z = .6; body.add(l); const t = new T.Mesh(new T.BoxGeometry(.38, .2, .08), tl); t.position.set(sx, .85, -2.03); body.add(t); }
  const grille = new T.Mesh(new T.BoxGeometry(1.0, .28, .06), dark); grille.position.set(0, .66, 2.04); body.add(grille);
  const spoiler = new T.Mesh(new T.BoxGeometry(1.8, .08, .5), dark); spoiler.position.set(0, 1.55, -1.75); body.add(spoiler);
  for (const sx of [-.7, .7]) { const s = new T.Mesh(new T.BoxGeometry(.08, .35, .1), dark); s.position.set(sx, 1.38, -1.75); body.add(s); }
  // driver (a tiny cartoon head so you see someone driving)
  const head = new T.Mesh(new T.SphereGeometry(.3, 14, 12), mat("#f3c79b")); head.position.set(-.3, 1.55, -.25); body.add(head);
  const cap = new T.Mesh(new T.SphereGeometry(.31, 14, 8, 0, 6.28, 0, 1.2), mat("#2f6fe0")); cap.position.copy(head.position); cap.position.y += .05; body.add(cap);
  const wheels = [], wg = new T.CylinderGeometry(.42, .42, .34, 18); wg.rotateZ(Math.PI / 2); const hubg = new T.CylinderGeometry(.2, .2, .36, 10); hubg.rotateZ(Math.PI / 2);
  for (const [x, z, front] of [[-1.0, 1.25, 1], [1.0, 1.25, 1], [-1.0, -1.25, 0], [1.0, -1.25, 0]]) {
    const pivot = new T.Group(); pivot.position.set(x, .42, z); const spin = new T.Group(); pivot.add(spin);
    spin.add(new T.Mesh(wg, mat("#17181c", { roughness: .9 })), new T.Mesh(hubg, chrome)); car.add(pivot); wheels.push({ pivot, spin, front });
  }
  shadowed(car); car.userData = { body, wheels }; return car;
}
const car = buildCar(); scene.add(car);
// shadow-blob under the car even when the sun shadow is soft
const S = { x: 0, z: 14, heading: Math.PI, speed: 0, lat: 0, steer: 0, spin: 0, spinT: 0, tilt: 0, boost: 1 };

// ---------- monkeys ----------
const fur = mat("#8a5a34", { roughness: .95 }), furDark = mat("#5e3b1f", { roughness: .95 }), face = mat("#e9c49a", { roughness: .8 }), eyeM = mat("#101010"), whiteM = mat("#ffffff");
const sph = (r, ws = 12, hs = 10) => new T.SphereGeometry(r, ws, hs), M = {
  body: sph(.55), head: sph(.46), muzzle: sph(.24, 10, 8), ear: sph(.2, 8, 6), eye: sph(.07, 6, 6), arm: new T.CapsuleGeometry(.12, .5, 3, 8), leg: new T.CapsuleGeometry(.14, .45, 3, 8), tail: new T.TorusGeometry(.35, .06, 6, 12, 4.2)
};
function buildMonkey() {
  const g = new T.Group(), m = new T.Group(); g.add(m);
  const body = new T.Mesh(M.body, fur); body.scale.set(1, 1.15, .9); body.position.y = 1.0; m.add(body);
  const belly = new T.Mesh(M.body, face); belly.scale.set(.7, .8, .5); belly.position.set(0, .97, .3); m.add(belly);
  const head = new T.Group(); head.position.y = 1.85; m.add(head);
  const hd = new T.Mesh(M.head, fur); head.add(hd);
  const fc = new T.Mesh(M.head, face); fc.scale.set(.78, .72, .5); fc.position.set(0, -.02, .26); head.add(fc);
  const mz = new T.Mesh(M.muzzle, face); mz.scale.set(1.05, .75, .8); mz.position.set(0, -.14, .42); head.add(mz);
  const mouth = new T.Mesh(new T.BoxGeometry(.2, .035, .02), eyeM); mouth.position.set(0, -.2, .6); head.add(mouth);
  for (const s of [-1, 1]) { const e = new T.Mesh(M.ear, furDark); e.position.set(s * .5, .05, 0); e.scale.set(.7, 1, .5); head.add(e); const ei = new T.Mesh(M.ear, face); ei.scale.set(.45, .65, .3); ei.position.set(s * .53, .05, .04); head.add(ei);
    const ew = new T.Mesh(M.eye, whiteM); ew.scale.setScalar(1.7); ew.position.set(s * .17, .1, .45); head.add(ew); const ep = new T.Mesh(M.eye, eyeM); ep.position.set(s * .17, .1, .52); head.add(ep); }
  const arms = [-1, 1].map(s => { const p = new T.Group(); p.position.set(s * .62, 1.45, 0); const a = new T.Mesh(M.arm, fur); a.position.y = -.35; p.add(a); m.add(p); return p; });
  const legs = [-1, 1].map(s => { const p = new T.Group(); p.position.set(s * .32, .55, 0); const l = new T.Mesh(M.leg, fur); l.position.y = -.2; p.add(l); const f = new T.Mesh(M.ear, furDark); f.scale.set(1.1, .6, 1.5); f.position.set(0, -.55, .1); p.add(f); m.add(p); return p; });
  const tail = new T.Mesh(M.tail, fur); tail.position.set(0, .9, -.45); tail.rotation.set(0, Math.PI / 2, 0); m.add(tail);
  shadowed(g); g.userData = { m, head, arms, legs, tail }; return g;
}
const monkeys = [], bananas = [], fx = [], texts = [];
let spawnT = .6, spawned = 0, squashed = 0, hits = 0, state = "playing", time = 0, shake = 0, flash = 0, combo = 0, comboT = 0;
function spawnMonkey() {
  if (spawned >= CFG.totalMonkeys || monkeys.filter(k => !k.dead).length >= CFG.maxMonkeys) return;
  let x, z, tries = 0; do { x = rnd(-H + 3, H - 3); z = rnd(-H + 3, H - 3); tries++; } while (Math.hypot(x - S.x, z - S.z) < 9 && tries < 12);
  const g = buildMonkey(); g.position.set(x, 0, z); g.scale.setScalar(.01); scene.add(g);
  monkeys.push({ g, x, z, vx: 0, vz: 0, dir: rnd(0, 6.28), t: Math.random() * 9, throwT: rnd(1.2, CFG.throwEvery), dead: 0, pop: 0, windup: 0, hop: 0 }); spawned++;
}

// ---------- bananas ----------
const bananaGeo = (() => { const g = new T.TorusGeometry(.34, .1, 8, 14, 2.3); g.rotateZ(-1.15); return g; })(), bananaMat = mat("#ffd21f", { roughness: .5, emissive: "#6a4a00", emissiveIntensity: .25 }), tipMat = mat("#4a3418");
const markGeo = new T.RingGeometry(.85, 1.15, 28), markMat = new T.MeshBasicMaterial({ color: "#ff3b30", transparent: true, opacity: .75, side: T.DoubleSide, depthWrite: false });
function throwBanana(k) {
  // lead the car a little so you must keep moving
  const lead = clamp(S.speed * .55, 0, 9), tx = S.x + Math.sin(S.heading) * lead + rnd(-1, 1), tz = S.z + Math.cos(S.heading) * lead + rnd(-1, 1);
  const sx = k.x, sz = k.z, dist = Math.hypot(tx - sx, tz - sz), dur = clamp(dist / 11, .8, 1.7);
  const grp = new T.Group(); const b = new T.Mesh(bananaGeo, bananaMat); b.scale.setScalar(1.6); grp.add(b); const tip = new T.Mesh(new T.SphereGeometry(.06, 6, 6), tipMat); tip.position.set(.2, .5, 0); grp.add(tip); shadowed(grp);
  scene.add(grp); const mk = new T.Mesh(markGeo, markMat.clone()); mk.rotation.x = -Math.PI / 2; mk.position.set(tx, .06, tz); scene.add(mk);
  bananas.push({ g: grp, mk, sx, sz, tx, tz, t: 0, dur, rot: rnd(6, 11), alive: true }); sfx("throw");
}
// ---------- audio (synth) ----------
let AC = null, engine = null; const sfxOn = !/mute/.test(hash);
function audioInit() { if (AC || !sfxOn) return; try { AC = new (window.AudioContext || window.webkitAudioContext)(); const o = AC.createOscillator(), o2 = AC.createOscillator(), g = AC.createGain(), f = AC.createBiquadFilter(); o.type = "sawtooth"; o2.type = "square"; f.type = "lowpass"; f.frequency.value = 600; g.gain.value = 0; o.connect(f); o2.connect(f); f.connect(g); g.connect(AC.destination); o.start(); o2.start(); engine = { o, o2, g, f }; } catch (e) { AC = null; } }
function tone(freq, dur, type = "sine", vol = .2, slide = 0, delay = 0) { if (!AC) return; const t = AC.currentTime + delay, o = AC.createOscillator(), g = AC.createGain(); o.type = type; o.frequency.setValueAtTime(freq, t); if (slide) o.frequency.exponentialRampToValueAtTime(Math.max(30, freq + slide), t + dur); g.gain.setValueAtTime(vol, t); g.gain.exponentialRampToValueAtTime(.001, t + dur); o.connect(g); g.connect(AC.destination); o.start(t); o.stop(t + dur + .02); }
function noise(dur, vol = .25, fc = 800) { if (!AC) return; const n = AC.sampleRate * dur, buf = AC.createBuffer(1, n, AC.sampleRate), d = buf.getChannelData(0); for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / n); const s = AC.createBufferSource(), f = AC.createBiquadFilter(), g = AC.createGain(); f.type = "lowpass"; f.frequency.value = fc; g.gain.value = vol; s.buffer = buf; s.connect(f); f.connect(g); g.connect(AC.destination); s.start(); }
function sfx(n) { if (!AC) return; if (n === "splat") { noise(.18, .3, 1400); tone(300, .25, "sine", .25, -200); tone(620, .12, "triangle", .15, 400, .05); } else if (n === "throw") tone(520, .18, "triangle", .08, 300); else if (n === "hit") { noise(.35, .4, 500); tone(140, .4, "sawtooth", .25, -90); } else if (n === "win") [523, 659, 784, 1047].forEach((f, i) => tone(f, .35, "triangle", .2, 0, i * .12)); else if (n === "lose") [392, 330, 262, 196].forEach((f, i) => tone(f, .4, "sawtooth", .15, 0, i * .18)); else if (n === "wall") { noise(.12, .2, 400); tone(90, .15, "square", .12); } }

// ---------- particles / floating text ----------
const partGeo = new T.IcosahedronGeometry(.12, 0), partMats = {};
function burst(x, y, z, color, n, speed, up = 4, life = .8, size = 1) {
  const key = color; partMats[key] = partMats[key] || new T.MeshBasicMaterial({ color });
  for (let i = 0; i < n; i++) { if (fx.length > 160) break; const m = new T.Mesh(partGeo, partMats[key]); m.position.set(x, y, z); m.scale.setScalar(rnd(.6, 1.5) * size); scene.add(m);
    const a = Math.random() * 6.28, s = rnd(.3, 1) * speed; fx.push({ m, s0: m.scale.x, vx: Math.cos(a) * s, vy: rnd(up * .4, up), vz: Math.sin(a) * s, life, max: life, g: 14 }); }
}
function dust(x, z, n = 1) { for (let i = 0; i < n; i++) { if (fx.length > 160) break; const m = new T.Mesh(partGeo, partMats.dust || (partMats.dust = new T.MeshBasicMaterial({ color: "#c9b087", transparent: true, opacity: .55, depthWrite: false }))); m.position.set(x + rnd(-.3, .3), .15, z + rnd(-.3, .3)); m.scale.setScalar(rnd(1.5, 3)); scene.add(m); fx.push({ m, vx: rnd(-.6, .6), vy: rnd(.5, 1.4), vz: rnd(-.6, .6), life: .55, max: .55, g: 0, grow: 1.8 }); } }
function floatText(str, wx, wy, wz, cls = "") { const el = document.createElement("div"); el.className = "ft " + cls; el.textContent = str; $("ui").appendChild(el); texts.push({ el, wx, wy, wz, t: 0 }); }

// ---------- input ----------
const keys = new Set(), stick = { on: false, x: 0, y: 0, id: -1 }; let brakeBtn = false;
addEventListener("keydown", e => { keys.add(e.code); audioInit(); if (e.code === "Space") e.preventDefault(); });
addEventListener("keyup", e => keys.delete(e.code));
const stickEl = $("stick"), knob = $("knob");
function stickMove(t) { const r = stickEl.getBoundingClientRect(), cx = r.left + r.width / 2, cy = r.top + r.height / 2, R = r.width / 2; let dx = (t.clientX - cx) / R, dy = (t.clientY - cy) / R; const l = Math.hypot(dx, dy); if (l > 1) { dx /= l; dy /= l; } stick.x = dx; stick.y = -dy; knob.style.transform = `translate(${dx * R * .55}px,${dy * R * .55}px)`; }
stickEl.addEventListener("touchstart", e => { e.preventDefault(); audioInit(); const t = e.changedTouches[0]; stick.on = true; stick.id = t.identifier; stickMove(t); }, { passive: false });
stickEl.addEventListener("touchmove", e => { e.preventDefault(); for (const t of e.changedTouches) if (t.identifier === stick.id) stickMove(t); }, { passive: false });
const stickEnd = e => { for (const t of e.changedTouches) if (t.identifier === stick.id) { stick.on = false; stick.x = stick.y = 0; knob.style.transform = ""; } };
stickEl.addEventListener("touchend", stickEnd); stickEl.addEventListener("touchcancel", stickEnd);
stickEl.addEventListener("mousedown", e => { stick.on = true; audioInit(); stickMove(e); const mv = ev => stickMove(ev), up = () => { stick.on = false; stick.x = stick.y = 0; knob.style.transform = ""; removeEventListener("mousemove", mv); removeEventListener("mouseup", up); }; addEventListener("mousemove", mv); addEventListener("mouseup", up); });
const brake = $("brake"); brake.addEventListener("touchstart", e => { e.preventDefault(); brakeBtn = true; audioInit(); }, { passive: false }); brake.addEventListener("touchend", () => brakeBtn = false); brake.addEventListener("mousedown", () => brakeBtn = true); addEventListener("mouseup", () => brakeBtn = false);

// ---------- HUD ----------
const hudSq = $("sq"), hudBar = $("sqbar"), hudHearts = $("hearts"), hudSpd = $("spd"), hudCombo = $("combo");
function hud() { hudSq.textContent = `${squashed}/${CFG.win}`; hudBar.style.width = (squashed / CFG.win * 100) + "%"; let h = ""; for (let i = 0; i < CFG.maxHits; i++) h += `<span class="${i < CFG.maxHits - hits ? "on" : "off"}">${SPEC.projectile.emoji}</span>`; hudHearts.innerHTML = h; }
function showMsg(t) { const m = $("msg"); m.textContent = t; m.classList.remove("show"); void m.offsetWidth; m.classList.add("show"); }
function reset() {
  monkeys.splice(0).forEach(k => scene.remove(k.g)); bananas.splice(0).forEach(b => { scene.remove(b.g); scene.remove(b.mk); }); fx.splice(0).forEach(p => scene.remove(p.m)); texts.splice(0).forEach(t => t.el.remove());
  Object.assign(S, { x: 0, z: 14, heading: Math.PI, speed: 0, lat: 0, steer: 0, spin: 0, spinT: 0, tilt: 0, boost: 1 }); spawnT = .4; spawned = 0; squashed = 0; hits = 0; state = "playing"; time = 0; shake = 0; flash = 0; combo = 0;
  $("end").classList.remove("show"); hud(); showMsg(SPEC.text.start);
}
$("again").addEventListener("click", () => { audioInit(); reset(); });
addEventListener("keydown", e => { if (state !== "playing" && (e.code === "Enter" || e.code === "KeyR")) reset(); });

// ---------- sim ----------
let hitStop = 0;
function step(dt) {
  if (hitStop > 0) { hitStop -= dt; dt *= .08; }
  time += dt; comboT -= dt; if (comboT <= 0) combo = 0;
  // --- car ---
  let thr = 0, str = 0, br = brakeBtn || keys.has("Space");
  if (keys.has("KeyW") || keys.has("ArrowUp")) thr += 1; if (keys.has("KeyS") || keys.has("ArrowDown")) thr -= 1; if (keys.has("KeyA") || keys.has("ArrowLeft")) str += 1; if (keys.has("KeyD") || keys.has("ArrowRight")) str -= 1;
  if (stick.on) { // direction stick: aim where you push, push further = faster
    const mag = Math.hypot(stick.x, stick.y);
    if (mag > .12) { const want = camYaw() - Math.atan2(stick.x, stick.y); // stick up = away from the camera
      const d = angDiff(S.heading, want); str = clamp(d * 2.2, -1, 1); thr = mag > .85 ? 1 : mag; if (Math.abs(d) > 2.4) thr = -.4; }
  }
  const spinning = S.spin > 0; if (spinning) { S.spin -= dt; thr = 0; str = 0; }
  const maxSp = CFG.maxSpeed * S.boost, acc = 24;
  if (thr > 0) S.speed += acc * thr * dt * (1 - Math.max(0, S.speed) / (maxSp + 2)); else if (thr < 0) S.speed += (S.speed > 0 ? -40 : -12) * -thr * dt; else S.speed -= Math.sign(S.speed) * Math.min(Math.abs(S.speed), 6 * dt);
  if (br) S.speed -= Math.sign(S.speed) * Math.min(Math.abs(S.speed), 36 * dt);
  S.speed = clamp(S.speed, -6, maxSp);
  const steerRate = 2.5 * clamp(Math.abs(S.speed) / 5, 0, 1) * (S.speed >= 0 ? 1 : -1) * (br && Math.abs(S.speed) > 8 ? 1.5 : 1);
  S.steer = lerp(S.steer, str, 1 - Math.exp(-10 * dt)); S.heading += S.steer * steerRate * dt;
  if (spinning) S.heading += 14 * dt * Math.sign(S.spinT || 1);
  const fx_ = Math.sin(S.heading), fz = Math.cos(S.heading), rx = Math.cos(S.heading), rz = -Math.sin(S.heading);
  // lateral slip (drift): velocity keeps some sideways component that decays with grip
  S.lat += (-S.steer * S.speed * .12) * dt * 10; S.lat *= Math.exp(-(br ? 2.2 : 5.5) * dt); S.lat = clamp(S.lat, -7, 7);
  S.x += (fx_ * S.speed + rx * S.lat) * dt; S.z += (fz * S.speed + rz * S.lat) * dt;
  const lim = H - 1.7; let wall = false;
  if (S.x > lim) { S.x = lim; wall = true; } if (S.x < -lim) { S.x = -lim; wall = true; } if (S.z > lim) { S.z = lim; wall = true; } if (S.z < -lim) { S.z = -lim; wall = true; }
  if (wall && Math.abs(S.speed) > 5) { S.speed *= -.35; S.lat *= -.4; shake = Math.max(shake, .45); sfx("wall"); }
  S.tilt = lerp(S.tilt, -S.steer * clamp(S.speed / CFG.maxSpeed, 0, 1) * .12 + clamp(S.lat * .02, -.12, .12), 1 - Math.exp(-8 * dt));
  if ((Math.abs(S.lat) > 2.5 || (br && S.speed > 6)) && Math.random() < dt * 40) dust(S.x - fx_ * 1.3, S.z - fz * 1.3, 1);
  // transforms
  car.position.set(S.x, 0, S.z); car.rotation.y = S.heading; const bd = car.userData.body; bd.rotation.z = S.tilt; bd.rotation.x = clamp(-(thr) * .025 + (br ? .03 : 0), -.06, .06); bd.position.y = Math.sin(time * 28) * .012 * clamp(S.speed / CFG.maxSpeed, 0, 1);
  for (const w of car.userData.wheels) { w.spin.rotation.x += S.speed * dt / .42; if (w.front) w.pivot.rotation.y = S.steer * .5; }
  if (engine && AC) { const sp = Math.abs(S.speed) / CFG.maxSpeed; engine.o.frequency.setTargetAtTime(55 + sp * 130, AC.currentTime, .05); engine.o2.frequency.setTargetAtTime(110 + sp * 262, AC.currentTime, .05); engine.g.gain.setTargetAtTime(state === "playing" ? .035 + sp * .05 : 0, AC.currentTime, .08); engine.f.frequency.setTargetAtTime(500 + sp * 900, AC.currentTime, .05); }
  // --- monkeys ---
  spawnT -= dt; if (spawnT <= 0 && state === "playing") { spawnMonkey(); spawnT = CFG.spawnEvery; }
  for (let i = monkeys.length - 1; i >= 0; i--) {
    const k = monkeys[i], u = k.g.userData;
    if (k.dead) { k.dead += dt; const s = clamp(1 - k.dead * 1.2, 0, 1); k.g.scale.set(1.4 * (1 + k.dead), .12 + .05 * s, 1.4 * (1 + k.dead)); k.g.position.y = 0; if (k.dead > 1.1) { scene.remove(k.g); monkeys.splice(i, 1); } continue; }
    k.pop = Math.min(1, k.pop + dt * 3); const sc = k.pop < 1 ? 1 + Math.sin(k.pop * Math.PI) * .25 : 1; k.g.scale.setScalar(clamp(k.pop * 1.1, 0, 1) * sc);
    const dx = k.x - S.x, dz = k.z - S.z, dist = Math.hypot(dx, dz); k.t += dt;
    let sp = 0;
    if (k.windup > 0) { k.windup -= dt; sp = 0; k.dir = Math.atan2(-dx, -dz) + Math.PI * 0; u.arms[0].rotation.x = u.arms[1].rotation.x = -2.6 + Math.sin(k.windup * 30) * .2; if (k.windup <= 0) { throwBanana(k); u.arms[0].rotation.x = u.arms[1].rotation.x = 1.2; } }
    else {
      k.throwT -= dt; if (k.throwT <= 0 && state === "playing" && dist < CFG.throwRange) { k.windup = .55; k.throwT = rnd(CFG.throwEvery * .8, CFG.throwEvery * 1.5); }
      if (dist < 8) { k.dir = Math.atan2(dx, dz); sp = 4.8; } // panic: run away from the car
      else { if (Math.random() < dt * .6) k.dir += rnd(-1.4, 1.4); sp = 2.4; }
      u.arms[0].rotation.x = Math.sin(k.t * 9) * .7; u.arms[1].rotation.x = -Math.sin(k.t * 9) * .7;
    }
    k.x += Math.sin(k.dir) * sp * dt; k.z += Math.cos(k.dir) * sp * dt;
    if (Math.abs(k.x) > H - 2) { k.x = clamp(k.x, -H + 2, H - 2); k.dir = Math.atan2(-k.x, -k.z) + rnd(-.5, .5); } if (Math.abs(k.z) > H - 2) { k.z = clamp(k.z, -H + 2, H - 2); k.dir = Math.atan2(-k.x, -k.z) + rnd(-.5, .5); }
    k.hop += dt * (sp > 0 ? 10 : 3); k.g.position.set(k.x, Math.abs(Math.sin(k.hop)) * (sp > 3 ? .45 : .12), k.z); k.g.rotation.y = lerpAng(k.g.rotation.y, k.dir, 1 - Math.exp(-10 * dt));
    u.legs[0].rotation.x = Math.sin(k.hop) * .8 * (sp > 0 ? 1 : .2); u.legs[1].rotation.x = -Math.sin(k.hop) * .8 * (sp > 0 ? 1 : .2); u.tail.rotation.z = Math.sin(k.t * 6) * .4; u.m.rotation.z = Math.sin(k.hop) * .06 * (sp > 0 ? 1 : 0);
    // squash!
    if (state === "playing" && Math.hypot(k.x - S.x, k.z - S.z) < 1.9 && Math.abs(S.speed) > 3 && S.spin <= 0) {
      k.dead = .001; squashed++; combo++; comboT = 2.2; sfx("splat"); burst(k.x, 1, k.z, "#8a5a34", 12, 6, 6); burst(k.x, 1.2, k.z, "#ffd21f", 8, 5, 7, .9); burst(k.x, 1, k.z, "#ffffff", 5, 4, 5, .6, .6);
      shake = Math.max(shake, .3); S.speed *= .93; hitStop = .07; pulseT = 1; camera.fov += 5; camera.updateProjectionMatrix(); floatText(combo > 1 ? `${SPEC.text.kill.replace("!", "")} x${combo}!` : SPEC.text.kill, k.x, 2.4, k.z, combo > 1 ? "big" : ""); hud();
      if (squashed >= CFG.win) endGame(true);
    }
  }
  // --- bananas ---
  for (let i = bananas.length - 1; i >= 0; i--) {
    const b = bananas[i]; b.t += dt; const u = clamp(b.t / b.dur, 0, 1), x = lerp(b.sx, b.tx, u), z = lerp(b.sz, b.tz, u), y = 2.4 + (0 - 2.4) * u + Math.sin(u * Math.PI) * 6;
    b.g.position.set(x, Math.max(.3, y), z); b.g.rotation.set(b.t * b.rot, b.t * b.rot * .7, 0); const pulse = .85 + Math.sin(b.t * 14) * .15; b.mk.scale.setScalar(.6 + .4 * u * pulse); b.mk.material.opacity = .35 + .5 * u;
    if (u >= 1) {
      const d = Math.hypot(b.tx - S.x, b.tz - S.z); scene.remove(b.g); scene.remove(b.mk); bananas.splice(i, 1);
      if (d < CFG.bananaHitR && state === "playing") { hits++; S.spin = .9; S.spinT = Math.random() < .5 ? 1 : -1; S.speed *= .35; shake = 1; flash = 1; combo = 0; sfx("hit"); burst(S.x, 1.2, S.z, "#ffd21f", 16, 6, 6); burst(S.x, 1.2, S.z, "#ff5a3c", 8, 5, 6); floatText(SPEC.projectile.hitLabel, S.x, 2.8, S.z, "bad"); hud(); if (hits >= CFG.maxHits) endGame(false); }
      else { burst(b.tx, .3, b.tz, "#ffd21f", 6, 3, 3, .5); }
    }
  }
  // --- fx ---
  for (let i = fx.length - 1; i >= 0; i--) { const p = fx[i]; p.life -= dt; if (p.life <= 0) { scene.remove(p.m); fx.splice(i, 1); continue; } p.vy -= p.g * dt; p.m.position.x += p.vx * dt; p.m.position.y = Math.max(.05, p.m.position.y + p.vy * dt); p.m.position.z += p.vz * dt; const f = p.life / p.max; if (p.grow) p.m.scale.multiplyScalar(1 + p.grow * dt); else p.m.scale.setScalar(Math.max(.01, p.s0 * (.3 + .7 * f))); if (p.m.material.transparent) p.m.material.opacity = Math.min(.55, f); }
  // --- camera ---
  const cd = 9.5 + clamp(S.speed / CFG.maxSpeed, 0, 1) * 2.2, tx = S.x - Math.sin(S.heading) * cd, tz = S.z - Math.cos(S.heading) * cd; const kf = 1 - Math.exp(-5 * dt);
  camPos.x = lerp(camPos.x, tx, kf); camPos.z = lerp(camPos.z, tz, kf); camPos.y = lerp(camPos.y, 6.2 + clamp(S.speed / CFG.maxSpeed, 0, 1) * 1.3, kf);
  shake = Math.max(0, shake - dt * 2.2); const sh = shake * shake * .6; camera.position.set(camPos.x + rnd(-sh, sh), camPos.y + rnd(-sh, sh), camPos.z + rnd(-sh, sh));
  camLook.x = lerp(camLook.x, S.x + Math.sin(S.heading) * 4, kf); camLook.z = lerp(camLook.z, S.z + Math.cos(S.heading) * 4, kf); camera.lookAt(camLook.x, 1.1, camLook.z);
  const wantFov = 58 + clamp(S.speed / CFG.maxSpeed, 0, 1) * 10; if (Math.abs(camera.fov - wantFov) > .05) { camera.fov = lerp(camera.fov, wantFov, 1 - Math.exp(-4 * dt)); camera.updateProjectionMatrix(); }
  sun.position.set(S.x + 18, 30, S.z + 12); sun.target.position.set(S.x, 0, S.z); sun.target.updateMatrixWorld();
  flash = Math.max(0, flash - dt * 2.5); $("flash").style.opacity = flash * .55; hudSpd.textContent = Math.round(Math.abs(S.speed) * 6.5) + " km/h";
  hudCombo.textContent = combo > 1 ? `Combo x${combo}` : ""; hudCombo.style.opacity = combo > 1 ? 1 : 0;
}
const camPos = new T.Vector3(0, 7, 24), camLook = new T.Vector3(0, 1, 14); function camYaw() { return Math.atan2(camLook.x - camPos.x, camLook.z - camPos.z); }
function lerpAng(a, b, t) { return a + angDiff(a, b) * t; }
function endGame(win) { state = win ? "won" : "lost"; sfx(win ? "win" : "lose"); $("endt").textContent = win ? SPEC.text.win : SPEC.text.lose; $("ends").textContent = win ? `You ${SPEC.enemy.verb} all ${CFG.win} ${SPEC.enemy.nouns}!` : `${SPEC.enemy.nouns[0].toUpperCase() + SPEC.enemy.nouns.slice(1)} ${SPEC.enemy.verb}: ${squashed}/${CFG.win}`; $("end").className = "show " + (win ? "win" : "lose"); if (win) burst(S.x, 3, S.z, "#ffd21f", 40, 9, 10, 1.6, 1.4); }
// text labels follow world positions
const vtmp = new T.Vector3();
function updateTexts(dt) { for (let i = texts.length - 1; i >= 0; i--) { const t = texts[i]; t.t += dt; t.wy += dt * 1.6; vtmp.set(t.wx, t.wy, t.wz).project(camera); const x = (vtmp.x * .5 + .5) * innerWidth, y = (-vtmp.y * .5 + .5) * innerHeight; t.el.style.transform = `translate(${x}px,${y}px) translate(-50%,-50%) scale(${1 + Math.min(.3, t.t * 2)})`; t.el.style.opacity = clamp(1.6 - t.t, 0, 1); if (t.t > 1.4) { t.el.remove(); texts.splice(i, 1); } } }

// ---------- loop ----------
function resize() { const w = innerWidth, h = innerHeight; renderer.setSize(w, h, false); camera.aspect = w / h; camera.fov0 = camera.fov; camera.updateProjectionMatrix(); }
addEventListener("resize", resize); resize();
let pulseT = 0; let last = performance.now(), fpsAcc = 0, fpsN = 0, fps = 60; let started = false;
function frame(now) {
  requestAnimationFrame(frame);
  let dt = (now - last) / 1000; last = now; if (!isFinite(dt) || dt < 0) dt = 1 / 60; dt = Math.min(dt, 1 / 20);
  fpsAcc += dt; fpsN++; if (fpsAcc > 1) { fps = Math.round(fpsN / fpsAcc); fpsAcc = 0; fpsN = 0; if (/fps/.test(hash)) $("fps").textContent = fps + " fps"; }
  if (state === "playing" || true) step(state === "playing" ? dt : dt * .35);
  updateTexts(dt); FX.update({ time, speed01: clamp(Math.abs(S.speed) / CFG.maxSpeed, 0, 1) ** 1.5, shake, flash, pulse: Math.max(0, pulseT) }); pulseT = Math.max(0, pulseT - dt * 4); FX.render();
  if (!started) { started = true; $("loading").style.display = "none"; }
}
// ---------- test hooks (autopilot + snapshot) ----------
window.__mrr = { pilot: () => { const alive = monkeys.filter(k => !k.dead); if (!alive.length) { stick.on = false; return; } alive.sort((a, b) => Math.hypot(a.x - S.x, a.z - S.z) - Math.hypot(b.x - S.x, b.z - S.z)); const k = alive[0], w = Math.atan2(k.x - S.x, k.z - S.z), a = camYaw() - w; stick.on = true; stick.x = Math.sin(a); stick.y = Math.cos(a); }, get state() { return { state, squashed, hits, monkeys: monkeys.length, bananas: bananas.length, fps, x: +S.x.toFixed(1), z: +S.z.toFixed(1), speed: +S.speed.toFixed(1) }; },
  step: n => { for (let i = 0; i < n; i++) step(1 / 60); FX.update({ time, speed01: clamp(Math.abs(S.speed) / CFG.maxSpeed, 0, 1) ** 1.5, shake, flash }); FX.render(); }, auto: on => { window.__auto = on; }, setStick: (x, y) => { stick.on = !!(x || y); stick.x = x; stick.y = y; }, shot: () => cv.toDataURL("image/png") };
reset(); hud(); camPos.set(0, 7, 24); camLook.set(0, 1, 14);
requestAnimationFrame(frame);
})();
