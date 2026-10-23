"use strict";
// Sailor's ready-made asset library (CC0 models, sounds, textures fetched by scripts/fetch-assets.js).
// Games name assets by id ("kenney-castle-kit/tower-square"); assembly inlines only the ids a game mentions.
const fs = require("fs");
const path = require("path");

const DIR = path.join(__dirname, "..", "library", "assets");
const MAX_INLINE = 40 * 1024 * 1024; // safety: a game never balloons past this
let CAT = null;
function catalog() {
  if (CAT) return CAT;
  try { CAT = JSON.parse(fs.readFileSync(path.join(DIR, "catalog.json"), "utf8")); }
  catch (_) { CAT = { packs: {}, models: {}, sounds: {}, textures: {} }; }
  return CAT;
}
function reset() { CAT = null; }

// Every catalog id quoted in the game code, grouped by kind.
function referenced(js) {
  const c = catalog(), out = { models: [], sounds: [], textures: [] };
  const seen = new Set();
  for (const m of String(js || "").matchAll(/["'`]([a-z0-9-]+\/[a-z0-9-]+)["'`]/g)) {
    const id = m[1]; if (seen.has(id)) continue; seen.add(id);
    if (c.models[id]) out.models.push(id); else if (c.sounds[id]) out.sounds.push(id); else if (c.textures[id]) out.textures.push(id);
  }
  return out;
}

// The base64 payload a game needs: { models:{id:b64}, sounds:{id:b64}, textures:{id:b64}, missing:[] }
function inline(js) {
  const c = catalog(), ref = referenced(js), data = { models: {}, sounds: {}, textures: {} };
  let total = 0;
  for (const kind of ["models", "sounds", "textures"]) for (const id of ref[kind]) {
    try {
      const b = fs.readFileSync(path.join(DIR, c[kind][id].file));
      if (total + b.length > MAX_INLINE) continue;
      total += b.length; data[kind][id] = b.toString("base64");
    } catch (_) {}
  }
  return { data, count: Object.keys(data.models).length + Object.keys(data.sounds).length + Object.keys(data.textures).length, bytes: total };
}

// Compact pack list for the game writer's instructions (stable text, so it stays prompt-cached).
function summary() {
  const c = catalog(), lines = [];
  for (const [id, p] of Object.entries(c.packs)) {
    const kind = p.kind === "sound" ? "sounds" : p.kind === "texture" ? "textures" : "models";
    const names = Object.keys(c[kind]).filter(k => k.startsWith(id + "/")).map(k => k.slice(id.length + 1));
    const rig = kind === "models" && Object.keys(c.models).some(k => k.startsWith(id + "/") && c.models[k].anims) ? ", animated" : "";
    lines.push(id + " (" + names.length + " " + kind + rig + "): " + names.slice(0, 12).join(", ") + (names.length > 12 ? ", ..." : ""));
  }
  return lines.join("\n");
}

// Full listing of one pack (what read_files("assets/<pack>") returns).
function listPack(pack) {
  const c = catalog(); pack = String(pack).replace(/^assets\//, "").replace(/\/$/, "").trim();
  if (!c.packs[pack]) return null;
  const rows = [];
  for (const kind of ["models", "sounds", "textures"]) for (const [id, v] of Object.entries(c[kind])) {
    if (!id.startsWith(pack + "/")) continue;
    rows.push(id + (v.size ? "  size " + v.size.join("x") : "") + (v.anims ? "  anims: " + v.anims.join(", ") : "") + (v.tags ? "  " + v.tags.join(", ") : ""));
  }
  return "ASSET PACK " + pack + " (" + c.packs[pack].source + ", " + c.packs[pack].license + ")\n" + rows.join("\n");
}

module.exports = { catalog, referenced, inline, summary, listPack, reset, DIR };
