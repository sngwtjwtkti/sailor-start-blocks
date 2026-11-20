'use strict';
const assert = require('assert');
const { compileStudio } = require('../src/project/compile-studio');
const { checkAssembly } = (() => { try { return require('../src/open/assembly'); } catch (e) { return {}; } })();
const proj = () => ({
  version: 1, id: 'coin-dash', title: 'Coin Dash', engine: 'studio-web', platforms: ['web'],
  styleDna: { preset: 'store' }, assets: [], startScene: 'm',
  scenes: [{ id: 'm', entities: [
    { id: 'hero', components: { transform: { position: [0, 0, 0] }, player: { controller: 'top-down', speed: 6 } } },
    { id: 'coin', components: { transform: { position: [3, 0, 2] }, pickup: { item: 'coin', amount: 5 } } },
  ], rules: [{ when: 'coin.collect', do: [{ action: 'add', var: 'coins', value: 5 }, { action: 'win' }] }] }],
});
let n = 0; const t = (name, fn) => { fn(); n++; console.log('ok', name); };
t('compiles valid project to parseable JS', () => { const src = compileStudio(proj()); new Function(src); assert(src.includes('Studio.World')); });
t('rejects invalid project', () => { const p = proj(); p.scenes[0].entities[1].components.shader = {}; assert.throws(() => compileStudio(p)); });
t('output never hand-writes engine systems', () => { const src = compileStudio(proj()); assert(!/requestAnimationFrame|WebGLRenderer|new THREE\./.test(src)); });
t('same project compiles identically', () => assert.strictEqual(compileStudio(proj()), compileStudio(proj())));
console.log(n + ' compile-studio checks passed');
t('assembly guard accepts compiled output', () => { const { assemblyLint } = require('../src/open/assembly'); assert.deepStrictEqual(assemblyLint(compileStudio(proj()), ''), []); });
t('shop and rewarded-ad actions validate and compile', () => {
  const p = proj(); p.scenes[0].rules.push({ when: 'start', do: [{ action: 'buy', item: 'gems_50' }, { action: 'rewardAd', event: 'bonus' }, { action: 'openShop' }] });
  const src = compileStudio(p); new Function(src); assert(src.includes('SailorShop.buy') && src.includes('SailorAds.reward'));
});
t('buy without an item id is rejected', () => { const p = proj(); p.scenes[0].rules.push({ when: 'start', do: [{ action: 'buy' }] }); assert.throws(() => compileStudio(p)); });
t('rewardAd without an event is rejected', () => { const p = proj(); p.scenes[0].rules.push({ when: 'start', do: [{ action: 'rewardAd' }] }); assert.throws(() => compileStudio(p)); });
