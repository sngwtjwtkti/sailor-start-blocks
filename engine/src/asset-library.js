"use strict";
// Sailor's ready-made asset library (CC0 models, sounds, textures fetched by scripts/fetch-assets.js).
// Games name assets by id ("kenney-castle-kit/tower-square"); assembly inlines only the ids a game mentions.
const fs = require("fs");
const path = require("path");
const { KINDS, emptyCatalog, normalizeCatalog, safePath } = require("./asset-ingestion.js");

const DIR = path.join(__dirname, "..", "library", "assets");
const MAX_INLINE = 40 * 1024 * 1024; // safety: a game never balloons past this
let CAT = null;
function catalog() {
  if (CAT) return CAT;
  try { CAT = normalizeCatalog(JSON.parse(fs.readFileSync(path.join(DIR, "catalog.json"), "utf8"))); }
  catch (_) { CAT = emptyCatalog(); }
  return CAT;
}
function reset() { CAT = null; }

// Generated (foundry) models live outside the catalog: id "foundry/<16 hex>" -> { b64, rigged }.
const GEN = new Map();
function registerGenerated(id, bytes, meta = {}) { GEN.set(id, { b64: Buffer.from(bytes).toString("base64"), size: bytes.length, rigged: !!meta.rigged }); }
function hasGenerated(id) { return GEN.has(id); }
function generatedModel(id) { const g = GEN.get(id); return g ? { bytes: Buffer.from(g.b64, "base64"), rigged: g.rigged } : null; }

// Every catalog id quoted in the game code, grouped by kind.
function referenced(js, c = catalog()) {
  const out = Object.fromEntries(KINDS.map(k => [k, []]));
  const seen = new Set();
  for (const m of String(js || "").matchAll(/["'`]([a-z0-9-]+\/[a-z0-9-]+)["'`]/g)) {
    const id = m[1]; if (seen.has(id)) continue; seen.add(id);
    const kind = KINDS.find(k => c[k] && c[k][id]); if (kind) out[kind].push(id);
  }
  // Material maps are selected together with their color texture, not guessed by the model.
  for (const id of out.textures.slice()) for (const dep of Object.values(c.textures[id].maps || {})) {
    if (!out.textures.includes(dep) && c.textures[dep]) out.textures.push(dep);
  }
  return out;
}

// The base64 payload a game needs: { models:{id:b64}, sounds:{id:b64}, textures:{id:b64}, missing:[] }
function inline(js, opts = {}) {
  const c = normalizeCatalog(opts.catalog || catalog()), ref = referenced(js, c), data = Object.fromEntries(KINDS.map(k => [k, {}]));
  const missing = [], meta = {}, limit = opts.maxBytes === undefined ? MAX_INLINE : opts.maxBytes;
  for (const m of String(js || "").matchAll(/["'`]((?:kenney|kaykit|polyhaven|ambientcg)-[a-z0-9-]+\/[a-z0-9-]+)["'`]/g)) {
    const id = m[1];
    if (!KINDS.some(k => c[k][id]) && !missing.some(v => v.id === id)) missing.push({ id, reason: "unknown catalog id; open the pack listing for exact available ids" });
  }
  let total = 0;
  for (const kind of KINDS) for (const id of ref[kind]) {
    try {
      const b = fs.readFileSync(safePath(opts.dir || DIR, c[kind][id].file));
      if (total + b.length > limit) { missing.push({ id, reason: "package budget exceeded" }); continue; }
      total += b.length; data[kind][id] = b.toString("base64");
      meta[id] = { mime: c[kind][id].mime, maps: c[kind][id].maps, role: c[kind][id].role };
    } catch (_) { missing.push({ id, reason: "asset file unavailable" }); }
  }
  for (const m of String(js || "").matchAll(/["'`](foundry\/[0-9a-f]{16})["'`]/g)) {
    const id = m[1]; if (data.models[id]) continue; const g = GEN.get(id);
    if (!g) { if (!missing.some(v => v.id === id)) missing.push({ id, reason: "generated model not loaded" }); continue; }
    if (total + g.size > limit) { missing.push({ id, reason: "package budget exceeded" }); continue; }
    total += g.size; data.models[id] = g.b64; meta[id] = { mime: "model/gltf-binary", role: g.rigged ? "character" : "prop", generated: true };
  }
  data.meta = meta;
  return { data, missing, count: KINDS.reduce((n, k) => n + Object.keys(data[k]).length, 0), bytes: total };
}

// Compact pack list for the game writer's instructions (stable text, so it stays prompt-cached).
function summary() {
  const c = catalog(), lines = [];
  for (const [id, p] of Object.entries(c.packs)) {
    const kind = p.kind === "sound" ? "sounds" : p.kind === "texture" ? "textures" : p.kind === "image" ? "images" : "models";
    const names = Object.keys(c[kind]).filter(k => k.startsWith(id + "/")).map(k => k.slice(id.length + 1));
    const rig = kind === "models" && Object.keys(c.models).some(k => k.startsWith(id + "/") && c.models[k].anims) ? ", animated" : "";
    lines.push(id + " (" + names.length + " " + kind + rig + "): " + names.slice(0, 8).join(", ") + (names.length > 8 ? ", ..." : ""));
  }
  return lines.join("\n");
}

// Full listing of one pack (what read_files("assets/<pack>") returns).
function listPack(pack, c = catalog()) {
  const [name, query = ""] = String(pack).trim().split("?"), params = new URLSearchParams(query);
  pack = name.replace(/^assets\//, "").replace(/\/$/, "");
  if (!c.packs[pack]) return null;
  const q = (params.get("q") || "").toLowerCase();
  const offset = Math.max(0, Math.floor(Number(params.get("offset")) || 0));
  const limit = Math.min(100, Math.max(1, Math.floor(Number(params.get("limit")) || 60)));
  const rows = [];
  for (const kind of KINDS) for (const [id, v] of Object.entries(c[kind])) {
    if (!id.startsWith(pack + "/")) continue;
    if (q && !(id + " " + (v.tags || []).join(" ") + " " + (v.anims || []).join(" ")).toLowerCase().includes(q)) continue;
    rows.push(id + (v.size ? "  size " + v.size.join("x") : "") + (v.anims ? "  anims: " + v.anims.join(", ") : "") + (v.tags ? "  " + v.tags.join(", ") : "") + (v.maps ? "  material maps: " + Object.keys(v.maps).join(", ") : ""));
  }
  const page = rows.slice(offset, offset + limit), next = offset + page.length;
  return "ASSET PACK " + pack + " (" + c.packs[pack].source + ", " + c.packs[pack].license + ") — " + rows.length + " matches, " + page.length + " shown\n" + page.join("\n") +
    (next < rows.length ? "\nNext: assets/" + pack + "?q=" + encodeURIComponent(q) + "&offset=" + next + "&limit=" + limit : "") +
    "\nSearch: assets/" + pack + "?q=<name-or-tag>&limit=60. Listings never load asset bytes or call a provider.";
}

module.exports = { registerGenerated, hasGenerated, generatedModel, catalog, referenced, inline, summary, listPack, reset, DIR, MAX_INLINE };
