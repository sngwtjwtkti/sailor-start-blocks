"use strict";
const C = require("./qa-common.js");
async function runQA(browser, html, spec) {
  const R = C.recorder(), { ok } = R, g = spec.game, hasAd = spec.monetization.rewardedAd && spec.monetization.rewardedAd.enabled;
  await C.withPage(browser, html, { width: 390, height: 844 }, async (page, errors) => {
    await C.load(page, ".menu .btn");
    ok("Menu shows the title", (await page.locator(".mtitle").innerText()) === spec.title);
    ok("Menu has a Play button", await page.locator('.menu [data-id="play"]').isVisible());
    ok("Menu has Skins", await page.locator('.menu [data-id="skins"]').isVisible());
    await R.audit(page, "menu"); (await C.contrastAudit(page)).forEach(f => R.failures.push(f));
    const colors = await page.evaluate(() => window.__sailor.pixels()); ok("Scene is drawn (not a blank canvas)", colors >= 5, colors + " colors");
    R.screenshots.push(await C.shot(page, "menu"));

    await page.click('.menu [data-id="play"]'); await page.waitForTimeout(100);
    ok("Ready screen shows the tap hint", (await page.locator(".hint").innerText()) === g.messages.tapHint);
    ok("Menu hides when playing", !(await page.locator(".menu").isVisible()));
    await R.audit(page, "ready");
    R.screenshots.push(await C.shot(page, "ready"));
    // a real tap starts the run
    const rect = await page.evaluate(() => window.__sailor.canvasRect());
    await page.mouse.click(rect.x + rect.w / 2, rect.y + rect.h / 2); await page.waitForTimeout(80);
    ok("Tapping the screen starts the run", (await page.evaluate(() => window.__sailor.state)) === "run");
    ok("The hint disappears once running", !(await page.locator(".hint").isVisible()));
    await page.evaluate(() => window.__sailor.pause(true));
    // the bot plays 45 seconds
    const r1 = await page.evaluate(() => window.__sailor.advance(45, true));
    ok("A skilled player can run a long way", r1.alive && r1.score >= 12, JSON.stringify(r1));
    ok("Score shows on screen", (await page.locator(".hscore").innerText()) === String(r1.score));
    await R.audit(page, "mid-run"); R.screenshots.push(await C.shot(page, "mid-run"));
    const draw = await page.evaluate(() => window.__sailor.pixels()); ok("The running scene is drawn", draw >= 6, draw + " colors");
    // not touching anything must end the run
    await page.evaluate(() => { window.__sailor.pause(true); });
    let died = false;
    for (let k = 0; k < 4 && !died; k++) { const r = await page.evaluate(() => window.__sailor.advance(25, false)); died = !r.alive; }
    ok("Doing nothing ends the run", died);
    await page.waitForSelector(".modal", { timeout: 3000 });
    ok("Game over shows the score", /^\d+$/.test((await page.locator(".modal .big").innerText()).trim()));
    ok("Game over offers Play again", (await page.locator('.modal [data-id="play"]').count()) === 1);
    await R.audit(page, "game over"); R.screenshots.push(await C.shot(page, "game-over"));
    const best1 = await page.evaluate(() => window.__sailor.S.best);
    if (hasAd) {
      const reviveBtn = page.locator('.modal [data-id="revive"]');
      if (await reviveBtn.count()) { await reviveBtn.click(); await page.waitForTimeout(120); ok("Revive button responds in preview", (await page.locator(".toast").count()) > 0 && (await page.locator(".modal").count()) === 1); }
    }
    ok("Best score is recorded", best1 >= 1, String(best1));
    // skins + coins
    await page.evaluate(() => { window.__sailor.S.coins = 500; });
    await page.click('.modal [data-id="skins"]'); await page.waitForSelector(".skin");
    ok("Skins screen lists every skin", (await page.locator(".skin").count()) === g.skins.length);
    await R.audit(page, "skins");
    R.screenshots.push(await C.shot(page, "skins"));
    const second = g.skins[1];
    await page.click('.skin[data-skin="' + second.id + '"]'); await page.waitForSelector(".skin.eq");
    ok("Buying and equipping a skin works", (await page.evaluate(() => window.__sailor.S.skin)) === second.id && (await page.evaluate(() => window.__sailor.S.owned[window.__sailor.S.skin])) === 1);
    ok("Buying a skin spends the coins", (await page.evaluate(() => window.__sailor.S.coins)) === 500 - second.cost);
    await page.evaluate(() => { window.__sailor.S.coins = 0; });
    const last = g.skins[g.skins.length - 1];
    if (last.cost > 0) { await page.click('.skin[data-skin="' + last.id + '"]'); await page.waitForTimeout(100); ok("Can't buy a skin without enough coins", !(await page.evaluate(id => !!window.__sailor.S.owned[id], last.id))); }
    await page.click('.modal [data-id="done"]'); await page.waitForSelector('.modal [data-id="play"]');
    ok("Closing skins returns to game over", true);
    await page.click('.modal [data-id="play"]'); await page.waitForTimeout(100);
    ok("Play again restarts", (await page.evaluate(() => window.__sailor.state)) === "ready");
    // keyboard
    await page.keyboard.press("Space"); await page.waitForTimeout(60);
    ok("Space bar starts the run", (await page.evaluate(() => window.__sailor.state)) === "run");
    await page.evaluate(() => window.__sailor.pause(true));
    // persistence
    await C.reload(page, ".menu .btn");
    ok("Best score survives closing the game", (await page.evaluate(() => window.__sailor.S.best)) === best1 && /Best/.test(await page.locator(".mbest").innerText()));
    ok("Chosen skin survives closing the game", (await page.evaluate(() => window.__sailor.S.skin)) === second.id);
    // store + settings
    if (spec.monetization.iap.length) {
      await page.click('.menu [data-id="store"]'); await page.waitForSelector(".storerow"); await R.audit(page, "store");
      await page.click(".storerow"); await page.waitForTimeout(150); ok("Store items respond", (await page.locator(".toast").count()) > 0); await page.click(".modal .btn");
    }
    await page.click('.hud [aria-label="Settings"]'); ok("Settings open", await page.locator(".modal").isVisible());
    const sound = page.getByRole("switch", { name: "Sound", exact: true }), beforeSound = await sound.getAttribute("aria-checked");
    await sound.click(); ok("Master sound toggles", (await sound.getAttribute("aria-checked")) !== beforeSound);
    await page.getByRole("button", { name: "Done", exact: true }).click(); ok("Settings close", (await page.locator(".scrim").count()) === 0);
    errors.forEach(e => R.failures.push(e));
  });
  for (const [label, vp] of [["small phone", { width: 360, height: 640 }], ["large phone", { width: 430, height: 932 }], ["desktop", { width: 1280, height: 800 }], ["landscape phone", { width: 740, height: 360 }]]) {
    await C.withPage(browser, html, vp, async (page, errors) => {
      await C.load(page, ".menu .btn");
      const fit = await page.evaluate(() => { const c = document.querySelector("canvas").getBoundingClientRect(), s = document.querySelector(".stage").getBoundingClientRect(); return c.width > 100 && c.left >= s.left - 1 && c.right <= s.right + 1 && c.top >= s.top - 1 && c.bottom <= s.bottom + 1; });
      ok(label + ": the game area fits the screen", fit);
      const card = await page.evaluate(() => { const m = document.querySelector(".mcard").getBoundingClientRect(); return m.top >= -1 && m.bottom <= innerHeight + 1; });
      ok(label + ": the menu fits the screen", card);
      await R.audit(page, label + " menu");
      await page.click('.menu [data-id="play"]'); await page.waitForTimeout(80); await R.audit(page, label + " ready");
      if (label === "small phone") R.screenshots.push(await C.shot(page, "small-phone"));
      errors.forEach(e => R.failures.push(label + ": " + e));
    });
  }
  return R.finish();
}
module.exports = { runQA };
