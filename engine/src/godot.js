// Headless Godot 4 export: turns a Godot project folder into a web build (index.html + .wasm + .pck).
// GameProject -> Godot files come from src/project/compile-godot.js; this module only exports them.
"use strict";
const { spawn } = require("child_process");
const { existsSync, mkdirSync, readdirSync, statSync, writeFileSync } = require("fs");
const path = require("path");

const GODOT_BIN = process.env.GODOT_BIN || 'godot';
const EXPORT_TIMEOUT_MS = 120_000;

function run(cmd, args, { cwd, timeout }) {
  return new Promise((resolve) => {
    let out = '';
    let child;
    try { child = spawn(cmd, args, { cwd, env: { ...process.env, GODOT_SILENCE_ROOT_WARNING: '1' } }); }
    catch (e) { return resolve({ code: -1, out: String(e) }); }
    const t = setTimeout(() => { child.kill('SIGKILL'); out += '\n[timeout]'; }, timeout);
    child.stdout.on('data', (d) => { out += d; });
    child.stderr.on('data', (d) => { out += d; });
    child.on('error', (e) => { clearTimeout(t); resolve({ code: -1, out: out + String(e) }); });
    child.on('close', (code) => { clearTimeout(t); resolve({ code, out: out.slice(-8000) }); });
  });
}

async function godotVersion(bin = GODOT_BIN) {
  const r = await run(bin, ['--headless', '--version'], { timeout: 20_000 });
  const v = r.out.trim().split('\n').pop();
  return r.code === 0 && /^4\./.test(v) ? v : null;
}

/** Exports projectDir with its "Web" preset into outDir. Never throws; returns { ok, files, ms, log }. */
async function exportWeb(projectDir, outDir, { bin = GODOT_BIN, timeout = EXPORT_TIMEOUT_MS } = {}) {
  const started = Date.now();
  if (!existsSync(path.join(projectDir, 'project.godot'))) return { ok: false, error: 'not a Godot project', ms: 0 };
  if (!existsSync(path.join(projectDir, 'export_presets.cfg'))) return { ok: false, error: 'missing Web export preset', ms: 0 };
  mkdirSync(outDir, { recursive: true });
  const target = path.join(path.resolve(outDir), 'index.html');
  // First pass imports assets (.godot/ cache); export fails on a never-imported project.
  await run(bin, ['--headless', '--path', projectDir, '--import'], { cwd: projectDir, timeout });
  const r = await run(bin, ['--headless', '--path', projectDir, '--export-release', 'Web', target], { cwd: projectDir, timeout });
  const files = existsSync(outDir) ? readdirSync(outDir) : [];
  const has = (ext) => files.some((f) => f.endsWith(ext));
  const ok = r.code === 0 && has('.html') && has('.wasm') && has('.pck');
  const sizes = Object.fromEntries(files.map((f) => [f, statSync(path.join(outDir, f)).size]));
  return { ok, files: sizes, ms: Date.now() - started, log: r.out, error: ok ? undefined : 'export did not produce html/wasm/pck' };
}

/** Correct content types for serving a Godot web export. */
const GODOT_MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'application/javascript', '.wasm': 'application/wasm',
  '.pck': 'application/octet-stream', '.png': 'image/png', '.svg': 'image/svg+xml',
};

function writeProject(dir, files) {
  for (const [rel, body] of Object.entries(files)) {
    const p = path.join(dir, rel);
    if (!path.resolve(p).startsWith(path.resolve(dir) + path.sep)) throw new Error('unsafe path ' + rel);
    mkdirSync(path.dirname(p), { recursive: true });
    writeFileSync(p, body);
  }
}

module.exports = { GODOT_BIN, EXPORT_TIMEOUT_MS, GODOT_MIME, godotVersion, exportWeb, writeProject };
