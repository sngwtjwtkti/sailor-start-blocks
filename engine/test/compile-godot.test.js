'use strict';
// GameProject -> Godot 4 compiler. Structural checks always run; with a Godot binary the project is
// also imported, run headless for 120 frames (no script errors allowed) and exported to the web.
const assert = require('assert/strict');
const { mkdtempSync, rmSync } = require('fs');
const os = require('os');
const path = require('path');
const { compileGodot } = require('../src/project/compile-godot');
const { exportWeb, godotVersion, writeProject, GODOT_BIN } = require('../src/godot');
const { spawnSync } = require('child_process');

const proj = () => ({
  version: 1, id: 'ranch-dash', title: 'Ranch "Dash"', engine: 'godot-4', platforms: ['web', 'android'],
  styleDna: { preset: 'store', bloom: 0.4 }, assets: [
    { id: 'hero_model', kind: 'model', source: { type: 'library', ref: 'kaykit-character-pack-adventures/knight' } },
    { id: 'ding', kind: 'sound', source: { type: 'library', ref: 'nope/ding' } },
  ], startScene: 'farm',
  scenes: [{ id: 'farm', world: { trees: 12, rocks: 6, bushes: 5, flowers: 8, mountains: true, water: [{ at: [8, 8], w: 6, d: 4 }], seed: 7, size: 30 },
    entities: [
      { id: 'hero', components: { transform: { position: [0, 0, 0] }, mesh: { asset: 'hero_model' }, player: { controller: 'third-person', speed: 6, jump: 7 }, health: { max: 5 }, attack: { damage: 1, range: 2 } } },
      { id: 'coin', components: { transform: { position: [3, 0, 2] }, pickup: { item: 'coins', amount: 5 } } },
      { id: 'wolf', components: { transform: { position: [-6, 0, -6] }, npc: { behaviour: 'chase' }, health: { max: 2 }, attack: { damage: 1 } } },
      { id: 'farmer', components: { transform: { position: [5, 0, -4] }, npc: { behaviour: 'talk' } } },
      { id: 'ball', components: { transform: { position: [2, 1, -2] }, ball: { kick: 6 }, body: { kind: 'dynamic', mass: 0.5 } } },
      { id: 'goal', components: { transform: { position: [10, 0, 0], scale: [3, 2, 1] }, trigger: { event: 'goal', by: 'ball' } } },
      { id: 'barn', components: { transform: { position: [-8, 0, 6], rotation: [0, 0.7, 0] }, prop: { kind: 'barn' }, collider: { shape: 'box' } } },
      { id: 'crate', components: { transform: { position: [1, 3, 4] }, body: { kind: 'dynamic' }, collider: { shape: 'box' } } },
      { id: 'spawn', components: { transform: { position: [0, 0, 8] }, spawner: { prefab: 'coin', every: 2 } } },
      { id: 'lamp', components: { transform: { position: [4, 2, 4] }, light: { kind: 'point', color: '#ffd27a', intensity: 2 } } },
      { id: 'score', components: { ui: { widget: 'counter', bind: 'coins' } } },
      { id: 'clock', components: { ui: { widget: 'timer' } } },
      { id: 'jump', components: { ui: { widget: 'button', bind: 'jump' } } },
    ],
    rules: [
      { when: 'start', do: [{ action: 'set', var: 'coins', value: 0 }] },
      { when: 'coin.collect', do: [{ action: 'play', asset: 'ding' }, { action: 'shake' }, { action: 'emit', event: 'check' }] },
      { when: 'goal', do: [{ action: 'add', var: 'goals', value: 1 }, { action: 'goto', scene: 'win' }] },
      { when: 'wolf.defeat', do: [{ action: 'buy', item: 'gems_50' }, { action: 'rewardAd', event: 'bonus' }, { action: 'openShop' }] },
      { when: 'player.defeat', do: [{ action: 'lose' }] },
    ] },
  { id: 'win', entities: [{ id: 'cam', components: { transform: { position: [0, 4, 8] }, camera: { mode: 'fixed' } } }], rules: [{ when: 'start', do: [{ action: 'win', text: 'Champion!' }] }] }],
});

