"use strict";
// Helpers shared by every genre's automatic playtester.
const ORIGIN = "https://play.sailor.test/";
async function withPage(browser, html, viewport, fn) {
  const context = await browser.newContext({ viewport, deviceScaleFactor: 2, isMobile: viewport.width < 600, hasTouch: viewport.width < 600 });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", e => errors.push("Script error: " + e.message));
  page.on("console", m => { if (m.type() === "error" && !/fonts\.(googleapis|gstatic)|Failed to load resource/.test(m.text())) errors.push("Console error: " + m.text()); });
  await page.route(ORIGIN + "**", r => r.fulfill({ status: 200, contentType: "text/html; charset=utf-8", body: html }));
  await page.route(/fonts\.(googleapis|gstatic)\.com/, r => r.continue().catch(() => r.abort()));
  try { return await fn(page, errors); } finally { await context.close().catch(() => {}); }
}
async function ready(page, sel) {
  await page.waitForFunction(s => window.__sailor && document.querySelector(s), sel, { timeout: 10000 });
  await page.evaluate(() => document.fonts && document.fonts.ready).catch(() => {});
  await page.waitForTimeout(200);
}
async function load(page, sel) { await page.goto(ORIGIN, { waitUntil: "domcontentloaded", timeout: 20000 }); await ready(page, sel); }
async function reload(page, sel) { await page.reload({ waitUntil: "domcontentloaded", timeout: 20000 }); await ready(page, sel); }
async function shot(page, name) { return { name, png: (await page.screenshot({ type: "png" })).toString("base64") }; }

async function baseAudit(page, label) {
  return page.evaluate(label => {
    const out = { fail: [], warn: [] };
    const vw = window.innerWidth, vh = window.innerHeight;
    const de = document.scrollingElement || document.documentElement;
    if (de.scrollWidth > vw + 1) out.fail.push(label + ": page scrolls sideways (" + de.scrollWidth + "px wide on a " + vw + "px screen)");
    const vis = e => { const r = e.getBoundingClientRect(), cs = getComputedStyle(e); return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && cs.display !== "none" && !e.closest("[hidden]"); };
    document.querySelectorAll("button").forEach(b => {
      if (!vis(b)) return; const r = b.getBoundingClientRect();
      const min = b.hasAttribute("data-small") ? 30 : 40;
      const name = (b.getAttribute("aria-label") || b.textContent || "").trim().slice(0, 30);
      if (r.height < min - 0.5 || r.width < min - 0.5) out.fail.push(label + ": button \"" + name + "\" is too small to tap (" + Math.round(r.width) + "×" + Math.round(r.height) + ")");
      if (r.right > vw + 1 || r.left < -1) out.fail.push(label + ": button \"" + name + "\" is cut off at the screen edge");
    });
    document.querySelectorAll("[data-fit]").forEach(e => {
      if (!vis(e)) return;
      const t = (e.textContent || "").trim().slice(0, 36);
      if (e.scrollWidth > e.clientWidth + 1) out.fail.push(label + ": text \"" + t + "\" is cut off sideways");
      if (e.scrollHeight > e.clientHeight + 1) out.fail.push(label + ": text \"" + t + "\" is cut off at the bottom");
      const r = e.getBoundingClientRect();
      if (r.right > vw + 1 || r.left < -1 || r.bottom > vh + 1) out.fail.push(label + ": \"" + t + "\" runs off the screen");
    });
    document.querySelectorAll("[data-inview]").forEach(e => {
      if (!vis(e)) return; const r = e.getBoundingClientRect();
      if (r.left < -1 || r.right > vw + 1 || r.top < -1 || r.bottom > vh + 1) out.fail.push(label + ": " + (e.getAttribute("data-inview") || "an important element") + " does not fit on screen");
    });
    const txt = document.body.innerText;
    if (/\bNaN\b|\bundefined\b|\[object Object\]|Infinity/.test(txt)) out.fail.push(label + ": broken value shown on screen (NaN/undefined/Infinity)");
    return out;
  }, label);
}
async function contrastAudit(page) {
  return page.evaluate(() => {
    const parse = c => c.match(/\d+(\.\d+)?/g).map(Number).slice(0, 3);
    const L = rgb => rgb.map(c => { c /= 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); }).reduce((a, c, i) => a + c * [0.2126, 0.7152, 0.0722][i], 0);
    const cr = (a, b) => { const x = L(parse(a)), y = L(parse(b)); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
    const cs = getComputedStyle(document.documentElement), v = n => cs.getPropertyValue(n).trim();
    const probe = col => { const d = document.createElement("div"); d.style.color = col; document.body.appendChild(d); const c = getComputedStyle(d).color; d.remove(); return c; };
    const pairs = [["text on background", "--ink", "--bg"], ["text on panels", "--ink", "--surface"], ["secondary text on panels", "--muted", "--surface"], ["secondary text on background", "--muted", "--bg"], ["button text", "--accent-ink", "--accent"]];
    const fail = [];
    pairs.forEach(([n, f, b]) => { const r = cr(probe(v(f)), probe(v(b))); if (r < 4.5) fail.push("contrast too low for " + n + " (" + r.toFixed(2) + ":1, needs 4.5:1)"); });
    return fail;
  });
}
function recorder() {
  const failures = [], warnings = [], screenshots = [], checks = [];
  const ok = (name, cond, detail) => { checks.push({ name, ok: !!cond }); if (!cond) failures.push(name + (detail ? ": " + detail : "")); return !!cond; };
  const audit = async (page, label) => { const a = await baseAudit(page, label); failures.push(...a.fail); warnings.push(...a.warn); };
  const finish = () => { const u = a => Array.from(new Set(a)); return { passed: failures.length === 0, failures: u(failures), warnings: u(warnings).slice(0, 20), checks, screenshots }; };
  return { failures, warnings, screenshots, checks, ok, audit, finish };
}
module.exports = { ORIGIN, withPage, ready, load, reload, shot, baseAudit, contrastAudit, recorder };
