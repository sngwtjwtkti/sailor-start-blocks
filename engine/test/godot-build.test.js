'use strict';
const assert = require('assert/strict');
const { remember, projectFor, publishGodotIfProject } = require('../src/godot-build');
const p = { engine: 'godot-4', id: 'x' };
remember(p, 'CODE();\n');
assert.equal(projectFor('// @file main.js\nCODE();\n'), p, 'unedited compiled game maps back to its project');
assert.equal(projectFor('// @file main.js\nCODE();\n// @file extra.js\nmore()'), null, 'edited games stay on Studio');
assert.equal(projectFor('CODE2();'), null);
remember({ engine: 'studio-web' }, 'S();'); assert.equal(projectFor('S();'), null, 'only godot-4 projects');
(async () => {
  const r = await publishGodotIfProject({ db: {}, js: 'CODE();\n', owner: 'o', game: 'g', version: 1, log: { warn() {} }, exporter: async () => ({ ok: false, error: 'no godot' }) });
  assert.equal(r, null, 'export failure keeps Studio version');
  console.log('godot-build checks passed');
})().catch((e) => { console.error(e); process.exit(1); });
