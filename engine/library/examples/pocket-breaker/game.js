// Pocket Breaker: a 2D canvas brick breaker with levels, lives, particles and touch drag. Written against the Sailor Kit.
(function () {
  "use strict";
  const T = Kit.SPEC.theme.palette, store = Kit.store("pocket-breaker"), save = store.get() || { best: 0, level: 0 };
  const app = document.getElementById("app"); Kit.mount(app);
  const stage = Kit.el("div", "stage"), cv = Kit.el("canvas", "fill"), ctx = cv.getContext("2d"); stage.appendChild(cv); app.appendChild(stage);
  const hud = Kit.el("div", "hud"), scoreEl = Kit.el("div", "pill", "0"), livesEl = Kit.el("div", "pill", ""), gear = Kit.el("button", "iconbtn");
  gear.setAttribute("aria-label", "Settings"); gear.innerHTML = Kit.ui("gear"); hud.append(scoreEl, Kit.el("div", "sp"), livesEl, gear); stage.appendChild(hud);
  const COLORS = [T.art1, T.accent, T.art2, "#F2C230", "#3E9B6B"];
  const LEVELS = [
    ["..11111..", ".2222222.", "333333333"], ["1.1.1.1.1", ".2.2.2.2.", "3.3.3.3.3", ".4.4.4.4."], ["111111111", "2.......2", "3.33333.3", "4.......4", "555555555"]
  ];
  let W = 0, H = 0, dpr = 1, bricks = [], balls = [], parts = [], shake = 0;
  const S = { mode: "ready", level: 0, score: 0, lives: 3, px: 0, pw: 70, t: 0 };
  function resize() { dpr = Math.min(window.devicePixelRatio || 1, 2); W = cv.clientWidth; H = cv.clientHeight; cv.width = W * dpr; cv.height = H * dpr; ctx.setTransform(dpr, 0, 0, dpr, 0, 0); S.pw = Math.max(64, W * 0.2); }
  function loadLevel(n) {
    bricks = []; const rows = LEVELS[n % LEVELS.length], cols = 9, gap = 5, bw = (W - 28 - gap * (cols - 1)) / cols, bh = 20;
    rows.forEach((r, y) => [...r].forEach((ch, x) => { if (ch !== ".") bricks.push({ x: 14 + x * (bw + gap), y: 90 + y * (bh + gap), w: bw, h: bh, hp: 1 + (n >= 1 && y === 0 ? 1 : 0), c: COLORS[(+ch - 1) % COLORS.length] }); }));
    S.level = n; balls = []; serve();
  }
  function serve() { balls = [{ x: S.px, y: H - 70, vx: 0, vy: 0, r: 8, stuck: true }]; }
  function launch() { const b = balls[0]; if (b && b.stuck) { const sp = 360 + S.level * 30, a = (-90 + (Math.random() * 40 - 20)) * Math.PI / 180; b.vx = Math.cos(a) * sp; b.vy = Math.sin(a) * sp; b.stuck = false; Kit.sound.tap(); } }
  function begin() { if (S.mode === "ready") { S.mode = "play"; launch(); } else if (S.mode === "play") launch(); }
  function reset(n) { Object.assign(S, { mode: "ready", score: 0, lives: 3 }); S.px = W / 2; loadLevel(n || 0); }
  function pop(b) { for (let i = 0; i < 10; i++) { const a = Math.random() * 6.28, v = 60 + Math.random() * 160; parts.push({ x: b.x + b.w / 2, y: b.y + b.h / 2, vx: Math.cos(a) * v, vy: Math.sin(a) * v - 40, life: 0.5, c: b.c }); } }
  function step(dt) {
    S.t += dt;
    for (const b of balls) {
      if (b.stuck) { b.x = S.px; b.y = H - 70; continue; }
      b.x += b.vx * dt; b.y += b.vy * dt;
      if (b.x < b.r) { b.x = b.r; b.vx = Math.abs(b.vx); } if (b.x > W - b.r) { b.x = W - b.r; b.vx = -Math.abs(b.vx); } if (b.y < b.r + 56) { b.y = b.r + 56; b.vy = Math.abs(b.vy); }
      const py = H - 52;
      if (b.vy > 0 && b.y + b.r >= py && b.y + b.r <= py + 16 && Math.abs(b.x - S.px) < S.pw / 2 + b.r) { const k = (b.x - S.px) / (S.pw / 2), sp = Math.hypot(b.vx, b.vy) * 1.015, a = (-90 + k * 62) * Math.PI / 180; b.vx = Math.cos(a) * sp; b.vy = Math.sin(a) * sp; b.y = py - b.r; Kit.sound.flap(); }
      for (const br of bricks) {
        if (br.hp <= 0) continue;
        if (b.x + b.r > br.x && b.x - b.r < br.x + br.w && b.y + b.r > br.y && b.y - b.r < br.y + br.h) {
          const ox = Math.min(b.x + b.r - br.x, br.x + br.w - (b.x - b.r)), oy = Math.min(b.y + b.r - br.y, br.y + br.h - (b.y - b.r));
          if (ox < oy) b.vx = -b.vx; else b.vy = -b.vy; br.hp--; S.score += 10; Kit.sound.pop(S.score / 10 % 8); if (br.hp <= 0) { pop(br); shake = Math.min(1, shake + 0.2); } break;
        }
      }
    }
    balls = balls.filter(b => b.y < H + 20);
    if (S.mode === "play" && !balls.length) { S.lives--; Kit.sound.bad(); if (S.lives <= 0) end(false); else serve(); }
    if (S.mode === "play" && bricks.every(b => b.hp <= 0)) end(true);
    for (const p of parts) { p.life -= dt; p.vy += 520 * dt; p.x += p.vx * dt; p.y += p.vy * dt; } parts = parts.filter(p => p.life > 0); shake = Math.max(0, shake - dt * 3);
    scoreEl.textContent = S.score; livesEl.textContent = "Lives " + S.lives;
  }
  function end(win) {
    S.mode = "over"; save.best = Math.max(save.best, S.score); if (win) save.level = Math.max(save.level, S.level + 1); store.set(save); win ? Kit.sound.win() : Kit.sound.lose();
    Kit.modal({ title: win ? "Level cleared!" : "Out of lives", text: "Score " + S.score + ". Best " + save.best + ".", buttons: win ? [{ label: "Next level", id: "next", onClick: () => { S.mode = "ready"; loadLevel(S.level + 1); } }, { label: "Replay", ghost: true, onClick: () => reset(S.level) }] : [{ label: "Try again", id: "again", onClick: () => reset(S.level) }] });
  }
  function draw() {
    ctx.clearRect(0, 0, W, H); const sx = (Math.random() - 0.5) * shake * 8, sy = (Math.random() - 0.5) * shake * 8; ctx.save(); ctx.translate(sx, sy);
    for (const b of bricks) { if (b.hp <= 0) continue; ctx.fillStyle = b.c; rr(b.x, b.y, b.w, b.h, 6); ctx.fill(); ctx.fillStyle = "rgba(255,255,255,.28)"; rr(b.x + 3, b.y + 3, b.w - 6, 5, 3); ctx.fill(); if (b.hp > 1) { ctx.strokeStyle = T.ink; ctx.lineWidth = 2.5; rr(b.x, b.y, b.w, b.h, 6); ctx.stroke(); } }
    ctx.fillStyle = T.ink; rr(S.px - S.pw / 2, H - 52, S.pw, 14, 7); ctx.fill(); ctx.fillStyle = T.accent; rr(S.px - S.pw / 2 + 4, H - 50, S.pw - 8, 5, 3); ctx.fill();
    for (const b of balls) { ctx.fillStyle = T.ink; ctx.beginPath(); ctx.arc(b.x, b.y, b.r, 0, 6.283); ctx.fill(); ctx.fillStyle = "#fff"; ctx.beginPath(); ctx.arc(b.x - 2.5, b.y - 2.5, 2.4, 0, 6.283); ctx.fill(); }
    for (const p of parts) { ctx.globalAlpha = Math.max(0, p.life * 2); ctx.fillStyle = p.c; ctx.fillRect(p.x - 3, p.y - 3, 6, 6); } ctx.globalAlpha = 1; ctx.restore();
  }
  function rr(x, y, w, h, r) { ctx.beginPath(); ctx.moveTo(x + r, y); ctx.arcTo(x + w, y, x + w, y + h, r); ctx.arcTo(x + w, y + h, x, y + h, r); ctx.arcTo(x, y + h, x, y, r); ctx.arcTo(x, y, x + w, y, r); ctx.closePath(); }
  function move(e) { const r = cv.getBoundingClientRect(); S.px = Math.max(S.pw / 2, Math.min(W - S.pw / 2, e.clientX - r.left)); }
  cv.addEventListener("pointerdown", e => { move(e); begin(); }); cv.addEventListener("pointermove", move);
  window.addEventListener("keydown", e => { if (e.key === "ArrowLeft") S.px = Math.max(S.pw / 2, S.px - 40); if (e.key === "ArrowRight") S.px = Math.min(W - S.pw / 2, S.px + 40); if (e.key === " ") begin(); });
  gear.addEventListener("click", () => Kit.settings({ onSound: Kit.setSound, onReset: () => { save.best = 0; save.level = 0; store.set(save); reset(0); } }));
  window.addEventListener("resize", () => { resize(); });
  resize(); reset(save.level % LEVELS.length); Kit.loop(dt => { step(dt); draw(); });
  Kit.hooks({ state: () => ({ mode: S.mode, score: S.score, lives: S.lives, level: S.level, bricks: bricks.filter(b => b.hp > 0).length, balls: balls.length, stuck: balls.length ? balls[0].stuck : false }),
    act: (n) => { if (n === "clear") bricks.forEach(b => b.hp = 0); if (n === "drop") balls = []; } });
})();
