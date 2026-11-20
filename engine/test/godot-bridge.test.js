'use strict';
// Phase 4 bridge: bridge.js links SailorShop/SailorAds to Godot's queue, and the Godot runtime reacts
// (owned items, reward/fail events, pause during ads, tap/swipe gestures). Real-engine part needs GODOT_BIN.
const assert = require('assert/strict');
const fs = require('fs'); const os = require('os'); const path = require('path'); const vm = require('vm');
const { spawnSync } = require('child_process');
const { compileGodot } = require('../src/project/compile-godot');
const { godotVersion, writeProject, GODOT_BIN } = require('../src/godot');
const { validateGameProject } = require('../src/project/schema');

const BRIDGE = fs.readFileSync(path.join(__dirname, '..', 'library', 'godot', 'runtime', 'bridge.js'), 'utf8');
function page({ shop, ads } = {}) {
  const listeners = {}; const body = { kids: [], appendChild(n) { this.kids.push(n); } };
  const el = () => { const n = { style: {}, kids: [], setAttribute() {}, appendChild(c) { this.kids.push(c); }, remove() { body.kids = body.kids.filter((k) => k !== n); } }; return n; };
  const win = { navigator: {}, setInterval: () => 0, clearInterval() {}, Promise,
    document: { hidden: false, body, createElement: el, getElementById: () => null, addEventListener(t, f) { listeners[t] = f; } } };
  if (shop) win.SailorShop = shop; if (ads) win.SailorAds = ads;
  win.window = win; vm.runInNewContext(BRIDGE, win);
  return { win, Q: win.__sailorQ, listeners, body };
}
const flush = () => new Promise((r) => setTimeout(r, 5));
const tests = [];
const t = (name, fn) => tests.push([name, fn]);

t('schema accepts interstitial and failEvent, rejects bad ones', () => {
  const base = (d) => ({ version: 1, id: 'x', title: 'X', engine: 'godot-4', platforms: ['web'], scenes: [{ id: 'a', entities: [], rules: [{ when: 'start', do: d }] }] });
  assert.equal(validateGameProject(base([{ action: 'interstitial', event: 'next' }, { action: 'rewardAd', event: 'life', failEvent: 'nolife' }])).ok, true);
  assert.equal(validateGameProject(base([{ action: 'rewardAd', event: 'life', failEvent: '' }])).ok, false);
  assert.equal(validateGameProject(base([{ action: 'interstitial', event: 5 }])).ok, false);
});
t('owned items restore without re-firing and purchases fire shop.<id>.owned once', async () => {
  let own = { skin: 1 }, cb;
  const shop = { items: [{ id: 'gems', name: 'Gems', priceUsd: 1.99, kind: 'repeat' }], has: (i) => (own[i] || 0) > 0,
    onChange(f) { cb = f; }, restore: () => Promise.resolve(own), buy: (i) => { own = { ...own, [i]: (own[i] || 0) + 1 }; cb(own); return Promise.resolve(own); } };
  const { win, Q } = page({ shop }); await flush();
  assert.ok(Q.includes('shop:ready')); assert.ok(Q.includes('own:skin:1'));
  Q.length = 0; await win.SailorGodot.buy('gems'); await flush();
  assert.equal(Q.filter((m) => m === 'ev:shop.gems.owned').length, 1);
  assert.ok(Q.includes('own:gems:1'));
});
t('cancelled purchase fires shop.<id>.cancel; no shop fires shop.unavailable', async () => {
  const { win, Q } = page({ shop: { items: [], buy: () => Promise.reject(new Error('Cancelled')) } });
  await win.SailorGodot.buy('gems').catch(() => {}); assert.ok(Q.includes('ev:shop.gems.cancel'));
  const p2 = page(); await p2.win.SailorGodot.buy('gems').catch(() => {}); assert.ok(p2.Q.includes('ev:shop.unavailable'));
});
t('rewarded ad pauses, resumes and fires reward or fail event', async () => {
  let ok = true; const { win, Q } = page({ ads: { reward: () => Promise.resolve(ok), interstitial: () => Promise.resolve(false) } });
  win.SailorGodot.reward('life', 'nolife'); await flush();
  assert.deepEqual([...Q].filter((m) => m !== 'shop:ready'), ['pause', 'resume', 'ev:life']);
  Q.length = 0; ok = false; win.SailorGodot.reward('life', 'nolife'); await flush();
  assert.ok(Q.includes('ev:nolife') && !Q.includes('ev:life'));
  Q.length = 0; win.SailorGodot.interstitial('next'); await flush();
  assert.ok(Q.includes('ev:next'), 'game continues even when the break is skipped');
});
t('no ads means the fail event fires instead of hanging', async () => {
  const { win, Q } = page(); win.SailorGodot.reward('life'); win.SailorGodot.interstitial('next'); await flush();
  assert.ok(Q.includes('ev:ad.unavailable') && Q.includes('ev:next'));
});
t('leaving the tab pauses and returning resumes', () => {
  const { win, Q, listeners } = page(); win.document.hidden = true; listeners.visibilitychange();
  win.document.hidden = false; listeners.visibilitychange(); assert.deepEqual([...Q], ['pause', 'resume']);
});
t('shop sheet lists catalog prices and pauses the game', () => {
  const { win, Q, body } = page({ shop: { items: [{ id: 'gems', name: 'Gems', priceUsd: 1.5 }], has: () => false } });
  win.SailorGodot.openShop(); assert.equal(body.kids.length, 1); assert.ok(Q.includes('pause'));
  assert.equal(body.kids[0].kids[1].kids[1].textContent, '$1.50');
});
t('compiled project ships the bridge and real multi-touch', () => {
  const o = compileGodot({ version: 1, id: 'b', title: 'B', engine: 'godot-4', platforms: ['web'], scenes: [{ id: 'a', entities: [] }] });
  for (const f of ['sailor/bridge.js', 'sailor/gestures.gd', 'sailor/touch_button.gd']) assert.ok(o.files[f], f);
  assert.match(o.files['project.godot'], /emulate_mouse_from_touch=false/);
  assert.match(o.files['export_presets.cfg'], /include_filter="data\/\*.json,sailor\/\*.js"/);
});

