'use strict';
// Real-engine test-play: the GameProject is compiled to Godot, exported headless, and played in Chromium on a phone
// screen exactly as players get it. Exports are cached by project hash so publishing reuses the tested export.
const crypto = require('crypto');
const fs = require('fs'); const os = require('os'); const path = require('path');
const { compileGodot } = require('./project/compile-godot');
const { exportWeb, writeProject, godotVersion, GODOT_MIME } = require('./godot');

const ORIGIN = 'https://godot.sailor.test/';
const BOOT_MS = Number(process.env.SAILOR_GODOT_BOOT_MS || 90000);
const cache = new Map(); // project hash -> export dir
const hashOf = (p) => crypto.createHash('sha256').update(JSON.stringify(p)).digest('hex').slice(0, 24);

class GodotUnavailableError extends Error { constructor(m) { super(m); this.code = 'PROVIDER'; this.userFacing = true; } }

/** Compile + export once per project; returns { ok, dir, error }. */
async function exportProject(project, { exporter = exportWeb } = {}) {
  const h = hashOf(project); const hit = cache.get(h);
  if (hit && fs.existsSync(path.join(hit, 'index.pck'))) return { ok: true, dir: hit, hash: h };
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'gq-'));
  let out;
  try { out = compileGodot(project); } catch (e) { return { ok: false, error: 'Godot compile failed: ' + (e.errors || [e.message]).join('; ') }; }
  writeProject(path.join(tmp, 'p'), out.files);
  const r = await exporter(path.join(tmp, 'p'), path.join(tmp, 'out'));
  if (!r.ok) return { ok: false, error: 'Godot export failed: ' + (r.error || '') + ' ' + String(r.log || '').slice(-600) };
  cache.set(h, path.join(tmp, 'out')); if (cache.size > 20) { const [k, d] = cache.entries().next().value; cache.delete(k); fs.rmSync(path.dirname(d), { recursive: true, force: true }); }
  return { ok: true, dir: path.join(tmp, 'out'), hash: h, missing: out.missing || [] };
}

const GD_ERR = /(SCRIPT ERROR|USER ERROR|^ERROR:|Parse Error|Invalid call|Nonexistent function|Attempt to call)/;

/** Plays the real Godot export. Returns QA-shaped results: { passed, failures, warnings, screenshots, checks }. */
async function godotQA(browser, project, { exporter, say = () => {}, check = godotVersion } = {}) {
  if (!exporter) { const v = await check().catch(() => null); if (!v || v.ok === false) throw new GodotUnavailableError('The Godot engine is not available on this worker'); }
  say('Packaging the game on the real Godot engine');
  const ex = await exportProject(project, { exporter });
  if (!ex.ok) return { passed: false, failures: [ex.error], warnings: [], screenshots: [], checks: [{ name: 'godot export', ok: false }] };
  const failures = [], warnings = [], screenshots = [], checks = [];
  const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, hasTouch: true, isMobile: true });
  try {
    const page = await ctx.newPage(); const errs = [];
    page.on('pageerror', (e) => errs.push('Uncaught error: ' + e.message));
    page.on('console', (m) => { const t = m.text(); if (GD_ERR.test(t) || m.type() === 'error' && !/Failed to load resource|favicon/i.test(t)) errs.push(t.slice(0, 240)); });
    await page.route(ORIGIN + '**', (r) => {
      const rel = decodeURIComponent(new URL(r.request().url()).pathname.slice(1)) || 'index.html';
      const f = path.join(ex.dir, rel);
      if (!path.resolve(f).startsWith(path.resolve(ex.dir)) || !fs.existsSync(f)) return r.fulfill({ status: 404, body: '' });
      return r.fulfill({ status: 200, contentType: GODOT_MIME[path.extname(f)] || 'application/octet-stream', body: fs.readFileSync(f) });
    });
    say('Starting the Godot game on a phone screen');
    await page.goto(ORIGIN + 'index.html', { waitUntil: 'commit', timeout: 30000 });
    const booted = await page.waitForFunction(() => { const c = document.querySelector('canvas'); const s = document.getElementById('status'); return c && c.width > 0 && (!s || getComputedStyle(s).display === 'none' || s.style.visibility === 'hidden'); }, null, { timeout: BOOT_MS }).then(() => true, () => false);
    checks.push({ name: 'Godot game boots', ok: booted });
    if (!booted) failures.push('The Godot game did not finish starting within ' + Math.round(BOOT_MS / 1000) + 's.');
    else {
      await page.evaluate(() => new Promise((res) => { let n = 0; const f = () => (++n >= 60 ? res() : requestAnimationFrame(f)); requestAnimationFrame(f); }));
      const shot = async (name) => { const b = await page.screenshot({ type: 'png' }).catch(() => null); if (b && b.length > 1000) screenshots.push({ name, png: b.toString('base64') }); };
      await shot('first-launch');
      say('Test-playing the Godot game: moving the hero and tapping');
      const t = page.touchscreen;
      await t.tap(195, 500).catch(() => {});
      await page.mouse.move(80, 720); await page.mouse.down(); await page.mouse.move(80, 640, { steps: 12 }); await page.mouse.move(130, 660, { steps: 12 }); await page.mouse.up();
      await t.tap(320, 740).catch(() => {});
      await page.evaluate(() => new Promise((res) => { let n = 0; const f = () => (++n >= 90 ? res() : requestAnimationFrame(f)); requestAnimationFrame(f); }));
      await shot('in-play');
      await shot('end-of-playtest');
      const fps = await page.evaluate(() => new Promise((res) => { let n = 0; const t0 = performance.now(); const f = () => (++n >= 30 ? res(30000 / (performance.now() - t0)) : requestAnimationFrame(f)); requestAnimationFrame(f); }));
      checks.push({ name: 'Godot frames', ok: fps > 5 }); if (fps < 15) warnings.push('Godot runs at ' + Math.round(fps) + ' fps on the test phone.');
      if (!screenshots.length) failures.push('The Godot game shows nothing on screen.');
    }
    const uniq = [...new Set(errs)].slice(0, 8);
    if (uniq.length) { failures.push(...uniq.map((e) => 'Godot runtime error: ' + e)); checks.push({ name: 'no Godot errors', ok: false }); }
    if (ex.missing && ex.missing.length) warnings.push('Assets missing in Godot (using kit fallbacks): ' + ex.missing.slice(0, 6).join(', '));
  } finally { await ctx.close().catch(() => {}); }
  return { passed: !failures.length, failures, warnings, screenshots, checks, engine: 'godot-4' };
}

module.exports = { godotQA, exportProject, GodotUnavailableError, hashOf };
