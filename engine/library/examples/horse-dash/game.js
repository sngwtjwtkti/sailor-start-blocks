// Horse Dash: a 3D three-lane endless runner. Written against Sailor3D Live and the Sailor Kit.
(function () {
  "use strict";
  const T = Kit.SPEC.theme.palette, store = Kit.store("horse-dash"), save = store.get() || { best: 0, coins: 0 };
  const LANES = [-2.2, 0, 2.2], GROUND_Y = 0, GRAV = 30, JUMP_V = 11.5;
  const app = document.getElementById("app"); Kit.mount(app);

  /* ---------- screen ---------- */
  const stage = Kit.el("div", "stage"), canvas = Kit.el("canvas", "fill"); stage.appendChild(canvas); app.appendChild(stage);
  const hud = Kit.el("div", "hud"), distEl = Kit.el("div", "pill", "0 m"), coinEl = Kit.el("div", "pill coinpill", "0");
  const gear = Kit.el("button", "iconbtn"); gear.setAttribute("aria-label", "Settings"); gear.innerHTML = Kit.ui("gear");
  hud.append(distEl, Kit.el("div", "sp"), coinEl, gear); stage.appendChild(hud);
  const hint = Kit.el("div", "hint"); hint.innerHTML = "<b>Swipe</b> to change lanes<br><b>Tap</b> to jump"; stage.appendChild(hint);
  const startBtn = Kit.el("button", "btn big startbtn", "Tap to gallop"); stage.appendChild(startBtn);

  /* ---------- world ---------- */
  const W = new Sailor3D.World(canvas, { palette: { c1: "#B5693B", c2: "#33211A", c3: "#F2E4CC", ink: "#2A1B14", bg: T.bg, accent: T.accent }, fog: { color: "#DDEFE0", near: 28, far: 120 }, outline: 1.5 });
  W.light.dir = [-0.5, 0.85, 0.45];

  // ground tiles (recycled), meadow plus a dirt track
  const TILE = 12, TILES = 9, tiles = [];
  for (let i = 0; i < TILES; i++) {
    const g = W.group({ pos: [0, 0, -i * TILE + TILE] }), alt = i % 2;
    g.box(80, 0.2, TILE + 0.02, { pos: [0, -0.1, 0], color: alt ? "#8BCB5E" : "#82C256", noOutline: true });
    g.box(7.6, 0.22, TILE + 0.02, { pos: [0, -0.09, 0], color: alt ? "#E2C493" : "#D9B986", noOutline: true });
    for (const s of [-1, 1]) { g.box(0.18, 0.22, TILE + 0.02, { pos: [s * 3.9, -0.08, 0], color: "#B58B5B", noOutline: true }); g.limb([s * 4.4, 0, -TILE / 2 + 1.5], [s * 4.4, 0.85, -TILE / 2 + 1.5], 0.09, 0.09, { color: "#8A5B34", round: false }); g.limb([s * 4.4, 0.7, -TILE / 2 + 1.5], [s * 4.4, 0.7, TILE / 2 + 1.5], 0.06, 0.06, { color: "#A87848", round: false }); }
    tiles.push(g);
  }
  // trees (recycled)
  const trees = [];
  function makeTree(x, z, s) {
    const t = W.group({ pos: [x, 0, z], scale: s }); t.cyl(0.22, 0.3, 1.4, { pos: [0, 0.7, 0], color: "#7A5230" });
    t.cone(1.25, 2.2, { pos: [0, 2.2, 0], color: "#3F9B4D" }); t.cone(0.95, 1.8, { pos: [0, 3.1, 0], color: "#4DB05A" }); t.blob = W.blob(1.2 * s, { pos: [x, 0.03, z] }); return t;
  }
  const rnd = Kit.rng(Kit.seed());
  for (let i = 0; i < 20; i++) { const side = i % 2 ? 1 : -1, t = makeTree(side * (7 + rnd() * 8), -i * 6 + 6, 0.9 + rnd() * 0.7); t.side = side; trees.push(t); }
  // hills on the horizon
  [[-30, -86, 15], [10, -92, 19], [40, -84, 12], [-52, -90, 17]].forEach(h => W.sphere(h[2], { pos: [h[0], -h[2] * 0.5, h[1]], scale: [1.7, 1, 1], color: "#74B86A", noOutline: true }));

  /* ---------- the horse ---------- */
  function buildHorse() {
    const coat = "#B5693B", dark = "#33211A", pale = "#F2E4CC", root = W.group(), H = root.group({ rot: [0, 90, 0] }), B = H.group(), legs = [];
    B.capsule(0.47, 0.95, { rot: [0, 0, 90], pos: [0, 1.4, 0], scale: [1, 1, 0.88], color: coat });
    B.sphere(0.55, { pos: [-0.6, 1.44, 0], scale: [0.95, 1.02, 0.88], color: coat }); B.sphere(0.5, { pos: [0.62, 1.5, 0], scale: [0.95, 1.05, 0.86], color: coat });
    B.sphere(0.36, { pos: [0.1, 1.1, 0], scale: [1.7, 0.6, 0.95], color: W.shade(coat, -0.1) });
    const R = Math.PI / 180, nb = [0.72, 1.62, 0], na = 36, nl = 1.0, nd = [Math.sin(na * R), Math.cos(na * R)], nt = [nb[0] + nd[0] * nl, nb[1] + nd[1] * nl, 0];
    B.limb(nb, nt, 0.3, 0.17, { color: coat });
    const head = B.group({ pos: nt }), hd = [Math.cos(38 * R), -Math.sin(38 * R)], hp = t => [hd[0] * t, hd[1] * t, 0];
    head.limb(hp(-0.02), hp(0.34), 0.19, 0.15, { color: coat }); head.limb(hp(0.3), hp(0.62), 0.15, 0.115, { color: W.mix(coat, pale, 0.18) });
    head.sphere(0.115, { pos: hp(0.66), scale: [1.1, 0.95, 0.9], color: W.mix(coat, pale, 0.45) });
    [-1, 1].forEach(s => { head.cone(0.06, 0.26, { pos: [-0.03, 0.2, s * 0.1], rot: [s * 10, 0, 8], color: coat }); head.sphere(0.04, { pos: [hp(0.17)[0] + 0.02, hp(0.17)[1] + 0.07, s * 0.165], color: "ink" }); head.sphere(0.012, { pos: [hp(0.17)[0] + 0.04, hp(0.17)[1] + 0.09, s * 0.2], color: "#ffffff", emissive: 1 }); });
    const mane = B.group();
    for (let i = 0; i < 8; i++) { const t = i / 7; mane.sphere(0.15 - t * 0.035, { pos: [nb[0] + nd[0] * nl * t - nd[1] * 0.2, nb[1] + nd[1] * nl * t + nd[0] * 0.2, 0], scale: [0.8, 1.2, 0.5], rot: [0, 0, -na], color: dark }); }
    mane.sphere(0.1, { pos: [nt[0] + 0.1, nt[1] + 0.1, 0], scale: [0.9, 1.2, 0.5], color: dark });
    const tail = B.group({ pos: [-1.05, 1.78, 0] }), tp = [[0, 0, 0], [-0.25, -0.2, 0], [-0.37, -0.58, 0], [-0.35, -0.98, 0]], tr = [0.11, 0.11, 0.09, 0.05];
    for (let i = 0; i < 3; i++) tail.limb(tp[i], tp[i + 1], tr[i], tr[i + 1], { color: dark });
    function leg(x, z, hind) {
      const hip = B.group({ pos: [x, 1.12, z] }), th = hip.group(), kx = hind ? -0.1 : 0.02;
      th.limb([0, 0, 0], [kx, -0.5, 0], hind ? 0.2 : 0.15, 0.1, { color: coat });
      const knee = th.group({ pos: [kx, -0.5, 0] });
      knee.limb([0, 0, 0], [hind ? -0.03 : 0, -0.45, 0], 0.085, 0.07, { color: coat }); knee.cyl(0.082, 0.085, 0.16, { pos: [hind ? -0.03 : 0, -0.47, 0], color: pale }); knee.cyl(0.1, 0.12, 0.1, { pos: [hind ? -0.03 : 0, -0.575, 0], color: dark });
      legs.push({ th, knee, hind });
    }
    leg(0.64, 0.2, false); leg(0.58, -0.2, false); leg(-0.66, 0.22, true); leg(-0.62, -0.22, true);
    const shadow = W.blob(1.5, { alpha: 0.32 });
    return { root, H, B, tail, legs, head, shadow };
  }
  const horse = buildHorse();

  /* ---------- obstacles and coins ---------- */
  const TYPES = {
    fence: { w: 2.0, h: 0.95, d: 0.5, build(g) { for (const s of [-0.85, 0.85]) g.limb([s, 0, 0], [s, 0.95, 0], 0.1, 0.1, { color: "#8A5B34", round: false }); g.limb([-0.95, 0.35, 0], [0.95, 0.35, 0], 0.07, 0.07, { color: "#B07C48", round: false }); g.limb([-0.95, 0.75, 0], [0.95, 0.75, 0], 0.07, 0.07, { color: "#B07C48", round: false }); g.box(1.7, 0.12, 0.04, { pos: [0, 0.55, 0.05], rot: [0, 0, 8], color: "#E9D4A8" }); } },
    hay: { w: 1.5, h: 1.25, d: 1.2, build(g) { g.cyl(0.62, 0.62, 1.4, { pos: [0, 0.62, 0], rot: [0, 0, 90], color: "#E8C45A" }); g.torus(0.62, 0.035, { pos: [-0.3, 0.62, 0], rot: [0, 90, 0], color: "#B88A2E" }); g.torus(0.62, 0.035, { pos: [0.3, 0.62, 0], rot: [0, 90, 0], color: "#B88A2E" }); } },
    rock: { w: 1.6, h: 1.1, d: 1.4, build(g) { g.sphere(0.75, { pos: [0, 0.45, 0], scale: [1.1, 0.8, 1], flat: true, seg: 6, color: "#8D95A6" }); g.sphere(0.45, { pos: [0.45, 0.28, 0.3], scale: [1, 0.8, 1], flat: true, seg: 6, color: "#A7AEBD" }); } },
    cart: { w: 2.0, h: 2.3, d: 2.4, tall: true, build(g) { g.box(1.9, 0.75, 2.2, { pos: [0, 1.0, 0], color: "#C0432F" }); g.box(2.0, 0.12, 2.3, { pos: [0, 1.42, 0], color: "#E9D4A8" }); g.sphere(1.0, { pos: [0, 1.95, 0], scale: [0.95, 0.55, 1.1], color: "#F3E6C4" }); for (const x of [-1.0, 1.0]) for (const z of [-0.75, 0.75]) g.cyl(0.45, 0.45, 0.16, { pos: [x, 0.45, z], rot: [0, 0, 90], color: "#33211A" }); } }
  };
  const obstacles = [], coins = [], sparks = [];
  function spawnObstacle(type, lane, z) {
    const d = TYPES[type], g = W.group({ pos: [LANES[lane], 0, z] }); d.build(g); const blob = W.blob(Math.max(d.w, d.d) * 0.6, { pos: [LANES[lane], 0.03, z], alpha: 0.28 });
    const o = { type, lane, z, def: d, g, blob }; obstacles.push(o); return o;
  }
  function spawnCoin(lane, z, y) {
    const g = W.group({ pos: [LANES[lane], y, z] }); g.torus(0.36, 0.1, { rot: [0, 0, 0], color: "#F6C945", shine: 0.8, emissive: 0.25, seg: 16 }); g.cyl(0.2, 0.2, 0.08, { rot: [90, 0, 0], color: "#E3A92B", seg: 12 });
    const c = { lane, z, y, g, taken: false }; coins.push(c); return c;
  }
  const sparkPool = []; for (let i = 0; i < 14; i++) { const s = W.sphere(0.09, { color: "#FFE08A", emissive: 1, seg: 6, noOutline: true }); s.show(false); sparkPool.push({ n: s, life: 0, v: [0, 0, 0] }); }
  function burst(x, y, z, n) { let k = 0; for (const s of sparkPool) { if (s.life > 0 || k >= n) continue; k++; s.life = 0.5; s.n.setPos(x, y, z).show(true); const a = rnd() * 6.28; s.v = [Math.cos(a) * 3, 3 + rnd() * 2, Math.sin(a) * 3]; } }

  /* ---------- state ---------- */
  const S = { mode: "ready", lane: 1, x: 0, y: 0, vy: 0, z: 0, dist: 0, coins: 0, speed: 0, t: 0, phase: 0, tilt: 0, over: 0, shake: 0, nextRow: 30, grounded: true, runCoins: 0, ghost: false };
  function reset() {
    obstacles.splice(0).forEach(o => { o.g.remove(); o.blob.remove(); }); coins.splice(0).forEach(c => c.g.remove());
    Object.assign(S, { mode: "ready", lane: 1, x: 0, y: 0, vy: 0, dist: 0, coins: 0, speed: 0, over: 0, shake: 0, nextRow: 30, grounded: true, runCoins: 0, tilt: 0 });
    horse.root.setRot(0, 0, 0); hint.hidden = false; startBtn.hidden = false; update(0);
  }
  function begin() { if (S.mode !== "ready") return; S.mode = "run"; S.speed = 10; hint.hidden = true; startBtn.hidden = true; Kit.sound.tap(); Kit.bridge.track("run_start"); }
  function laneTo(d) { if (S.mode !== "run") return; const n = Math.max(0, Math.min(2, S.lane + d)); if (n !== S.lane) { S.lane = n; Kit.sound.flip(); } }
  function jump() { if (S.mode === "ready") { begin(); return; } if (S.mode !== "run" || !S.grounded) return; S.vy = JUMP_V; S.grounded = false; Kit.sound.flap(); Kit.bridge.haptic(); }

  function spawnRow() {
    const z = -S.nextRow - S.z * 0, pat = Math.floor(rnd() * 4), free = Math.floor(rnd() * 3), kinds = ["fence", "hay", "rock", "fence"];
    for (let l = 0; l < 3; l++) {
      if (l === free && pat !== 3) { if (rnd() < 0.8) { for (let i = 0; i < 4; i++) spawnCoin(l, z - i * 1.8, 0.9); } continue; }
      if (pat === 2 && l !== (free + 1) % 3 && rnd() < 0.5) continue;
      const tall = rnd() < 0.28 && S.dist > 80; spawnObstacle(tall ? "cart" : kinds[Math.floor(rnd() * kinds.length)], l, z);
    }
    if (pat === 3) { const l = free; spawnObstacle("fence", l, z); for (let i = 0; i < 3; i++) spawnCoin(l, z + 0.2 + (i - 1) * 0.9 - 0.2, 1.9 - Math.abs(i - 1) * 0.5); }
    S.nextRow += 11 + rnd() * 6 - Math.min(S.dist / 80, 4);
  }

  /* ---------- per-frame ---------- */
  function animateHorse(dt) {
    S.phase += dt * (S.mode === "run" ? 5.2 + S.speed * 0.34 : 2.2);
    const run = S.mode === "run" && S.grounded, p = S.phase, fold = !S.grounded ? 1 : 0;
    horse.legs.forEach((L, i) => {
      const off = [0, 0.8, Math.PI, Math.PI + 0.8][i], s = Math.sin(p + off), c = Math.cos(p + off);
      const swing = fold ? (L.hind ? -28 : 36) : (run ? s * 38 : s * 6), bend = fold ? (L.hind ? 62 : -64) : (run ? -Math.max(0, c) * 58 * (L.hind ? -0.8 : 1) : 0);
      L.th.setRot(0, 0, swing); L.knee.setRot(0, 0, bend);
    });
    const bob = run ? Math.abs(Math.sin(p)) * 0.09 : Math.sin(p) * 0.015;
    horse.B.setPos(0, bob, 0); horse.B.setRot(0, 0, fold ? (S.vy > 0 ? 9 : -7) : (run ? Math.sin(p * 2) * 2.4 : 0));
    horse.tail.setRot(0, Math.sin(p * 1.3) * 14, 12 + Math.sin(p) * 8); horse.head.setRot(0, 0, run ? Math.sin(p) * 4 : Math.sin(p) * 2);
  }
  function update(dt) {
    S.t += dt;
    if (S.mode === "run") {
      S.speed = Math.min(19, 10 + S.dist / 55); S.dist += S.speed * dt; S.z += S.speed * dt;
      const tx = LANES[S.lane]; S.x += (tx - S.x) * Math.min(1, dt * 11); S.tilt += ((tx - S.x) * 7 - S.tilt) * Math.min(1, dt * 10);
      S.vy -= GRAV * dt; S.y += S.vy * dt; if (S.y <= GROUND_Y) { S.y = GROUND_Y; S.vy = 0; S.grounded = true; }
      while (S.nextRow - S.z < 70) spawnRow();
      const px0 = S.x - 0.6, px1 = S.x + 0.6, py0 = S.y, py1 = S.y + 1.9;
      for (const o of obstacles) {
        const oz = o.z + S.z, d = o.def; o.g.setPos(LANES[o.lane], 0, oz); o.blob.setPos(LANES[o.lane], 0.03, oz);
        const ox0 = LANES[o.lane] - d.w / 2 + 0.2, ox1 = LANES[o.lane] + d.w / 2 - 0.2;
        if (S.mode === "run" && px1 > ox0 && px0 < ox1 && Math.abs(oz) < d.d / 2 + 0.55 && py0 < d.h - 0.1 && py1 > 0) crash();
      }
      for (const c of coins) {
        const cz = c.z + S.z; c.g.setPos(LANES[c.lane], c.y + Math.sin(S.t * 3 + c.z) * 0.08, cz); c.g.setRot(0, S.t * 180, 0);
        if (!c.taken && Math.abs(cz) < 0.9 && Math.abs(LANES[c.lane] - S.x) < 1.0 && Math.abs((c.y) - (S.y + 1.0)) < 1.5) { c.taken = true; c.g.show(false); S.coins++; S.runCoins++; Kit.sound.coin(); burst(LANES[c.lane], c.y + 0.3, cz, 6); }
      }
      for (let i = obstacles.length - 1; i >= 0; i--) if (obstacles[i].z + S.z > 14) { obstacles[i].g.remove(); obstacles[i].blob.remove(); obstacles.splice(i, 1); }
      for (let i = coins.length - 1; i >= 0; i--) if (coins[i].z + S.z > 14) { coins[i].g.remove(); coins.splice(i, 1); }
    } else if (S.mode === "over") { S.over += dt; S.speed = Math.max(0, S.speed - dt * 22); S.z += S.speed * dt; horse.root.setRot(0, 0, Math.min(90, S.over * 220)); S.y = Math.max(0, S.y - dt * 4); }
    // scenery scroll
    tiles.forEach((g, i) => { const base = -i * TILE + TILE; let z = base + (S.z % (TILE * TILES)); if (z > TILE * 1.5) z -= TILE * TILES; g.setPos(0, 0, z); });
    trees.forEach((t, i) => { const base = -i * 6 + 6; let z = base + (S.z % 120); if (z > 12) z -= 120; t.setPos(t.side * (7 + (i * 37 % 8)), 0, z); t.blob.setPos(t.side * (7 + (i * 37 % 8)), 0.03, z); });
    animateHorse(dt);
    const lean = Math.max(-14, Math.min(14, -S.tilt)); if (S.mode !== "over") horse.root.setRot(0, 0, 0); horse.root.setPos(S.x, S.y, 0); horse.B.o.rot = horse.B.o.rot; horse.H.setRot(lean * 0.4, 90, 0);
    horse.shadow.setPos(S.x, 0.03, 0); horse.shadow.setScale(Math.max(0.5, 1 - S.y * 0.18), 1, Math.max(0.5, 1 - S.y * 0.18));
    for (const s of sparkPool) if (s.life > 0) { s.life -= dt; s.v[1] -= 14 * dt; const p = s.n.o.pos; s.n.setPos(p[0] + s.v[0] * dt, p[1] + s.v[1] * dt, p[2] + s.v[2] * dt); if (s.life <= 0) s.n.show(false); }
    S.shake = Math.max(0, S.shake - dt * 2.4); const sh = S.shake * S.shake * 0.5;
    W.camera.pos = [S.x * 0.55 + (rnd() - 0.5) * sh, 4.6 + S.y * 0.35 + (rnd() - 0.5) * sh, 8.4]; W.camera.target = [S.x * 0.7, 1.5 + S.y * 0.3, -6]; W.camera.fov = 58 + Math.min(S.speed, 19) * 0.25;
    distEl.textContent = Math.floor(S.dist) + " m"; coinEl.textContent = String(save.coins + S.coins);
  }
  function crash() {
    if (S.mode !== "run" || S.ghost) return; S.mode = "over"; S.over = 0; S.shake = 1; Kit.sound.bad(); Kit.bridge.haptic();
    const m = Math.floor(S.dist), best = m > save.best; save.best = Math.max(save.best, m); save.coins += S.runCoins; store.set(save); Kit.bridge.track("run_end", { m, coins: S.runCoins });
    setTimeout(() => Kit.modal({ title: best ? "New best!" : "Tumbled!", text: "You galloped " + m + " m and collected " + S.runCoins + " coins. Best: " + save.best + " m.", buttons: [{ label: "Play again", id: "again", onClick: reset }] }), Kit.QA ? 120 : 700);
  }

  /* ---------- input: swipe for lanes, tap or swipe up to jump, keys on desktop ---------- */
  let down = null;
  canvas.addEventListener("pointerdown", e => { down = { x: e.clientX, y: e.clientY, done: false }; try { canvas.setPointerCapture(e.pointerId); } catch (_) {} });
  canvas.addEventListener("pointermove", e => { if (!down || down.done) return; const dx = e.clientX - down.x, dy = e.clientY - down.y; if (Math.abs(dx) > 28 && Math.abs(dx) > Math.abs(dy)) { laneTo(dx > 0 ? 1 : -1); down.done = true; } else if (dy < -34) { jump(); down.done = true; } });
  canvas.addEventListener("pointerup", () => { if (down && !down.done) jump(); down = null; });
  window.addEventListener("keydown", e => { if (e.key === "ArrowLeft" || e.key === "a") laneTo(-1); else if (e.key === "ArrowRight" || e.key === "d") laneTo(1); else if (e.key === " " || e.key === "ArrowUp" || e.key === "w") { e.preventDefault(); jump(); } });
  startBtn.addEventListener("click", begin); gear.addEventListener("click", () => Kit.settings({ onSound: Kit.setSound, onReset: () => { save.best = 0; save.coins = 0; store.set(save); reset(); } }));

  W.loop(update); reset();
  Kit.hooks({
    state: () => ({ mode: S.mode, score: Math.floor(S.dist), coins: S.coins, lane: S.lane, y: +S.y.toFixed(2), speed: +S.speed.toFixed(1), fps: W.stats.fps, tris: W.stats.tris, draws: W.stats.draws, obstacles: obstacles.length }),
    act: (name, arg) => { if (name === "ghost") S.ghost = arg !== false; if (name === "ram") { spawnObstacle("cart", S.lane, -6 - S.z); } if (name === "coin") { spawnCoin(S.lane, -4 - S.z, 1.0); } }
  });
})();
