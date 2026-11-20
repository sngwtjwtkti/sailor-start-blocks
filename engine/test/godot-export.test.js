// Real headless Godot export of the smoke project. Skips (not fails) when no Godot binary is installed locally;
// in the Docker image GODOT_REQUIRED=1 makes a missing binary a failure.
const assert = require('assert/strict');
const { cpSync, mkdtempSync, rmSync } = require('fs');
const os = require('os');
const path = require('path');
const { exportWeb, godotVersion, writeProject } = require('../src/godot');

const here = __dirname;
(async () => {
const v = await godotVersion();
if (!v) {
  if (process.env.GODOT_REQUIRED) throw new Error('Godot binary missing');
  console.log('godot-export: skipped (no godot binary)');
  return;
}
const tmp = mkdtempSync(path.join(os.tmpdir(), 'gd-'));
try {
  cpSync(path.join(here, '../library/godot/smoke'), path.join(tmp, 'p'), { recursive: true });
  assert.throws(() => writeProject(path.join(tmp, 'p'), { '../evil': 'x' }));
  const r = await exportWeb(path.join(tmp, 'p'), path.join(tmp, 'out'));
  if (!r.ok) console.log(r.log);
  assert.equal(r.ok, true, r.error);
  assert.ok(r.files['index.wasm'] > 1_000_000, 'engine wasm present');
  assert.ok(r.files['index.pck'] > 0, 'scene pack present');
  const bad = await exportWeb(path.join(tmp, 'nope'), path.join(tmp, 'o2'));
  assert.equal(bad.ok, false);
  console.log(`godot-export: ok ${v} in ${r.ms}ms`, r.files);
} finally { rmSync(tmp, { recursive: true, force: true }); }
})().catch((e) => { console.error(e); process.exit(1); });
