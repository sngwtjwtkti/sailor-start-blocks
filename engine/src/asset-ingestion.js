"use strict";
// Pure, testable ingestion rules shared by all providers. A pack replaces its previous version only when usable.
const fs = require("fs");
const path = require("path");
const KINDS = ["models", "sounds", "textures", "images"];
function emptyCatalog() { return { version: 2, packs: {}, models: {}, sounds: {}, textures: {}, images: {} }; }
function normalizeCatalog(c) { for (const k of KINDS) c[k] = c[k] || {}; c.packs = c.packs || {}; return c; }
function safePath(root, relative) {
  if (typeof relative !== "string" || !relative || path.isAbsolute(relative) || /^[a-z]+:/i.test(relative)) throw new Error("Invalid asset path");
  const p = path.resolve(root, relative);
  if (!p.startsWith(path.resolve(root) + path.sep)) throw new Error("Asset path escapes library");
  return p;
}
function licenseEvidence(files) {
  for (const file of files.filter(f => /(?:licen[cs]e|readme|copyright)[^/\\]*\.(?:txt|md)$/i.test(path.basename(f)))) {
    const text = fs.readFileSync(file, "utf8");
    if (/\bCC0\b|Creative Commons Zero|creativecommons\.org\/publicdomain\/zero/i.test(text)) return { file: path.basename(file), text: text.slice(0, 12000) };
  }
  throw new Error("No explicit CC0 license evidence in this pack");
}
function putPack(catalog, root, id, meta, incoming, dir) {
  const count = KINDS.reduce((n, kind) => n + Object.keys(incoming[kind] || {}).length, 0);
  if (!count) return false;
  const target = safePath(root, id);
  fs.rmSync(target, { recursive: true, force: true });
  fs.renameSync(dir, target);
  const pack = { ...meta };
  for (const kind of KINDS) {
    for (const key of Object.keys(catalog[kind])) if (key.startsWith(id + "/")) delete catalog[kind][key];
    Object.assign(catalog[kind], incoming[kind] || {});
    pack[kind] = Object.keys(incoming[kind] || {}).length;
  }
  catalog.packs[id] = pack;
  return true;
}
module.exports = { KINDS, emptyCatalog, normalizeCatalog, safePath, licenseEvidence, putPack };