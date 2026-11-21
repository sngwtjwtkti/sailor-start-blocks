"use strict";
const { playtestLine } = require("./narrate.js");
// Open QA: plays an arbitrary game like a person would (taps, swipes, keys), runs the playtest script its author wrote,
// and reports everything a developer would want to know: errors, freezes, blank screens, layout, performance.
const vm = require("vm");
const ORIGIN = "https://play.sailor.test/";
const FONT = /fonts\.(googleapis|gstatic)\.com/;
const MAX_STEPS = 80, MAX_WAIT = 3000, TOTAL_MS = 120000, STEP_MS = 20000;
const isStopped = () => require("../claude.js").isStopped();

async function openPage(browser, html, viewport, mobile) {
  const ctx = await browser.newContext({ viewport, deviceScaleFactor: 1, hasTouch: mobile, isMobile: mobile });
  await ctx.addInitScript('window.__SAILOR_SEED__=424242;');
  const page = await ctx.newPage(), log = { errors: [], csp: [], failed: [], dialogs: [] };
  page.on("pageerror", e => log.errors.push("Uncaught error: " + e.message));
  page.on("console", m => { const t = m.text(); if (m.type() !== "error") return; if (/Content Security Policy/i.test(t)) log.csp.push(t.slice(0, 160)); else if (!/Failed to load resource/.test(t)) log.errors.push("console.error: " + t.slice(0, 200)); });
  page.on("requestfailed", r => { if (!FONT.test(r.url()) && !/^data:|^blob:/.test(r.url())) log.failed.push(r.url().slice(0, 80)); });
  page.on("dialog", d => { log.dialogs.push(d.message().slice(0, 60)); d.dismiss().catch(() => {}); });
  await page.route(ORIGIN + "**", r => r.fulfill({ status: 200, contentType: "text/html; charset=utf-8", body: html }));
  await page.route(/fonts\.(googleapis|gstatic)\.com/, r => r.abort());
  return { ctx, page, log };
}
const withTimeout = (p, ms, msg) => { let t; return Promise.race([p, new Promise((_, rej) => { t = setTimeout(() => rej(new Error(msg)), ms); })]).finally(() => clearTimeout(t)); };

// Pixel statistics of a screenshot: is there actually something drawn?
async function shotStats(browser, buf) {
  const ctx = await browser.newContext(), page = await ctx.newPage();
  try {
    await page.setContent("<body></body>");
    return await page.evaluate(async b64 => {
      const im = new Image(); await new Promise((res, rej) => { im.onload = res; im.onerror = rej; im.src = "data:image/png;base64," + b64; });
      const c = document.createElement("canvas"); c.width = im.width; c.height = im.height; const x = c.getContext("2d"); x.drawImage(im, 0, 0); const d = x.getImageData(0, 0, c.width, c.height).data, seen = {}; let n = 0, best = 0;
      for (let i = 0; i < d.length; i += 16) { const k = (d[i] >> 4) * 256 + (d[i + 1] >> 4) * 16 + (d[i + 2] >> 4); seen[k] = (seen[k] || 0) + 1; n++; if (seen[k] > best) best = seen[k]; }
      return { colors: Object.keys(seen).length, dominant: best / n };
    }, buf.toString("base64"));
  } finally { await withTimeout(ctx.close(), 10000, "close").catch(() => {}); }
}

async function layoutAudit(page, label) {
  return page.evaluate(label => {
    const out = [], vw = innerWidth, de = document.scrollingElement || document.documentElement;
    if (de.scrollWidth > vw + 2) out.push(label + ": the page scrolls sideways (" + de.scrollWidth + "px wide on a " + vw + "px screen)");
    document.querySelectorAll("button,[role=button],a[href],input,select").forEach(b => {
      const r = b.getBoundingClientRect(), cs = getComputedStyle(b); if (r.width < 1 || r.height < 1 || cs.visibility === "hidden" || cs.display === "none" || b.closest("[hidden]")) return;
      if ((r.width < 38 || r.height < 38) && !b.classList.contains("sr-only")) out.push(label + ": button \"" + ((b.getAttribute("aria-label") || b.textContent || b.className).trim().slice(0, 28)) + "\" is only " + Math.round(r.width) + "x" + Math.round(r.height) + "px, too small to tap (minimum 40x40)");
      if (r.right > vw + 2 || r.left < -2) out.push(label + ": button \"" + ((b.getAttribute("aria-label") || b.textContent || "").trim().slice(0, 28)) + "\" is cut off at the screen edge");
    });
    const txt = document.body.innerText || ""; if (/\bNaN\b|\bundefined\b|\[object Object\]|\bInfinity\b/.test(txt)) out.push(label + ": broken value shown on screen (NaN, undefined, Infinity or [object Object])");
    return out;
  }, label);
}