let count = 0; const t = (name, fn) => { fn(); count++; console.log('ok', name); };
const out = compileGodot(proj());
t('emits a full Godot project', () => {
  for (const f of ['project.godot', 'export_presets.cfg', 'scenes/farm.tscn', 'scenes/win.tscn', 'data/project.json', 'sailor/sailor.gd', 'sailor/player.gd']) assert.ok(out.files[f], f);
  assert.match(out.files['project.godot'], /Sailor="\*res:\/\/sailor\/sailor.gd"/);
  assert.match(out.files['project.godot'], /run\/main_scene="res:\/\/scenes\/farm.tscn"/);
  assert.match(out.files['project.godot'], /config\/name="Ranch \\"Dash\\""/);
});
t('scene resources are declared before use and load_steps is exact', () => {
  for (const s of ['scenes/farm.tscn', 'scenes/win.tscn']) {
    const txt = out.files[s];
    const ext = new Set([...txt.matchAll(/\[ext_resource [^\]]*id="([^"]+)"/g)].map((m) => m[1]));
    const sub = new Set([...txt.matchAll(/\[sub_resource [^\]]*id="([^"]+)"/g)].map((m) => m[1]));
    for (const m of txt.matchAll(/ExtResource\("([^"]+)"\)/g)) assert.ok(ext.has(m[1]), m[1]);
    for (const m of txt.matchAll(/SubResource\("([^"]+)"\)/g)) assert.ok(sub.has(m[1]), m[1]);
    assert.equal(+txt.match(/load_steps=(\d+)/)[1], ext.size + sub.size + 1);
    const names = [...txt.matchAll(/^\[node [^\n]*$/gm)].map((m) => ((m[0].match(/parent="([^"]*)"/) || [])[1] || '') + '/' + m[0].match(/name="([^"]+)"/)[1]);
    assert.equal(new Set(names).size, names.length, 'unique node paths');
  }
});
t('entities map to the right Godot nodes', () => {
  const f = out.files['scenes/farm.tscn'];
  assert.match(f, /name="hero" type="CharacterBody3D"[^\n]*\n[^[]*script = ExtResource/);
  assert.match(f, /name="coin" type="Area3D"/); assert.match(f, /name="ball" type="RigidBody3D"/);
  assert.match(f, /name="goal" type="Area3D"/); assert.match(f, /name="crate" type="RigidBody3D"/);
  assert.match(f, /name="barn" type="StaticBody3D"/); assert.match(f, /name="lamp" type="OmniLight3D"/);
  assert.match(f, /metadata\/max_health = 5.0/); assert.match(f, /attack_damage = 1.0/);
  assert.match(f, /glow_enabled = true/); assert.match(f, /name="tree_0"/); assert.match(f, /name="Camera" type="Camera3D"/);
});
t('missing library files fall back to kit shapes and are reported', () => {
  assert.ok(out.missing.includes('ding'));
  const data = JSON.parse(out.files['data/project.json']);
  assert.equal(data.sounds.ding, undefined);
  assert.deepEqual(data.scenes.farm.ui.map((u) => u.widget), ['counter', 'timer', 'button']);
});
t('available library models are bundled and instanced', () => {
  const f = out.files['scenes/farm.tscn'];
  if (out.missing.includes('hero_model')) return console.log('  (knight.glb not installed locally)');
  assert.ok(Buffer.isBuffer(out.files['assets/models/hero_model.glb']));
  assert.match(f, /type="PackedScene" path="res:\/\/assets\/models\/hero_model.glb"/);
});
t('deterministic output', () => { const b = compileGodot(proj()); for (const k of Object.keys(out.files)) assert.ok(String(b.files[k]) === String(out.files[k]), k); });
t('rejects invalid projects', () => { const p = proj(); p.scenes[0].entities[0].components.shader = {}; assert.throws(() => compileGodot(p)); });
t('no raw scripts from the project leak into gd files', () => { const p = proj(); p.title = 'x'; const o = compileGodot(p); assert.ok(!Object.keys(o.files).some((k) => k.endsWith('.gd') && !k.startsWith('sailor/'))); });
console.log(count + ' compile-godot checks passed');

(async () => {
  const v = await godotVersion();
  if (!v) { if (process.env.GODOT_REQUIRED) throw new Error('Godot binary missing'); return console.log('compile-godot: real-engine run skipped (no godot binary)'); }
  const tmp = mkdtempSync(path.join(os.tmpdir(), 'cg-'));
  try {
    const dir = path.join(tmp, 'p'); writeProject(dir, out.files);
    spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--import'], { encoding: 'utf8', timeout: 120000 });
    const run = spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--quit-after', '120'], { encoding: 'utf8', timeout: 120000 });
    const log = (run.stdout || '') + (run.stderr || '');
    const bad = log.split('\n').filter((l) => /SCRIPT ERROR|Parse Error|ERROR:|Failed to load/.test(l));
    if (bad.length) console.log(log.slice(-6000));
    assert.deepEqual(bad, [], 'headless run has no errors');
    const r = await exportWeb(dir, path.join(tmp, 'out'));
    if (!r.ok) console.log(r.log);
    assert.equal(r.ok, true, r.error);
    console.log(`compile-godot: ran 120 frames and exported on ${v} in ${r.ms}ms`, r.files);
  } finally { rmSync(tmp, { recursive: true, force: true }); }
})().catch((e) => { console.error(e); process.exit(1); });