const PROBE = `extends SceneTree
var f := 0
func _process(_d: float) -> bool:
    f += 1
    var S = root.get_node("Sailor")
    if f == 5:
        S.bridge_message("own:gems:2")
        S.bridge_message("ev:shop.gems.owned")
        S.gesture("tap")
        S.gesture("swipe.left")
        S.run({"action": "rewardAd", "event": "life", "failEvent": "nolife"})
        S.run({"action": "interstitial", "event": "next"})
        S.run({"action": "buy", "item": "gems"})
    if f == 8:
        S.bridge_message("pause")
        S.bridge_message("pause")
        S.bridge_message("resume")
        print("PAUSED_AFTER_ONE_RESUME=", paused)
        S.bridge_message("resume")
        print("PAUSED_AFTER_TWO=", paused)
        print("VARS=", JSON.stringify(S.vars))
        print("BTN=", root.find_child("SailorHUD", true, false) != null)
        quit()
    return false
`;
(async () => {
  for (const [name, fn] of tests) { await fn(); console.log('ok', name); }
  const v = await godotVersion();
  if (!v) { if (process.env.GODOT_REQUIRED) throw new Error('Godot binary missing'); return console.log('godot-bridge: real-engine run skipped'); }
  const proj = { version: 1, id: 'bridge', title: 'Bridge', engine: 'godot-4', platforms: ['web'], scenes: [{ id: 'a', entities: [
    { id: 'hero', components: { transform: { position: [0, 0, 0] }, player: { controller: 'third-person' } } },
    { id: 'jump', components: { ui: { widget: 'button', bind: 'jump' } } }], rules: [
    { when: 'shop.gems.owned', do: [{ action: 'set', var: 'unlocked', value: 1 }] },
    { when: 'tap', do: [{ action: 'add', var: 'taps', value: 1 }] },
    { when: 'swipe.left', do: [{ action: 'add', var: 'lefts', value: 1 }] },
    { when: 'nolife', do: [{ action: 'add', var: 'nolife', value: 1 }] },
    { when: 'next', do: [{ action: 'add', var: 'next', value: 1 }] },
    { when: 'shop.unavailable', do: [{ action: 'add', var: 'noshop', value: 1 }] }] }] };
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'gb-'));
  try {
    const dir = path.join(tmp, 'p'); writeProject(dir, compileGodot(proj).files); fs.writeFileSync(path.join(dir, 'probe.gd'), PROBE);
    spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--import'], { encoding: 'utf8', timeout: 120000 });
    const r = spawnSync(GODOT_BIN, ['--headless', '--path', dir, '-s', 'res://probe.gd', 'res://scenes/a.tscn'], { encoding: 'utf8', timeout: 120000 });
    const log = (r.stdout || '') + (r.stderr || '');
    const bad = log.split('\n').filter((l) => /SCRIPT ERROR|Parse Error|ERROR:/.test(l));
    if (bad.length || !/VARS=/.test(log)) console.log(log.slice(-5000));
    assert.deepEqual(bad, []);
    const vars = JSON.parse(log.match(/VARS=\s*(\{.*\})/)[1]);
    assert.equal(vars.owned_gems, 2); assert.equal(vars.unlocked, 1); assert.equal(vars.taps, 1); assert.equal(vars.lefts, 1);
    assert.equal(vars.nolife, 1, 'reward with no ad platform fires failEvent'); assert.equal(vars.next, 1); assert.equal(vars.noshop, 1);
    assert.match(log, /PAUSED_AFTER_ONE_RESUME=\s*true/); assert.match(log, /PAUSED_AFTER_TWO=\s*false/);
    console.log('godot-bridge: real engine run passed on ' + v);
  } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
})().catch((e) => { console.error(e); process.exit(1); });