function checkPlaytest(steps) {
  const errs = [];
  if (!Array.isArray(steps) || !steps.length) return ["the playtest is missing. Include a playtest array (steps with do: wait, tap, swipe, key, click, act, shot or assert)"];
  const asserts = steps.filter(s => s.do === "assert"), inputs = steps.filter(s => ["tap", "swipe", "key", "hold", "click"].includes(s.do));
  if (asserts.length < 3) errs.push("the playtest needs at least 3 assert steps that check real game state (score, level, mode, lives, positions...)");
  if (!inputs.length) errs.push("the playtest needs at least one input step (tap, swipe, key, hold or click)");
  steps.forEach((s, i) => {
    if (!["wait", "tap", "swipe", "key", "hold", "click", "act", "shot", "assert"].includes(s.do)) errs.push("step " + (i + 1) + ": unknown step type '" + s.do + "'");
    if (s.do === "assert") { try { new vm.Script("(" + s.expr + ")"); } catch (e) { errs.push("step " + (i + 1) + ": the assert expression has a syntax error (" + e.message + "): " + String(s.expr).slice(0, 80)); } }
    if (s.do === "tap" && (s.x == null || s.y == null)) errs.push("step " + (i + 1) + ": tap needs x and y (fractions of the screen, 0 to 1)");
    if (s.do === "swipe" && [s.x, s.y, s.x2, s.y2].some(v => v == null)) errs.push("step " + (i + 1) + ": swipe needs x, y, x2, y2");
    if ((s.do === "key" || s.do === "hold") && !s.key) errs.push("step " + (i + 1) + ": " + s.do + " needs a key");
    if (s.do === "click" && !s.text) errs.push("step " + (i + 1) + ": click needs the visible text of a button");
  });
  return errs;
}

async function runPlaytest(page, steps, vp, shots, failures, checks, say = () => {}) {
  const t0 = Date.now(); const px = (v, size) => v <= 1 ? v * size : v;
  const snap = async () => withTimeout(page.evaluate("(window.__sailor&&window.__sailor.state)?JSON.stringify(window.__sailor.state()):'(no state)'"), 4000, "frozen").catch(() => "(unreadable)");
  for (let i = 0; i < steps.length; i++) {
    const s = steps[i], tag = "playtest step " + (i + 1) + (s.msg ? " (" + s.msg + ")" : "");
    say(playtestLine(i, steps.length, s, "on a 390×844 phone"));
    if (isStopped()) return true;
    if (Date.now() - t0 > TOTAL_MS) { failures.push("the playtest ran out of time at step " + (i + 1) + ". Use shorter waits"); return true; }
    // A busy or frozen page never answers Playwright, so every step gets a hard limit instead of hanging the build forever.
    const r = await withTimeout(runStep(page, s, i, tag, vp, px, shots, failures, checks, snap), STEP_MS, "STEP_FROZEN").catch(e => e);
    if (r instanceof Error && r.message === "STEP_FROZEN") { failures.push(tag + ": the game stopped responding for " + STEP_MS / 1000 + " seconds during this step (an endless loop, or far too much work in one frame?). The rest of the playtest was skipped"); checks.push({ name: tag, ok: false }); return false; }
  }
  return true;
}

