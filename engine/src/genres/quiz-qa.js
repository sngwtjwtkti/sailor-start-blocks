"use strict";
const C = require("./qa-common.js");
async function runQA(browser, html, spec) {
  const R = C.recorder(), { ok } = R, g = spec.game, N = g.roundSize;
  const lens = g.questions.map((q, i) => ({ i, q: q.q.length, o: q.options.reduce((a, b) => a + b.length, 0), mo: Math.max(...q.options.map(x => x.length)) }));
  const longestQ = lens.reduce((a, b) => b.q > a.q ? b : a).i, longestO = lens.reduce((a, b) => b.o > a.o ? b : a).i, widest = lens.reduce((a, b) => b.mo > a.mo ? b : a).i;
  const hasAd = spec.monetization.rewardedAd && spec.monetization.rewardedAd.enabled;
  const playRound = async (page, mode) => { // mode: 'right' | 'wrong'
    for (let k = 0; k < N; k++) {
      await page.waitForSelector(".opt");
      const cur = await page.evaluate(() => window.__sailor.current());
      const pos = mode === "right" ? cur.correctPos : (cur.correctPos + 1) % 4;
      await page.click('.opt[data-pos="' + pos + '"]'); await page.waitForSelector('[data-id="next"]');
      if (k === 0) { ok("Answer feedback marks the " + (mode === "right" ? "correct" : "wrong") + " choice", (await page.locator(mode === "right" ? ".opt.right" : ".opt.wrong").count()) === 1); if (mode === "wrong") ok("A wrong answer also reveals the right one", (await page.locator(".opt.right").count()) === 1); }
      await page.click('[data-id="next"]');
    }
  };
  await C.withPage(browser, html, { width: 390, height: 844 }, async (page, errors) => {
    await C.load(page, '[data-id="play"]');
    ok("Home shows the topic", (await page.locator(".qtopic").innerText()) === g.topic);
    await R.audit(page, "home"); (await C.contrastAudit(page)).forEach(f => R.failures.push(f));
    R.screenshots.push(await C.shot(page, "home"));
    await page.click('[data-id="play"]'); await page.waitForSelector(".opt");
    ok("A round shows four answers", (await page.locator(".opt").count()) === 4);
    ok("Progress starts at 1", (await page.locator(".pn").innerText()) === "1");
    await R.audit(page, "question"); R.screenshots.push(await C.shot(page, "question"));
    // correct answers appear in several positions across the bank
    const positions = await page.evaluate(n => { const s = new Set(); for (let i = 0; i < n; i++) { window.__sailor.render(i); s.add(window.__sailor.current().correctPos); } return [...s].length; }, g.questions.length);
    ok("Correct answers land in different positions", positions >= 3, positions + " distinct");
    // long content fits
    for (const [label, idx] of [["longest question", longestQ], ["longest answers", longestO], ["widest answer", widest]]) {
      await page.evaluate(i => window.__sailor.render(i), idx); await R.audit(page, label);
      const cur = await page.evaluate(() => window.__sailor.current());
      await page.click('.opt[data-pos="' + ((cur.correctPos + 1) % 4) + '"]'); await page.waitForSelector('[data-id="next"]'); await R.audit(page, label + " answered");
      const inView = await page.evaluate(() => { const b = document.querySelector('[data-id="next"]').getBoundingClientRect(); return b.bottom <= innerHeight + 1 && b.top >= 0; });
      ok("Next button is visible for the " + label, inView);
      if (label === "longest question") R.screenshots.push(await C.shot(page, "answered-wrong"));
    }
    // 50/50
    await page.evaluate(() => window.__sailor.S.lifelines = 3); await page.evaluate(() => window.__sailor.render(1));
    await page.click('[data-id="fifty"]');
    const left = await page.evaluate(() => [...document.querySelectorAll(".opt:not(.gone)")].length); ok("50/50 leaves exactly two answers", left === 2, String(left));
    const cur2 = await page.evaluate(() => window.__sailor.current());
    ok("50/50 never removes the right answer", await page.locator('.opt[data-pos="' + cur2.correctPos + '"]:not(.gone)').count() === 1);
    ok("50/50 uses up a lifeline", (await page.evaluate(() => window.__sailor.S.lifelines)) === 2);
    // timeout counts as wrong
    await page.evaluate(() => window.__sailor.render(2)); await page.evaluate(s => window.__sailor.tick(s + 1), g.secondsPerQuestion);
    ok("Running out of time marks the question wrong", (await page.locator('[data-id="next"]').count()) === 1 && /Time/.test(await page.locator(".qfact b").innerText()));
    // perfect round
    await page.evaluate(() => window.__sailor.play());
    await playRound(page, "right");
    await page.waitForSelector(".rank");
    const sc = parseInt(await page.locator(".rscore b").innerText(), 10);
    ok("A perfect round scores at least 100 per question", sc >= N * 100, String(sc));
    ok("Perfect round earns the top rank", (await page.locator(".rank").innerText()) === g.ranks[g.ranks.length - 1].title);
    ok("Results show N of N correct", (await page.locator(".rsub").innerText()) === N + " of " + N + " correct");
    await R.audit(page, "results"); R.screenshots.push(await C.shot(page, "results"));
    const best = await page.evaluate(() => window.__sailor.S.best); ok("Best score is recorded", best === sc);
    // all-wrong round
    await page.click('[data-id="again"]'); await playRound(page, "wrong"); await page.waitForSelector(".rank");
    ok("A round with no right answers scores zero", (await page.locator(".rscore b").innerText()) === "0");
    ok("It earns the lowest rank", (await page.locator(".rank").innerText()) === g.ranks[0].title);
    ok("A worse round does not lower the best score", (await page.evaluate(() => window.__sailor.S.best)) === best);
    // no repeats inside a round
    await page.click('[data-id="again"]'); const ids = await page.evaluate(() => window.__sailor.P.ids); ok("A round never repeats a question", new Set(ids).size === ids.length);
    // quitting asks first
    await page.click('[aria-label="Quit round"]'); ok("Quitting asks for confirmation", await page.locator(".modal").isVisible());
    await page.click('.modal [data-id="leave"]'); await page.waitForSelector('[data-id="play"]');
    // persistence
    await C.reload(page, '[data-id="play"]');
    ok("Best score survives closing the game", (await page.evaluate(() => window.__sailor.S.best)) === best && (await page.locator(".qstats b").first().innerText()) === String(best));
    if (spec.monetization.iap.length) { await page.click('.top [aria-label="Store"]'); await page.waitForSelector(".storerow"); await page.click(".storerow"); await page.waitForTimeout(150); ok("Store items respond", (await page.locator(".toast").count()) > 0); await page.click(".modal .btn"); }
    await page.click('.top [aria-label="Settings"]'); ok("Settings open", await page.locator(".modal").isVisible());
    const sound = page.getByRole("switch", { name: "Sound", exact: true }), beforeSound = await sound.getAttribute("aria-checked");
    await sound.click(); ok("Master sound toggles", (await sound.getAttribute("aria-checked")) !== beforeSound);
    await page.getByRole("button", { name: "Done", exact: true }).click(); ok("Settings close", (await page.locator(".scrim").count()) === 0);
    errors.forEach(e => R.failures.push(e));
  });
  for (const [label, vp] of [["small phone", { width: 360, height: 640 }], ["large phone", { width: 430, height: 932 }], ["desktop", { width: 1280, height: 800 }]]) {
    await C.withPage(browser, html, vp, async (page, errors) => {
      await C.load(page, '[data-id="play"]'); await R.audit(page, label + " home");
      await page.click('[data-id="play"]'); await page.waitForSelector(".opt");
      for (const idx of [longestQ, longestO, widest]) {
        await page.evaluate(i => window.__sailor.render(i), idx); await R.audit(page, label);
        const fits = await page.evaluate(() => { const o = [...document.querySelectorAll(".opt")].pop().getBoundingClientRect(), f = document.querySelector(".qfoot").getBoundingClientRect(); return o.bottom <= innerHeight + 1 && f.bottom <= innerHeight + 24; });
        ok(label + ": all answers fit on screen without scrolling", fits);
      }
      if (label === "small phone") R.screenshots.push(await C.shot(page, "small-phone"));
      errors.forEach(e => R.failures.push(label + ": " + e));
    });
  }
  return R.finish();
}
module.exports = { runQA };
