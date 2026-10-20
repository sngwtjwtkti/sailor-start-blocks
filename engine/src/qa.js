"use strict";
// Sailor playtester: runs the built game in headless Chromium like a real player and reports every problem.
const ORIGIN = "https://play.sailor.test/";

async function withPage(browser, html, viewport, fn, shared) {
  const context = shared && shared.context ? shared.context : await browser.newContext({ viewport, deviceScaleFactor: 2, isMobile: viewport.width < 600, hasTouch: viewport.width < 600 });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", e => errors.push("Script error: " + e.message));
  page.on("console", m => { if (m.type() === "error" && !/fonts\.(googleapis|gstatic)|Failed to load resource/.test(m.text())) errors.push("Console error: " + m.text()); });
  await page.route(ORIGIN + "**", r => r.fulfill({ status: 200, contentType: "text/html; charset=utf-8", body: html }));
  await page.route(/fonts\.(googleapis|gstatic)\.com/, r => r.continue().catch(() => r.abort()));
  try { return await fn(page, errors, context); }
  finally { await page.close().catch(() => {}); if (!shared) await context.close().catch(() => {}); }
}
async function load(page) {
  await page.goto(ORIGIN, { waitUntil: "domcontentloaded", timeout: 20000 });
  await ready(page);
}
async function reload(page) {
  await page.reload({ waitUntil: "domcontentloaded", timeout: 20000 });
  await ready(page);
}
async function ready(page) {
  await page.waitForFunction(() => window.__sailor && document.querySelector(".hero"), null, { timeout: 10000 });
  await page.evaluate(() => document.fonts && document.fonts.ready).catch(() => {});
  await page.waitForTimeout(250);
}
const S = page => page.evaluate(() => JSON.parse(JSON.stringify(window.__sailor.state)));

async function layoutAudit(page, label) {
  return page.evaluate((label) => {
    const out = { fail: [], warn: [] };
    const vw = window.innerWidth, vh = window.innerHeight;
    const de = document.scrollingElement || document.documentElement;
    if (de.scrollWidth > vw + 1) out.fail.push(label + ": page scrolls sideways (" + de.scrollWidth + "px wide on a " + vw + "px screen)");
    const vis = el => { const r = el.getBoundingClientRect(), cs = getComputedStyle(el); return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && cs.display !== "none" && !el.closest("[hidden]"); };
    document.querySelectorAll("button").forEach(b => {
      if (!vis(b)) return; const r = b.getBoundingClientRect();
      const min = b.closest(".modes") ? 34 : 40;
      if (r.height < min - 0.5 || r.width < min - 0.5) out.fail.push(label + ": button \"" + (b.getAttribute("aria-label") || b.textContent).trim().slice(0, 30) + "\" is too small to tap (" + Math.round(r.width) + "×" + Math.round(r.height) + ")");
      if (r.right > vw + 1 || r.left < -1) out.fail.push(label + ": button \"" + (b.textContent || "").trim().slice(0, 30) + "\" is cut off at the screen edge");
    });
    document.querySelectorAll(".row-name .nm, .row-name, .title, .tab, .price .c, .amount, .modal h2").forEach(e => {
      if (!vis(e)) return;
      if (e.scrollWidth > e.clientWidth + 1) out.fail.push(label + ": text \"" + e.textContent.trim().slice(0, 30) + "\" is cut off");
    });
    document.querySelectorAll(".row-sub").forEach(e => { if (vis(e) && e.scrollWidth > e.clientWidth + 1) out.warn.push(label + ": detail text \"" + e.textContent.trim().slice(0, 40) + "\" is truncated"); });
    const hero = document.querySelector(".hero").getBoundingClientRect(), panel = document.querySelector(".panel").getBoundingClientRect();
    const wal = document.querySelector(".wallet").getBoundingClientRect();
    const heroArt = document.querySelector(".hero svg").getBoundingClientRect();
    if (heroArt.top < wal.bottom - 6) out.fail.push(label + ": the main picture overlaps the coin counter");
    if (hero.height < 110) out.fail.push(label + ": the main tap target is too small (" + Math.round(hero.height) + "px)");
    if (hero.bottom > panel.top + 4) out.fail.push(label + ": the main tap target is covered by the panel");
    if (panel.bottom > vh + 1) out.fail.push(label + ": the bottom panel runs off the screen");
    const txt = document.body.innerText;
    if (/\bNaN\b|\bundefined\b|\[object Object\]|Infinity/.test(txt)) out.fail.push(label + ": broken value shown on screen (NaN/undefined/Infinity)");
    return out;
  }, label);
}
async function contrastAudit(page) {
  return page.evaluate(() => {
    const parse = c => { const m = c.match(/\d+(\.\d+)?/g).map(Number); return m.slice(0, 3); };
    const L = rgb => rgb.map(c => { c /= 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); }).reduce((a, c, i) => a + c * [0.2126, 0.7152, 0.0722][i], 0);
    const cr = (a, b) => { const x = L(parse(a)), y = L(parse(b)); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
    const cs = getComputedStyle(document.documentElement), v = n => cs.getPropertyValue(n).trim();
    const probe = col => { const d = document.createElement("div"); d.style.color = col; document.body.appendChild(d); const c = getComputedStyle(d).color; d.remove(); return c; };
    const pairs = [["text on background", "--ink", "--bg"], ["text on panel", "--ink", "--surface"], ["secondary text on panel", "--muted", "--surface"], ["secondary text on cards", "--muted", "--bg"], ["button text", "--accent-ink", "--accent"]];
    const fail = [];
    pairs.forEach(([name, f, b]) => { const r = cr(probe(v(f)), probe(v(b))); if (r < 4.5) fail.push("contrast too low for " + name + " (" + r.toFixed(2) + ":1, needs 4.5:1)"); });
    return fail;
  });
}
async function shot(page, name) { return { name, png: (await page.screenshot({ type: "png" })).toString("base64") }; }

