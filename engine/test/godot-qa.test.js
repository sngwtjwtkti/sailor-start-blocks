'use strict';
// The real-Godot test-play harness: boots an export in Chromium, catches Godot errors, returns real screenshots.
const assert = require('assert/strict');
const fs = require('fs'); const path = require('path');
const { chromium } = (() => { try { return require('playwright'); } catch (_) { return require('playwright-core'); } })();
const { godotQA } = require('../src/godot-qa');
const project = (id) => ({ version: 1, id, title: 'T', engine: 'godot-4', platforms: ['web'], styleDna: { preset: 'store' }, assets: [], startScene: 'm',
  scenes: [{ id: 'm', entities: [{ id: 'hero', components: { transform: { position: [0, 0, 0] }, player: { controller: 'top-down', speed: 6 } } }], rules: [] }] });
const fake = (body) => async (_p, out) => { fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(out, 'index.html'), '<body style="margin:0"><canvas id="c"></canvas><div id="status">Loading</div><script>' + body + '</script></body>');
  fs.writeFileSync(path.join(out, 'index.pck'), 'x'); return { ok: true }; };
(async () => {
  const b = await chromium.launch();
  try {
    const good = await godotQA(b, project('good'), { exporter: fake('const c=document.getElementById("c");c.width=390;c.height=844;const x=c.getContext("2d");let t=0;(function f(){x.fillStyle="hsl("+(t++%360)+",70%,50%)";x.fillRect(0,0,390,844);x.fillStyle="#fff";x.fillRect(100+t%50,300,80,80);requestAnimationFrame(f)})();setTimeout(()=>document.getElementById("status").style.display="none",300);') });
    assert.equal(good.passed, true, JSON.stringify(good.failures)); assert.ok(good.screenshots.length >= 2, 'real screenshots for the art director');
    const bad = await godotQA(b, project('bad'), { exporter: fake('console.error("SCRIPT ERROR: Invalid call. Nonexistent function \'foo\'");const c=document.getElementById("c");c.width=390;document.getElementById("status").style.display="none";') });
    assert.equal(bad.passed, false); assert.ok(bad.failures.some((f) => /Godot runtime error/.test(f)), 'Godot script errors fail the round');
    const fail = await godotQA(b, project('fail'), { exporter: async () => ({ ok: false, error: 'boom' }) });
    assert.equal(fail.passed, false); assert.ok(/export failed/.test(fail.failures[0]));
    console.log('godot-qa checks passed');
  } finally { await b.close(); }
})().catch((e) => { console.error(e); process.exit(1); });
