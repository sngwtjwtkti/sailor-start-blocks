'use strict';
const assert = require('assert');
const { validateGameProject } = require('../src/project/schema');
const { compileStudio } = require('../src/project/compile-studio');
const F = require('../src/foundry');
const base = () => ({ version: 1, id: 'meadow', title: 'Meadow Quest', engine: 'studio-web', platforms: ['web'], assets: [],
  scenes: [{ id: 'm', world: { trees: 40, rocks: 12, flowers: 20, mountains: true, water: [{ at: [10, 8], w: 12, d: 7 }] }, entities: [
    { id: 'hero', components: { transform: { position: [0, 0, 0] }, player: { controller: 'third-person' }, attack: { damage: 1, range: 2 }, health: { max: 3 } } },
    { id: 'goblin', components: { transform: { position: [1.5, 0, 0] }, npc: { behaviour: 'chase' }, health: { max: 2 } } },
    { id: 'ball', components: { transform: { position: [0, 0, 5] }, ball: { kick: 10 } } },
    { id: 'goal', components: { transform: { position: [0, 0, 20] }, trigger: { event: 'goal.scored', by: 'ball' } } },
    { id: 'hut', components: { transform: { position: [-6, 0, -6] }, prop: { kind: 'house' } } },
  ], rules: [{ when: 'goblin.defeated', do: [{ action: 'add', var: 'coins', value: 10 }] }, { when: 'goal.scored', do: [{ action: 'win' }] }] }] });
if (require.main !== module) { module.exports = { base }; return; }
let n = 0; const t = async (name, fn) => { await fn(); n++; console.log('ok', name); };
(async () => {
  await t('world, combat, ball and props validate', () => { const v = validateGameProject(base()); assert(v.ok, v.errors.join('\n')); });
  await t('bad world field rejected', () => { const p = base(); p.scenes[0].world.lava = 3; assert(!validateGameProject(p).ok); });
  await t('bad prop kind rejected', () => { const p = base(); p.scenes[0].entities[4].components.prop.kind = 'spaceship'; assert(!validateGameProject(p).ok); });
  await t('compiles with world dressing, attack button and ball', () => { const s = compileStudio(base()); new Function(s); assert(s.includes('K.water') && s.includes('W.action') && s.includes('r.c.ball')); });
  await t('foundry vault key is stable across spacing/case', () => assert.strictEqual(F.vaultKey({ kind: 'character', prompt: 'Red  Fox' }), F.vaultKey({ kind: 'character', prompt: 'red fox' })));
  await t('foundry without provider reports unavailable, never fakes', async () => { const r = await F.produce({ kind: 'character', prompt: 'stone golem' }); assert.strictEqual(r.status, 'unavailable'); });
  await t('foundry generates once then reuses vault', async () => {
    let calls = 0; F.registerProvider('fake', { kinds: ['prop'], generate: async () => { calls++; return { bytes: 'glb', ref: 'x' }; } });
    const m = new Map(), vault = { get: async (k) => m.get(k) || null, put: async (k, v) => m.set(k, v) };
    const a = await F.produce({ kind: 'prop', prompt: 'wooden glider' }, vault); const b = await F.produce({ kind: 'prop', prompt: 'Wooden glider' }, vault);
    assert.strictEqual(calls, 1); assert(b.cached); assert.strictEqual(a.source.provider, 'fake'); F._providers.delete('fake');
  });
  console.log(n + ' checks passed');
})().catch((e) => { console.error(e); process.exit(1); });