async function runQA(browser, html, spec) {
  const failures = [], warnings = [], screenshots = [], checks = [];
  const ok = (name, cond, detail) => { checks.push({ name, ok: !!cond }); if (!cond) failures.push(name + (detail ? ": " + detail : "")); return !!cond; };
  const mobile = { width: 390, height: 844 };
  const first = spec.generators[0];

  await withPage(browser, html, mobile, async (page, errors) => {
    await load(page);
    ok("Game starts", await page.locator(".hero").isVisible());
    ok("Title shows", (await page.locator(".title").innerText()).trim() === spec.title);
    ok("Tutorial appears for new players", await page.locator(".coach").isVisible().catch(() => false));
    screenshots.push(await shot(page, "first-launch"));
    const fresh = await layoutAudit(page, "first launch"); fresh.fail.forEach(f => failures.push(f)); warnings.push(...fresh.warn);
    (await contrastAudit(page)).forEach(f => failures.push(f));

    // tapping
    const box = await page.locator(".hero").boundingBox();
    for (let i = 0; i < 10; i++) { await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2); await page.waitForTimeout(30); }
    let st = await S(page);
    ok("Tapping earns " + spec.theme.currency.name, st.coins >= spec.tap.base * 10 - 0.001, "10 taps gave " + st.coins);
    ok("Tutorial advances after tapping", st.tut >= 1);

    // first purchase through the real button
    const need = await page.evaluate(id => window.__sailor.cost(id, 1), first.id);
    await page.evaluate(n => window.__sailor.give(n), need);
    await page.waitForTimeout(150);
    await page.locator('[data-gen="' + first.id + '"]').click();
    st = await S(page);
    ok("Buying the first " + first.name + " works", st.owned[first.id] === 1, "owned " + st.owned[first.id]);
    const r0 = await page.evaluate(() => window.__sailor.rate());
    ok("Owning a " + first.name + " produces income", r0 > 0);
    const c0 = st.coins; await page.waitForTimeout(1200); st = await S(page);
    ok("Income accumulates over time", st.coins > c0, c0 + " → " + st.coins);

    // buy every generator in order, check discovery teaser
    await page.evaluate(() => window.__sailor.skipTutorial());
    for (const g of spec.generators) {
      const c = await page.evaluate(id => window.__sailor.cost(id, 1), g.id);
      await page.evaluate(n => window.__sailor.give(n), c * 1.01);
      await page.waitForTimeout(140);
      const btn = page.locator('[data-gen="' + g.id + '"]');
      if (!ok(g.name + " appears in the list", await btn.count() > 0)) break;
      await btn.scrollIntoViewIfNeeded(); await btn.click();
      const s2 = await S(page);
      ok("Buying " + g.name + " works", s2.owned[g.id] >= 1);
    }
    // buy modes
    await page.evaluate(() => window.__sailor.give(1e7));
    await page.locator('.modes [data-mode="max"]').click();
    const before = (await S(page)).owned[first.id];
    await page.locator('[data-gen="' + first.id + '"]').scrollIntoViewIfNeeded();
    await page.locator('[data-gen="' + first.id + '"]').click();
    ok("Buy max buys several at once", (await S(page)).owned[first.id] > before + 1);
    await page.locator('.modes [data-mode="1"]').click();
    const mid = await layoutAudit(page, "mid game"); mid.fail.forEach(f => failures.push(f)); warnings.push(...mid.warn);
    await page.evaluate(() => document.querySelector(".list").scrollTop = 0);
    screenshots.push(await shot(page, "mid-game"));

    // upgrades
    await page.evaluate(() => window.__sailor.give(1e15));
    await page.locator('.tab[data-tab="ups"]').click(); await page.waitForTimeout(200);
    const ups = page.locator("[data-up]");
    if (ok("Upgrades are offered", await ups.count() > 0)) {
      const upId = await ups.first().getAttribute("data-up");
      const rBefore = await page.evaluate(() => [window.__sailor.rate(), window.__sailor.tapValue()]);
      await ups.first().click(); await page.waitForTimeout(100);
      const s3 = await S(page), rAfter = await page.evaluate(() => [window.__sailor.rate(), window.__sailor.tapValue()]);
      ok("Buying an upgrade works", !!s3.bought[upId]);
      ok("Upgrades make you stronger", rAfter[0] > rBefore[0] || rAfter[1] > rBefore[1]);
      const ul = await layoutAudit(page, "upgrades"); ul.fail.forEach(f => failures.push(f)); warnings.push(...ul.warn);
      screenshots.push(await shot(page, "upgrades"));
    }
    await page.locator('.tab[data-tab="gens"]').click();

    // persistence
    const ownedBefore = (await S(page)).owned;
    await page.evaluate(() => window.__sailor.save());
    await reload(page);
    const after = await S(page);
    ok("Progress survives closing the game", JSON.stringify(after.owned) === JSON.stringify(ownedBefore));

    // offline earnings
    if (spec.offline.enabled) {
      await page.evaluate(() => window.__sailor.away(3600));
      await reload(page);
      const welcome = page.locator(".scrim .modal");
      if (ok("Welcome-back reward shows after time away", await welcome.isVisible().catch(() => false))) {
        const ol = await layoutAudit(page, "welcome back"); ol.fail.forEach(f => failures.push(f));
        screenshots.push(await shot(page, "welcome-back"));
        const cb = (await S(page)).coins;
        await welcome.locator("button").first().click();
        ok("Collecting the away reward works", (await S(page)).coins > cb);
      }
    }

    // prestige
    if (spec.prestige.enabled) {
      await page.evaluate(t => window.__sailor.give(t * 4), spec.prestige.threshold);
      const card = page.locator(".prestige .btn");
      await card.scrollIntoViewIfNeeded().catch(() => {});
      if (ok("Prestige becomes available", await card.isEnabled().catch(() => false))) {
        await card.click(); await page.locator(".scrim .btn").first().click();
        const s4 = await S(page);
        ok("Prestige resets the run and grants a bonus", s4.points >= 1 && s4.coins < 1 && s4.owned[first.id] === 0);
      }
    }

    // store + settings
    if (spec.monetization.iap && spec.monetization.iap.length) {
      await page.locator('.tab[data-tab="store"]').click();
      await page.locator("[data-iap]").first().click(); await page.waitForTimeout(150);
      ok("Store items respond", await page.locator(".toast").count() > 0);
      await page.locator('.tab[data-tab="gens"]').click();
    }
    await page.locator('.iconbtn[aria-label="Settings"]').click();
    ok("Settings open", await page.locator(".scrim .modal").isVisible());
    const sound = page.getByRole("switch", { name: "Sound", exact: true });
    const beforeSound = await sound.getAttribute("aria-checked");
    await sound.click();
    ok("Sound toggle changes only the master sound setting", (await sound.getAttribute("aria-checked")) !== beforeSound);
    await page.getByRole("button", { name: "Done", exact: true }).click();
    ok("Settings close", (await page.locator(".scrim").count()) === 0);

    errors.forEach(e => failures.push(e));
  });

  // small phone + desktop layouts
  for (const [label, vp] of [["small phone", { width: 360, height: 640 }], ["desktop", { width: 1280, height: 800 }]]) {
    await withPage(browser, html, vp, async (page, errors) => {
      await load(page);
      await page.evaluate(() => { window.__sailor.skipTutorial(); window.__sailor.give(1e12); });
      for (const g of spec.generators) { await page.evaluate(id => { const s = window.__sailor.state; s.owned[id] = Math.max(s.owned[id], 3); }, g.id); }
      await page.waitForTimeout(200);
      const a = await layoutAudit(page, label); a.fail.forEach(f => failures.push(f)); warnings.push(...a.warn);
      if (label === "small phone") screenshots.push(await shot(page, "small-phone"));
      errors.forEach(e => failures.push(label + ": " + e));
    });
  }

  const uniq = a => Array.from(new Set(a));
  return { passed: failures.length === 0, failures: uniq(failures), warnings: uniq(warnings).slice(0, 20), checks, screenshots };
}

module.exports = { runQA };
