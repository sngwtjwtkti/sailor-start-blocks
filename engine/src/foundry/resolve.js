'use strict';
// Turns GameProject assets with source {type:"foundry"} into real generated models before compiling.
// Each request has a stable vault key: generated and paid for once, then reused (also after a worker restart).
// The wallet must cover a generation before it starts; with no provider, or on failure, the asset falls back
// to its library ref (or the built-in kit shape), so a build never breaks or waits on a fake asset.
const F = require('./index');
const ASSETS = require('../asset-library.js');

const MAX_PER_BUILD = Number(process.env.SAILOR_FOUNDRY_MAX || 6);
const refOf = (key) => 'foundry/' + key.slice(0, 16);

// Storage vault: game-builds/foundry/<first 16 hex of key>.glb plus .json metadata. db is engine/src/db.js.
const short = (k) => String(k).slice(0, 16);
function storageVault(db) {
  return {
    async get(key) {
      try { const meta = JSON.parse(await db.download('game-builds', 'foundry/' + short(key) + '.json')); const bytes = await db.downloadBytes('game-builds', 'foundry/' + short(key) + '.glb'); return { ...meta, bytes }; }
      catch (_) { return null; }
    },
    async put(key, v) {
      await db.upload('game-builds', 'foundry/' + short(key) + '.glb', v.bytes, 'model/gltf-binary');
      const { bytes, ...meta } = v; await db.upload('game-builds', 'foundry/' + short(key) + '.json', JSON.stringify(meta), 'application/json');
    },
  };
}

function memoryVault() { const m = new Map(); return { get: async (k) => m.get(short(k)) || null, put: async (k, v) => { m.set(short(k), v); }, _m: m }; }

// meter (optional): { begin(provider, op) -> {ok, hold}, end(hold, provider, op) }
async function resolveProject(project, { vault, meter, log = console, say = () => {} } = {}) {
  const notes = [];
  if (!project || !Array.isArray(project.assets)) return { project, notes };
  let made = 0;
  const assets = [];
  for (const a of project.assets) {
    if (!a || !a.source || a.source.type !== 'foundry') { assets.push(a); continue; }
    const s = a.source, req = { kind: s.kind || 'prop', prompt: s.prompt, style: s.style || (project.styleDna && project.styleDna.preset) || null, rig: s.kind === 'character' };
    const fallback = () => ({ ...a, kind: 'model', source: s.fallback ? { type: 'library', ref: s.fallback } : { type: 'library', ref: null } });
    const errs = F.validateRequest(req);
    if (errs.length) { notes.push(a.id + ': ' + errs.join('; ')); assets.push(fallback()); continue; }
    const key = F.vaultKey(req);
    try {
      let hit = vault && await vault.get(key);
      if (!hit) {
        const pr = F.providerFor(req.kind);
        if (!pr) { notes.push(a.id + ': no 3D generator connected, used ' + (s.fallback || 'a built-in shape')); assets.push(fallback()); continue; }
        if (made >= MAX_PER_BUILD) { notes.push(a.id + ': generation limit for one build reached'); assets.push(fallback()); continue; }
        const op = req.rig ? 'character' : 'model';
        const hold = meter ? await meter.begin(pr.name, op) : null;
        if (meter && (!hold || hold.ok === false)) { const e = new Error('Not enough credits to generate ' + a.id); e.code = 'CREDITS'; throw e; }
        say('Sculpting a custom 3D ' + req.kind + ': ' + s.prompt.slice(0, 60));
        let out;
        try { out = await pr.p.generate(req); }
        catch (e) { if (meter && hold) await meter.release(hold.hold).catch(() => {}); throw e; }
        if (meter && hold) await meter.end(hold.hold, pr.name, op);
        made++;
        hit = { key, provider: pr.name, ref: out.ref || null, rigged: !!(out.meta && out.meta.rigged), bytes: out.bytes };
        if (vault) await vault.put(key, hit);
      }
      const id = refOf(key);
      ASSETS.registerGenerated(id, Buffer.from(hit.bytes), { rigged: hit.rigged, prompt: s.prompt });
      assets.push({ id: a.id, kind: 'model', source: { type: 'generated', provider: hit.provider, ref: id, prompt: s.prompt }, license: 'generated' });
    } catch (e) {
      if (e.code === 'CREDITS') throw e;
      log.warn('foundry', a.id, e.message);
      notes.push(a.id + ': generation failed, used ' + (s.fallback || 'a built-in shape'));
      assets.push(fallback());
    }
  }
  return { project: { ...project, assets }, notes };
}

// Before assembling code that names generated models (resumes, revisions, publish), load them from the vault.
async function hydrate(js, vault) {
  if (!vault) return 0;
  let n = 0;
  for (const m of String(js || '').matchAll(/["'`]foundry\/([0-9a-f]{16})["'`]/g)) {
    const id = 'foundry/' + m[1];
    if (ASSETS.hasGenerated(id)) continue;
    const hit = await vault.get(m[1]);
    if (hit) { ASSETS.registerGenerated(id, Buffer.from(hit.bytes), { rigged: hit.rigged }); n++; }
  }
  return n;
}

module.exports = { resolveProject, hydrate, storageVault, memoryVault, refOf, MAX_PER_BUILD };
