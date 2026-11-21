'use strict';
// Phase 3: publishes a Godot web export for serving. The engine runtime (wasm + loader + worklets) is
// content-hashed into game-builds/godot-engine/<hash>/ and shared by every game; each version only
// stores its own .pck plus a small godot.json manifest that becomes the version's bundle_path.
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');

const ENGINE_EXTS = ['.wasm', '.js', '.audio.worklet.js', '.audio.position.worklet.js'];

/** Reads GODOT_CONFIG from the exported index.html so engine options survive. */
function readConfig(html) {
  const m = /const GODOT_CONFIG = (\{[\s\S]*?\});/.exec(html || '');
  try { return m ? JSON.parse(m[1]) : {}; } catch (_) { return {}; }
}

/** Builds the upload plan without touching storage (pure; tested). */
function planGodotPublish(outDir, { owner, game, version, title, orientation }) {
  const files = fs.readdirSync(outDir);
  const wasm = files.find((f) => f.endsWith('.wasm'));
  const pck = files.find((f) => f.endsWith('.pck'));
  const html = files.find((f) => f.endsWith('.html'));
  if (!wasm || !pck || !html) throw new Error('Godot export is missing html, wasm or pck');
  const base = wasm.slice(0, -5);
  const wasmBytes = fs.readFileSync(path.join(outDir, wasm));
  const loader = path.join(outDir, base + '.js');
  const hash = crypto.createHash('sha256').update(wasmBytes).update(fs.existsSync(loader) ? fs.readFileSync(loader) : '').digest('hex').slice(0, 16);
  const engine = [];
  for (const ext of ENGINE_EXTS) {
    const f = path.join(outDir, base + ext);
    if (fs.existsSync(f)) engine.push({ path: `godot-engine/${hash}/index${ext}`, file: f, type: ext === '.wasm' ? 'application/wasm' : 'application/javascript' });
  }
  const dir = `${owner}/${game}/v${version}`;
  const pckSize = fs.statSync(path.join(outDir, pck)).size;
  const cfg = readConfig(fs.readFileSync(path.join(outDir, html), 'utf8'));
  const manifest = { kind: 'godot', v: 1, title: title || '', ...(orientation === 'landscape' ? { orientation } : {}), engine: hash, pck: `${dir}/index.pck`, sizes: { pck: pckSize, wasm: wasmBytes.length },
    config: { canvasResizePolicy: cfg.canvasResizePolicy ?? 2, focusCanvas: cfg.focusCanvas ?? true, args: cfg.args || [], gdextensionLibs: cfg.gdextensionLibs || [] } };
  return { hash, engine, pck: { path: manifest.pck, file: path.join(outDir, pck) }, manifest, manifestPath: `${dir}/godot.json` };
}

/** Uploads the plan. Engine files are skipped when already stored (immutable, shared). Returns bundle_path. */
async function publishGodotWeb(db, outDir, meta) {
  const plan = planGodotPublish(outDir, meta);
  for (const e of plan.engine) {
    let exists = false;
    try { await db.downloadBytes('game-builds', e.path); exists = true; } catch (_) {}
    if (!exists) await db.upload('game-builds', e.path, fs.readFileSync(e.file), e.type);
  }
  await db.upload('game-builds', plan.pck.path, fs.readFileSync(plan.pck.file), 'application/octet-stream');
  await db.upload('game-builds', plan.manifestPath, JSON.stringify(plan.manifest), 'application/json');
  return plan.manifestPath;
}

module.exports = { planGodotPublish, publishGodotWeb, readConfig };