async function runStep(page, s, i, tag, vp, px, shots, failures, checks, snap) {
  {
    try {
      if (s.do === "wait") await page.waitForTimeout(Math.min(Math.max(s.ms || 300, 0), MAX_WAIT));
      else if (s.do === "tap") await page.mouse.click(px(s.x, vp.width), px(s.y, vp.height));
      else if (s.do === "swipe") { const x1 = px(s.x, vp.width), y1 = px(s.y, vp.height), x2 = px(s.x2, vp.width), y2 = px(s.y2, vp.height); await page.mouse.move(x1, y1); await page.mouse.down(); for (let k = 1; k <= 8; k++) { await page.mouse.move(x1 + (x2 - x1) * k / 8, y1 + (y2 - y1) * k / 8); await page.waitForTimeout(Math.max(8, (s.ms || 160) / 8)); } await page.mouse.up(); }
      else if (s.do === "key") await page.keyboard.press(s.key);
      else if (s.do === "hold") { await page.keyboard.down(s.key); await page.waitForTimeout(Math.min(s.ms || 400, MAX_WAIT)); await page.keyboard.up(s.key); }
      else if (s.do === "click") { const loc = page.locator("button, [role=button], a").filter({ hasText: s.text }).filter({ visible: true }).first(); if (!(await loc.count())) { failures.push(tag + ": there is no visible button with the text '" + s.text + "'. State: " + await snap()); checks.push({ name: tag, ok: false }); return; } await loc.click({ timeout: 2500 }); }
      else if (s.do === "act") await page.evaluate("window.__sailor&&window.__sailor.act&&window.__sailor.act(" + JSON.stringify(s.name || "") + "," + JSON.stringify(s.arg == null ? null : s.arg) + ")");
      else if (s.do === "shot") { if (shots.length < 8) { const buf = await page.screenshot({ type: "png", timeout: 8000, animations: "disabled" }).catch(() => null); if (buf && buf.length > 100) shots.push({ name: String(s.name || "step-" + (i + 1)).replace(/[^\w-]+/g, "-").slice(0, 30), png: buf.toString("base64") }); } }
      else if (s.do === "assert") {
        const within = Math.min(Math.max(s.within || 1500, 100), 8000), until = Date.now() + within; let res = false, last = "";
        const expr = "(() => { const state = (window.__sailor && window.__sailor.state) ? window.__sailor.state() : {}; const q = s => document.querySelector(s), qa = s => Array.from(document.querySelectorAll(s)); try { return !!(" + s.expr + "); } catch (e) { return 'ERR:' + e.message; } })()";
        for (;;) { res = await page.evaluate(expr); if (res === true || (typeof res === "string")) break; if (Date.now() > until) break; await page.waitForTimeout(80); }
        const ok = res === true; checks.push({ name: tag + ": " + String(s.expr).slice(0, 60), ok });
        if (!ok) failures.push(tag + " failed: expected " + s.expr + (typeof res === "string" ? " but it threw " + res : "") + ". Game state was " + await snap());
        return;
      }
      checks.push({ name: tag, ok: true });
    } catch (e) { failures.push(tag + " could not run: " + e.message.split("\n")[0]); checks.push({ name: tag, ok: false }); }
  }
}

