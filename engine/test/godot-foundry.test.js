'use strict';
// Restart-proof Godot builds + Phase 5 foundry characters in Godot projects.
const assert = require('assert');
const GB = require('../src/godot-build');
const ASSETS = require('../src/asset-library.js');
const { compileGodot, glbBounds } = require('../src/project/compile-godot');
const { projectToSubmit } = require('../src/project/submit');

function fakeGlb(min, max) {
  const j = Buffer.from(JSON.stringify({ asset: { version: '2.0' }, meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }], accessors: [{ min, max }], animations: [{ name: 'preset:idle' }] }).padEnd(Math.ceil(200 / 4) * 4, ' '));
  const h = Buffer.alloc(20); h.writeUInt32LE(0x46546c67, 0); h.writeUInt32LE(2, 4); h.writeUInt32LE(20 + j.length, 8); h.writeUInt32LE(j.length, 12); h.writeUInt32LE(0x4e4f534a, 16);
  return Buffer.concat([h, j]);
}
const ref = 'foundry/0123456789abcdef';
const project = { version: 1, id: 'g', title: 'Golem', engine: 'godot-4', platforms: ['web'], startScene: 'm',
  assets: [{ id: 'hero-m', kind: 'model', source: { type: 'generated', provider: 'tripo', ref } }],
  scenes: [{ id: 'm', entities: [{ id: 'hero', components: { transform: { position: [0, 0, 0] }, player: { controller: 'third-person' }, mesh: { asset: 'hero-m' } } }], rules: [] }] };
const submit = { title: 'Golem', summary: 's', theme: { setting: 'x', font: 'rounded', palette: {} }, sound: { enabled: true, style: 'soft' }, game: { playtest: [] }, project };

let n = 0; const t = (name, fn) => { fn(); n++; console.log('ok', name); };
const code = projectToSubmit(submit).input.files[0].code;
t('compiled code carries the project marker', () => assert(code.includes('// @sailor-project ')));
t('project survives a worker restart (cold memory)', () => {
  const fresh = (() => { delete require.cache[require.resolve('../src/godot-build')]; return require('../src/godot-build'); })();
  assert.strictEqual(fresh.projectFor(code).id, 'g');
  assert.strictEqual(fresh.projectFor('// @file main.js\n' + code).id, 'g');
});
t('edited code no longer maps to the project', () => {
  delete require.cache[require.resolve('../src/godot-build')];
  assert.strictEqual(require('../src/godot-build').projectFor(code.replace('Golem', 'Gollum')), null);
});
t('studio-web projects get no marker', () => assert(!GB.withProject({ ...project, engine: 'studio-web' }, 'x').includes('@sailor-project')));
t('GLB bounds are read from accessors', () => assert.deepStrictEqual(glbBounds(fakeGlb([-0.5, 0, -0.3], [0.5, 1.2, 0.3])), [1, 1.2, 0.6]));
t('unloaded foundry model falls back to a primitive and is reported', () => {
  const o = compileGodot(project); assert(o.missing.includes('hero-m'));
});
t('hydrated Tripo character is packed into the Godot project and scaled to hero height', () => {
  ASSETS.registerGenerated(ref, fakeGlb([-0.5, 0, -0.3], [0.5, 1.2, 0.3]), { rigged: true });
  const o = compileGodot(project);
  assert(!o.missing.includes('hero-m'));
  assert(o.files['assets/models/hero-m.glb']);
  const scene = Object.entries(o.files).find(([p]) => p.endsWith('.tscn'))[1];
  assert(/scale = Vector3\(1\.5, 1\.5, 1\.5\)/.test(scene), 'expected 1.8/1.2 scale');
});
console.log(n + ' godot-foundry checks passed');
