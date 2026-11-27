'use strict';
const assert = require('assert');
const { projectTool, projectToSubmit } = require('../src/project/submit');
const open = require('../src/genres/open.js');
const base = () => ({ title: 'Coin Dash', summary: 'Grab the coin to win.', theme: { setting: 'meadow', font: 'rounded', palette: {} }, sound: { enabled: true, style: 'soft' },
  game: { playtest: [] },
  project: { version: 1, id: 'coin-dash', title: 'Coin Dash', engine: 'studio-web', platforms: ['web'], styleDna: { preset: 'store' }, assets: [], startScene: 'm',
    scenes: [{ id: 'm', entities: [
      { id: 'hero', components: { transform: { position: [0, 0, 0] }, player: { controller: 'top-down', speed: 6 } } },
      { id: 'coin', components: { transform: { position: [3, 0, 2] }, pickup: { item: 'coin', amount: 5 } } }],
      rules: [{ when: 'coin.collect', do: [{ action: 'win' }] }] }] } });
let n = 0; const t = (name, fn) => { fn(); n++; console.log('ok', name); };
t('tool requires project data', () => assert(projectTool().input_schema.required.includes('project')));
t('legacy adapter prompt no longer claims Godot', () => { const { PROJECT_GUIDE } = require('../src/project/submit'); assert(!/godot/i.test(projectTool().description)); assert(!/godot/i.test(PROJECT_GUIDE)); });
t('valid project becomes a complete submit_game answer', () => { const r = projectToSubmit(base()); assert(r.ok); assert.strictEqual(r.input.more, false); assert(r.input.files[0].code.includes('Studio.World')); assert(!r.input.files[0].code.includes('@sailor-project')); assert(!('project' in r.input)); });
t('invalid project returns exact errors, no code', () => { const b = base(); b.project.scenes[0].entities[0].components.shader = {}; const r = projectToSubmit(b); assert(!r.ok); assert(r.errors.length); });
t('raw engine code inside data is rejected', () => { const b = base(); b.project.title = 'requestAnimationFrame'; assert(!projectToSubmit(b).ok); });
console.log(n + ' project-submit checks passed');
