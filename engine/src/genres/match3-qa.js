"use strict";
const C = require("./qa-common.js");

async function runQA(browser, html, spec) {
  const R = C.recorder(), { ok } = R, g = spec.game;
  const N = g.cols * g.rows;
  await C.withPage(browser, html, { width: 390, height: 844 }, async (page, errors) => {
    await C.load(page, ".lvgrid");
    ok("Level map shows every level", (await page.locator(".lv").count()) === g.levels.length);
    ok("Only level 1 is open at first", (await page.locator(".lv:not([disabled])").count()) === 1);
    await R.audit(page, "level map");
    (await C.contrastAudit(page)).forEach(f => R.failures.push(f));
    R.screenshots.push(await C.shot(page, "level-map"));

    await page.click('[data-lv="0"]'); await page.waitForSelector(".board .tile");
    ok("Board has every tile", (await page.locator(".tile").count()) === N);
    ok("Tutorial tip shows on level 1", await page.locator(".tip").isVisible());
    const dom0 = await page.evaluate(() => window.__sailor.domCheck()); ok("Board on screen matches the rules", dom0.length === 0, dom0.slice(0, 2).join("; "));
    const noRuns = await page.evaluate(() => window.__sailor.P.b.findRuns().length === 0 && window.__sailor.P.b.moves().length > 0);
    ok("Fresh board has no matches and at least one move", noRuns);
    await R.audit(page, "level 1");
    const tileMin = await page.evaluate(() => Math.min(...[...document.querySelectorAll(".tile")].map(t => t.getBoundingClientRect().width)));
    ok("Tiles are big enough to tap", tileMin >= 38, Math.round(tileMin) + "px");
    R.screenshots.push(await C.shot(page, "level-1"));

    // a real swipe
    const mv = await page.evaluate(() => window.__sailor.bestMove());
    const geo = () => page.evaluate(() => { const b = document.querySelector(".board").getBoundingClientRect(); return { x: b.x, y: b.y, cell: window.__sailor.P.cell }; });
    const center = async i => { const q = await geo(); return { x: q.x + (i % g.cols + 0.5) * q.cell, y: q.y + (Math.floor(i / g.cols) + 0.5) * q.cell }; };
    const m0 = await page.evaluate(() => window.__sailor.P.moves);
    let a = await center(mv.a), b = await center(mv.b);
    await page.mouse.move(a.x, a.y); await page.mouse.down(); await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2, { steps: 4 }); await page.mouse.move(b.x, b.y, { steps: 4 }); await page.mouse.up();
    await page.waitForFunction(() => !window.__sailor.P.busy); 
    const afterSwipe = await page.evaluate(() => ({ moves: window.__sailor.P.moves, score: window.__sailor.P.score }));
    ok("Swiping two tiles plays a move", afterSwipe.moves === m0 - 1 && afterSwipe.score > 0, JSON.stringify(afterSwipe));
    ok("Tip hides after the first move", !(await page.locator(".tip").isVisible()));
    // a real tap-tap move
    const mv2 = await page.evaluate(() => window.__sailor.bestMove());
    a = await center(mv2.a); b = await center(mv2.b);
    await page.mouse.click(a.x, a.y); await page.mouse.click(b.x, b.y);
    await page.waitForFunction(() => !window.__sailor.P.busy);
    ok("Tapping two neighbors plays a move", (await page.evaluate(() => window.__sailor.P.moves)) === m0 - 2);
    // an illegal move bounces and costs nothing
    const bad = await page.evaluate(() => { const b = window.__sailor.P.b; for (let i = 0; i < b.cells.length - 1; i++) if ((i + 1) % b.cols && !b.isValidSwap(i, i + 1)) return { a: i, b: i + 1 }; return null; });
    if (bad) { const mBefore = await page.evaluate(() => window.__sailor.P.moves); const r = await page.evaluate(([x, y]) => window.__sailor.move(x, y), [bad.a, bad.b]); ok("Illegal swaps are refused and cost nothing", r === false && (await page.evaluate(() => window.__sailor.P.moves)) === mBefore); }

    // the bot plays 25 moves; after every cascade the screen must match the rules
    let consistent = true, why = "";
    for (let i = 0; i < 25; i++) {
      const state = await page.evaluate(() => ({ ended: window.__sailor.P.ended, moves: window.__sailor.P.moves }));
      if (state.ended || state.moves < 4) break;
      const m = await page.evaluate(() => window.__sailor.bestMove()); if (!m) { consistent = false; why = "no move available"; break; }
      await page.evaluate(([x, y]) => window.__sailor.move(x, y), [m.a, m.b]);
      const bad = await page.evaluate(() => window.__sailor.domCheck());
      if (bad.length) { consistent = false; why = "after move " + i + ": " + bad.slice(0, 2).join("; "); break; }
      const st = await page.evaluate(() => window.__sailor.P.b.findRuns().length === 0 && window.__sailor.P.b.moves().length > 0);
      if (!st) { consistent = false; why = "board left in a bad state after move " + i; break; }
    }
    ok("Screen stays in sync with the rules through cascades", consistent, why);
    R.screenshots.push(await C.shot(page, "mid-level"));

    // win flow
    await page.evaluate(() => { window.__sailor.startLevel(0); });
    await page.waitForSelector(".board .tile");
    await page.evaluate(() => window.__sailor.setGoal({ type: "score", target: 10 }));
    const wm = await page.evaluate(() => window.__sailor.bestMove());
    await page.evaluate(([x, y]) => window.__sailor.move(x, y), [wm.a, wm.b]);
    await page.waitForSelector(".modal");
    ok("Winning shows the win message", (await page.locator(".modal h2").innerText()) === g.messages.win);
    const stars = await page.locator(".modal .star.on").count(); ok("Win awards 1 to 3 stars", stars >= 1 && stars <= 3, String(stars));
    await R.audit(page, "win screen"); R.screenshots.push(await C.shot(page, "level-won"));
    ok("Win offers next level", (await page.locator('.modal [data-id="next"]').count()) === 1);
    await page.click('.modal [data-id="next"]'); await page.waitForSelector(".board .tile");
    ok("Next level starts level 2", (await page.locator(".top .title").innerText()) === "Level 2");

    // lose flow
    await page.evaluate(() => { window.__sailor.setMoves(1); window.__sailor.setGoal({ type: "score", target: 99999 }); });
    const lm = await page.evaluate(() => window.__sailor.bestMove());
    await page.evaluate(([x, y]) => window.__sailor.move(x, y), [lm.a, lm.b]);
    await page.waitForSelector(".modal");
    ok("Running out of moves shows the lose message", (await page.locator(".modal h2").innerText()) === g.messages.lose);
    ok("Lose offers retry", (await page.locator('.modal [data-id="retry"]').count()) === 1);
    if (spec.monetization.rewardedAd && spec.monetization.rewardedAd.enabled) {
      ok("Lose offers a rewarded-ad continue", (await page.locator('.modal [data-id="ad"]').count()) === 1);
      await page.click('.modal [data-id="ad"]'); await page.waitForTimeout(150);
      ok("Ad button responds in preview", (await page.locator(".toast").count()) > 0 && (await page.locator(".modal").count()) === 1);
    }
    await R.audit(page, "lose screen"); R.screenshots.push(await C.shot(page, "level-lost"));
    // bonus moves from the bank
    await page.evaluate(() => { window.__sailor.S.bank = 12; });
    await page.evaluate(() => { window.__sailor.startLevel(1); window.__sailor.setMoves(1); window.__sailor.setGoal({ type: "score", target: 99999 }); });
    const lm2 = await page.evaluate(() => window.__sailor.bestMove());
    await page.evaluate(([x, y]) => window.__sailor.move(x, y), [lm2.a, lm2.b]); await page.waitForSelector(".modal");
    if (ok("Bonus moves are offered when the player owns some", (await page.locator('.modal [data-id="bonus"]').count()) === 1)) {
      await page.click('.modal [data-id="bonus"]');
      ok("Using bonus moves continues the level", (await page.evaluate(() => window.__sailor.P.moves)) === 5 && (await page.evaluate(() => window.__sailor.S.bank)) === 7);
    }
    await page.click('.top [aria-label="Back to levels"]'); await page.waitForSelector(".lvgrid");
    ok("Beating level 1 opens level 2", (await page.locator(".lv:not([disabled])").count()) === 2);

    // persistence
    await C.reload(page, ".lvgrid");
    ok("Progress survives closing the game", (await page.locator(".lv:not([disabled])").count()) === 2 && (await page.locator(".lv .star.on").count()) >= 1);
    // store + settings
    if (spec.monetization.iap.length) {
      await page.click('.top [aria-label="Store"]'); await page.waitForSelector(".storerow");
      await R.audit(page, "store");
      await page.click(".storerow"); await page.waitForTimeout(150);
      ok("Store items respond", (await page.locator(".toast").count()) > 0);
      await page.click(".modal .btn");
    }
    await page.click('.top [aria-label="Settings"]'); ok("Settings open", await page.locator(".modal").isVisible());
    const sound = page.getByRole("switch", { name: "Sound", exact: true }), beforeSound = await sound.getAttribute("aria-checked");
    await sound.click(); ok("Master sound toggles", (await sound.getAttribute("aria-checked")) !== beforeSound);
    await page.getByRole("button", { name: "Done", exact: true }).click(); ok("Settings close", (await page.locator(".scrim").count()) === 0);
    errors.forEach(e => R.failures.push(e));
  });

  for (const [label, vp] of [["small phone", { width: 360, height: 640 }], ["large phone", { width: 430, height: 932 }], ["desktop", { width: 1280, height: 800 }]]) {
    await C.withPage(browser, html, vp, async (page, errors) => {
      await C.load(page, ".lvgrid"); await R.audit(page, label + " map");
      await page.click('[data-lv="0"]'); await page.waitForSelector(".board .tile");
      await R.audit(page, label);
      const fit = await page.evaluate(() => { const b = document.querySelector(".board").getBoundingClientRect(), w = document.querySelector(".boardwrap").getBoundingClientRect(); return b.left >= w.left - 1 && b.right <= w.right + 1 && b.top >= w.top - 1 && b.bottom <= w.bottom + 1; });
      ok(label + ": board fits its area", fit);
      const tm = await page.evaluate(() => Math.min(...[...document.querySelectorAll(".tile")].map(t => t.getBoundingClientRect().width)));
      ok(label + ": tiles stay tappable", tm >= 36, Math.round(tm) + "px");
      if (label === "small phone") R.screenshots.push(await C.shot(page, "small-phone"));
      errors.forEach(e => R.failures.push(label + ": " + e));
    });
  }
  return R.finish();
}
module.exports = { runQA };
