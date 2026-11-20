'use strict';
// Generative foundries: provider-independent requests for original project assets
// (characters, props, worlds, audio). Each request has a stable vault key, so the
// same request is generated and paid for once, then reused from the vault.
const crypto = require('crypto');

const KINDS = ['character', 'prop', 'vehicle', 'building', 'texture', 'sound', 'music'];
const providers = new Map(); // name -> { kinds:[...], generate(req) -> { bytes, format, meta } }

function vaultKey(req) {
  const norm = { kind: req.kind, prompt: String(req.prompt || '').trim().toLowerCase().replace(/\s+/g, ' '), style: req.style || null, rig: !!req.rig };
  return crypto.createHash('sha256').update(JSON.stringify(norm)).digest('hex');
}

function validateRequest(req) {
  const errors = [];
  if (!req || !KINDS.includes(req.kind)) errors.push('kind: one of ' + KINDS.join(', '));
  if (!req || typeof req.prompt !== 'string' || req.prompt.trim().length < 3) errors.push('prompt: describe the asset');
  if (req && req.prompt && req.prompt.length > 600) errors.push('prompt: at most 600 characters');
  return errors;
}

function registerProvider(name, p) { providers.set(name, p); }
function providerFor(kind) { for (const [name, p] of providers) if (p.kinds.includes(kind)) return { name, p }; return null; }

// vault: { get(key) -> asset|null, put(key, asset) }. Returns a GameProject asset entry.
async function produce(req, vault) {
  const errors = validateRequest(req);
  if (errors.length) { const e = new Error(errors.join('; ')); e.errors = errors; throw e; }
  const key = vaultKey(req);
  const hit = vault && await vault.get(key);
  if (hit) return Object.assign({}, hit, { cached: true });
  const pr = providerFor(req.kind);
  if (!pr) return { status: 'unavailable', key, kind: req.kind, reason: 'No generation provider is connected for ' + req.kind + ' yet' };
  const out = await pr.p.generate(req);
  const asset = {
    id: (req.id || req.kind + '-' + key.slice(0, 8)), kind: ['sound', 'music', 'texture'].includes(req.kind) ? req.kind : 'model',
    source: { type: 'generated', provider: pr.name, prompt: req.prompt, ref: out.ref || null },
    sha256: crypto.createHash('sha256').update(out.bytes || '').digest('hex'), status: 'ready', key,
  };
  if (vault) await vault.put(key, asset);
  return asset;
}

module.exports = { KINDS, vaultKey, validateRequest, registerProvider, providerFor, produce, _providers: providers };
// Tripo is the first provider; it turns on automatically once TRIPO_API_KEY is set on the engine.
require('./tripo').registerTripo(module.exports);