async function runOpenQA(browser, html, spec, say = () => {}) {
  const failures = [], warnings = [], checks = [], screenshots = []; let perf = null, finalState = null;
  const ok = (name, cond, detail) => { checks.push({ name, ok: !!cond }); if (!cond) failures.push(name + (detail ? ": " + detail : "")); return !!cond; };
  const steps = (spec.game && spec.game.playtest) || [], planErrs = checkPlaytest(steps);
  planErrs.forEach(e => failures.push(e)); checks.push({ name: "playtest is well formed", ok: !planErrs.length });
  const mobile = { width: 390, height: 844 };
  say("Launching the game in Chrome on a 390×844 phone screen");
  const { ctx, page, log } = await openPage(browser, html, mobile, true);
  try {
    // Big inlined 3D games can take a while to parse on a shared worker: commit first, then allow a generous load window.
    try { await withTimeout(page.goto(ORIGIN, { waitUntil: "commit", timeout: 30000 }), 32000, "the page did not start loading"); await page.waitForLoadState("domcontentloaded", { timeout: 60000 }); } catch (e) { failures.push("the game failed to load: " + e.message.split("\n")[0]); }
    await page.waitForTimeout(1000);
    const alive = await withTimeout(page.evaluate("1+1"), 6000, "frozen").then(() => true, () => false);
    if (!ok("the game does not freeze", alive, "the page stopped responding at startup (an endless loop?). Check every while/for loop has a way to finish")) { return { passed: false, failures, warnings, checks, screenshots, perf, finalState }; }
    const first = await page.screenshot({ type: "png" }); screenshots.push({ name: "first-launch", png: first.toString("base64") });
    const st = await shotStats(browser, first);
    ok("the first screen is not blank", st.colors >= 8 && st.dominant < 0.992, "only " + st.colors + " distinct colors and " + Math.round(st.dominant * 100) + "% of the screen is one color. Is anything drawn? Check the canvas size, draw calls and colors");
    ok("exposes game state to the playtest", await page.evaluate("!!(window.__sailor&&typeof window.__sailor.state==='function')"), "call Kit.hooks({ state: () => ({...}), act: (name) => {...} }) so the playtest can read the score, level, mode and so on");
    const lay = await layoutAudit(page, "on a phone"); lay.forEach(m => failures.push(m)); checks.push({ name: "phone layout", ok: !lay.length });
    say("Measuring the frame rate on the test phone");
    // performance: count animation frames for 2 seconds
    perf = await page.evaluate("new Promise(r=>{let n=0;const t0=performance.now();function f(){n++;if(performance.now()-t0<1200)requestAnimationFrame(f);else r({fps:Math.round(n/((performance.now()-t0)/1000))})}requestAnimationFrame(f)})").catch(() => ({ fps: 0 }));
    const st0 = await page.evaluate("(window.__sailor&&window.__sailor.state)?window.__sailor.state():null").catch(() => null); if (st0 && typeof st0.fps === "number" && st0.fps) perf.gameFps = st0.fps; if (st0 && st0.tris) perf.tris = st0.tris; if (st0 && st0.draws) perf.draws = st0.draws;
    if (perf.fps < 4) failures.push("performance: only " + perf.fps + " frames per second even on a test machine. Reduce work per frame (fewer objects, cached geometry, no per-frame allocations)");
    else if (perf.fps < 16) warnings.push("performance: " + perf.fps + " frames per second on the test machine (software rendering), phones will be faster, but keep an eye on per-frame cost");
    checks.push({ name: "runs at a playable frame rate", ok: perf.fps >= 4 });
    const responsive = await runPlaytest(page, steps, mobile, screenshots, failures, checks, say);
    if (responsive === false) return { passed: false, failures, warnings, checks, screenshots, perf, finalState };
    say("Checking the layout, console errors and offline safety after playing");
    finalState = await page.evaluate("(window.__sailor&&window.__sailor.state)?window.__sailor.state():null").catch(() => null);
    if (screenshots.length < 3) screenshots.push({ name: "end-of-playtest", png: (await page.screenshot({ type: "png" })).toString("base64") });
    const lay2 = await layoutAudit(page, "after playing"); lay2.forEach(m => { if (!failures.includes(m)) failures.push(m); });
    ok("no browser dialogs", !log.dialogs.length, "the game used a browser dialog (" + log.dialogs[0] + "). Use Kit.modal or Kit.toast");
    ok("nothing is loaded from outside the game", !log.csp.length && !log.failed.length, (log.csp[0] || "") + (log.failed[0] ? " failed to load: " + log.failed[0] : "") + ". Games must be fully self-contained: draw with canvas, SVG, CSS or Sailor3D");
    const errs = Array.from(new Set(log.errors)); ok("no errors while playing", !errs.length, errs.slice(0, 3).join(" | "));
  } catch (e) { failures.push("the playtest crashed: " + e.message.split("\n")[0]); }
  finally { await withTimeout(ctx.close(), 10000, "close").catch(() => {}); }
  // other screens: a small phone and a desktop window
  for (const [label, vp, mob] of [["on a small phone", { width: 360, height: 640 }, true], ["on a desktop window", { width: 1280, height: 800 }, false]]) {
    say("Opening it " + label + " (" + vp.width + "×" + vp.height + ") to check nothing is cut off");
    const o = await openPage(browser, html, vp, mob);
    try {
      await o.page.goto(ORIGIN, { waitUntil: "commit", timeout: 30000 }); await o.page.waitForLoadState("domcontentloaded", { timeout: 60000 }); await o.page.waitForTimeout(700);
      const alive = await withTimeout(o.page.evaluate("1+1"), 5000, "frozen").then(() => true, () => false);
      if (alive) { (await layoutAudit(o.page, label)).forEach(m => { if (!failures.includes(m)) failures.push(m); }); if (mob && vp.width === 360 && screenshots.length < 9) screenshots.push({ name: "small-phone", png: (await o.page.screenshot({ type: "png" })).toString("base64") }); }
      o.log.errors.forEach(m => { if (!failures.some(f => f.includes(m.slice(0, 40)))) failures.push(label + ": " + m); });
    } catch (e) { failures.push("the game could not load " + label + ": " + e.message.split("\n")[0]); } finally { await o.ctx.close().catch(() => {}); }
  }
  const uniq = Array.from(new Set(failures));
  return { passed: uniq.length === 0, failures: uniq, warnings: Array.from(new Set(warnings)), checks, screenshots: screenshots.map(s => ({ name: s.name, png: s.png })), perf, finalState };
}
module.exports = { runOpenQA, checkPlaytest, ORIGIN };
