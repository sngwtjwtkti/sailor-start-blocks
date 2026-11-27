'use strict';
const assert = require('assert');
const { validateGameProject } = require('../src/project/schema');
const good = () => ({
  version: 1, id: 'fox-run', title: 'Fox Run', engine: 'studio-web', platforms: ['web', 'android'],
  styleDna: { preset: 'store', palette: ['#ffcc88'], bloom: 0.4 },
  assets: [{ id: 'fox', kind: 'model', source: { type: 'generated', provider: 'tripo' } }],
  startScene: 'meadow',
  scenes: [{ id: 'meadow', entities: [
    { id: 'hero', components: { transform: { position: [0, 1, 0] }, mesh: { asset: 'fox' }, player: { controller: 'third-person', speed: 8 } } },
  ], rules: [{ when: 'hero.hit.water', do: [{ action: 'juice' }, { action: 'lose' }] }] }],
});
let n = 0; const t = (name, fn) => { fn(); n++; console.log('ok', name); };
t('valid project passes', () => assert.deepStrictEqual(validateGameProject(good()).errors, []));
t('missing asset reference fails', () => { const p = good(); p.scenes[0].entities[0].components.mesh.asset = 'nope'; assert(!validateGameProject(p).ok); });
t('unknown component fails', () => { const p = good(); p.scenes[0].entities[0].components.shader = {}; assert(!validateGameProject(p).ok); });
t('raw engine code rejected', () => { const p = good(); p.title = 'new THREE.WebGLRenderer()'; assert(!validateGameProject(p).ok); });
t('generated asset needs provenance', () => { const p = good(); delete p.assets[0].source.provider; assert(!validateGameProject(p).ok); });
t('goto unknown scene fails', () => { const p = good(); p.scenes[0].rules[0].do = [{ action: 'goto', scene: 'x' }]; assert(!validateGameProject(p).ok); });
t('two players fail', () => { const p = good(); p.scenes[0].entities.push({ id: 'b', components: { player: { controller: 'side' } } }); assert(!validateGameProject(p).ok); });
console.log(n + ' game-project checks passed');
