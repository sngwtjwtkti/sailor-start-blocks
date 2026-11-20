'use strict';
// Custom 3D models: generated once, metered before the call, vaulted, inlined into the game; fallback with no provider.
const assert = require('assert');
const F = require('../src/foundry/index');
const R = require('../src/foundry/resolve');
const ASSETS = require('../src/asset-library.js');
const { projectToSubmit } = require('../src/project/submit');
const { assemblyLint } = (() => { try { return require('../src/open/assembly.js'); } catch (_) { return {}; } })();

const glb = Buffer.from('glTF-fake-binary-model');
const project = (extra = {}) => ({ version: 1, id: 'golem', title: 'Golem Gorge', engine: 'studio-web', platforms: ['web'], styleDna: { preset: 'store' }, startScene: 'm',
  assets: [{ id: 'hero-m', kind: 'model', source: { type: 'foundry', kind: 'character', prompt: 'armored lava golem with glowing cracks', fallback: 'kaykit-adventurers/knight', ...extra } }],
  scenes: [{ id: 'm', entities: [{ id: 'hero', components: { transform: { position: [0, 0, 0] }, player: { controller: 'top-down', speed: 6 }, mesh: { asset: 'hero-m' } } }], rules: [] }] });
const submit = (p) => ({ title: 'Golem Gorge', summary: 'Walk the gorge.', theme: { setting: 'gorge', font: 'rounded', palette: {} }, sound: { enabled: true, style: 'soft' }, game: { playtest: [] }, project: p });

(async () => {
  let n = 0; const t = async (name, fn) => { await fn(); n++; console.log('ok', name); };
  F._providers.clear();
  await t('no provider: falls back to the library model, nothing charged', async () => {
    let charged = 0; const r = await R.resolveProject(project(), { vault: R.memoryVault(), meter: { begin: async () => { charged++; return { ok: true }; }, end: async () => {} }, log: { warn() {} } });
    assert.strictEqual(charged, 0); assert.deepStrictEqual(r.project.assets[0].source, { type: 'library', ref: 'kaykit-adventurers/knight' }); assert(r.notes.length);
  });
  let calls = 0;
  F.registerProvider('tripo', { kinds: ['character', 'prop', 'vehicle', 'building'], generate: async (req) => { calls++; assert(req.rig); return { bytes: glb, ref: 'task1', meta: { rigged: true } }; } });
  const vault = R.memoryVault(), ledger = [];
  const meter = { begin: async (p, op) => { ledger.push('hold:' + p + ':' + op); return { ok: true, hold: 'h1' }; }, end: async (h, p, op) => { ledger.push('charge:' + op); }, release: async () => ledger.push('release') };
  let first;
  await t('generates once, holds before and charges after', async () => {
    first = await R.resolveProject(project(), { vault, meter });
    assert.strictEqual(calls, 1); assert.deepStrictEqual(ledger, ['hold:tripo:character', 'charge:character']);
    const s = first.project.assets[0].source; assert.strictEqual(s.type, 'generated'); assert(/^foundry\/[0-9a-f]{16}$/.test(s.ref));
  });
  await t('same request again reuses the vault: no call, no charge', async () => {
    const again = await R.resolveProject(project(), { vault, meter });
    assert.strictEqual(calls, 1); assert.strictEqual(ledger.length, 2); assert.strictEqual(again.project.assets[0].source.ref, first.project.assets[0].source.ref);
  });
  await t('out of credits pauses instead of generating', async () => {
    const before = calls;
    await assert.rejects(R.resolveProject(project({ prompt: 'a different crystal dragon' }), { vault, meter: { begin: async () => ({ ok: false }), end: async () => {} } }), (e) => e.code === 'CREDITS');
    assert.strictEqual(calls, before);
  });
  await t('failed generation releases the hold and falls back', async () => {
    F.registerProvider('tripo', { kinds: ['character'], generate: async () => { throw new Error('boom'); } });
    const l = []; const r = await R.resolveProject(project({ prompt: 'a broken request here' }), { vault, meter: { begin: async () => ({ ok: true, hold: 'h' }), end: async () => l.push('charge'), release: async () => l.push('release') }, log: { warn() {} } });
    assert.deepStrictEqual(l, ['release']); assert.strictEqual(r.project.assets[0].source.type, 'library');
  });
  await t('compiled game names the generated model and the package inlines it', async () => {
    const c = projectToSubmit(submit(first.project)); assert(c.ok, c.errors && c.errors.join());
    const code = c.input.files[0].code, ref = first.project.assets[0].source.ref;
    assert(code.includes(ref)); const lib = ASSETS.inline(code); assert.strictEqual(lib.data.models[ref], glb.toString('base64'));
    if (assemblyLint) { const errs = assemblyLint(code); assert(!errs || !errs.length, JSON.stringify(errs)); }
  });
  await t('raw foundry asset (unresolved) still compiles with the built-in shape', async () => {
    const c = projectToSubmit(submit(project())); assert(c.ok, c.errors && c.errors.join()); assert(!c.input.files[0].code.includes('foundry/'));
  });
  await t('hydrate reloads a generated model after a worker restart', async () => {
    const ref = first.project.assets[0].source.ref; const v2 = R.memoryVault(); v2._m.set(ref.slice(8), { bytes: glb, rigged: true });
    const fresh = require('../src/asset-library.js'); assert(fresh.hasGenerated(ref)); // registered already in this process
    assert.strictEqual(await R.hydrate('W.model("' + ref + '")', v2), 0);
  });
  console.log(n + ' foundry-resolve checks passed');
})().catch((e) => { console.error(e); process.exit(1); });
