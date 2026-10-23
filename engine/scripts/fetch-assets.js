#!/usr/bin/env node
"use strict";
// Builds Sailor's asset library from free CC0 sources: every Kenney 3D kit and audio pack, every KayKit pack on
// GitHub, and the most-used Poly Haven textures. Runs at engine image build (and locally for tests).
// Output: library/assets/<pack>/<file> (self-contained .glb with textures embedded, .ogg, .jpg) + catalog.json.
// A source that fails is skipped, never fatal: the engine works with whatever packs arrived.
const fs = require("fs");
const path = require("path");
const os = require("os");
const { execFileSync } = require("child_process");

const OUT = path.join(__dirname, "..", "library", "assets");
const ONLY = (process.env.ASSET_PACKS || "").split(",").map(s => s.trim()).filter(Boolean); // optional subset for tests
const MAX_FILE = 1200 * 1024, MAX_RIGGED = 4500 * 1024; // keep games light on phones; animated heroes carry their clips
const UA = { "user-agent": "SailorAssetFetch/1.0 (+https://sailor.build)" };

const slug = s => String(s).toLowerCase().replace(/\.[a-z0-9]+$/, "").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
async function get(url, type = "text") {
  for (let i = 0; i < 3; i++) {
    try {
      const r = await fetch(url, { headers: UA, redirect: "follow" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      return type === "json" ? await r.json() : type === "buf" ? Buffer.from(await r.arrayBuffer()) : await r.text();
    } catch (e) { if (i === 2) throw e; await new Promise(r => setTimeout(r, 1500 * (i + 1))); }
  }
}
function walk(dir) { const o = []; for (const e of fs.readdirSync(dir, { withFileTypes: true })) { const p = path.join(dir, e.name); e.isDirectory() ? o.push(...walk(p)) : o.push(p); } return o; }
function unzip(buf) { const d = fs.mkdtempSync(path.join(os.tmpdir(), "sa-")); const z = path.join(d, "p.zip"); fs.writeFileSync(z, buf); execFileSync("unzip", ["-q", "-o", z, "-d", path.join(d, "x")]); return path.join(d, "x"); }

// ---- GLB: read, embed external textures, describe ----
function readGlb(b) {
  if (b.readUInt32LE(0) !== 0x46546c67) throw new Error("not glb");
  let off = 12, json = null, bin = Buffer.alloc(0);
  while (off < b.length) { const len = b.readUInt32LE(off), type = b.readUInt32LE(off + 4), data = b.subarray(off + 8, off + 8 + len); if (type === 0x4e4f534a) json = JSON.parse(data.toString("utf8")); else if (type === 0x004e4942) bin = Buffer.from(data); off += 8 + len; }
  return { json, bin };
}
function writeGlb(json, bin) {
  const pad = (b, c) => Buffer.concat([b, Buffer.alloc((4 - (b.length % 4)) % 4, c)]);
  const j = pad(Buffer.from(JSON.stringify(json)), 0x20), bn = pad(bin, 0);
  const h = Buffer.alloc(12); h.writeUInt32LE(0x46546c67, 0); h.writeUInt32LE(2, 4); h.writeUInt32LE(12 + 8 + j.length + (bn.length ? 8 + bn.length : 0), 8);
  const ch = (t, d) => { const x = Buffer.alloc(8); x.writeUInt32LE(d.length, 0); x.writeUInt32LE(t, 4); return Buffer.concat([x, d]); };
  return Buffer.concat([h, ch(0x4e4f534a, j), ...(bn.length ? [ch(0x004e4942, bn)] : [])]);
}
// .gltf + .bin files -> one in-memory GLB (buffers merged, offsets shifted).
function gltfToGlb(file) {
  const j = JSON.parse(fs.readFileSync(file, "utf8")); let bin = Buffer.alloc(0); const base = [];
  for (const b of j.buffers || []) {
    while (bin.length % 4) bin = Buffer.concat([bin, Buffer.alloc(1)]);
    base.push(bin.length);
    const data = b.uri && b.uri.startsWith("data:") ? Buffer.from(b.uri.split(",")[1], "base64") : fs.readFileSync(path.join(path.dirname(file), decodeURIComponent(b.uri)));
    bin = Buffer.concat([bin, data]);
  }
  for (const v of j.bufferViews || []) { v.byteOffset = (v.byteOffset || 0) + (base[v.buffer || 0] || 0); v.buffer = 0; }
  j.buffers = bin.length ? [{ byteLength: bin.length }] : [];
  return writeGlb(j, bin);
}
function embed(file) {
  const g = readGlb(/\.gltf$/i.test(file) ? gltfToGlb(file) : fs.readFileSync(file)), j = g.json; let bin = g.bin;
  for (const img of j.images || []) {
    if (!img.uri || img.uri.startsWith("data:")) continue;
    const cands = [path.join(path.dirname(file), decodeURIComponent(img.uri)), path.join(path.dirname(file), "..", decodeURIComponent(img.uri)), path.join(path.dirname(file), "Textures", path.basename(img.uri))];
    const src = cands.find(p => fs.existsSync(p)); if (!src) throw new Error("missing texture " + img.uri);
    const data = fs.readFileSync(src); while (bin.length % 4) bin = Buffer.concat([bin, Buffer.alloc(1)]);
    j.bufferViews = j.bufferViews || []; j.bufferViews.push({ buffer: 0, byteOffset: bin.length, byteLength: data.length });
    bin = Buffer.concat([bin, data]); img.bufferView = j.bufferViews.length - 1; img.mimeType = /\.jpe?g$/i.test(src) ? "image/jpeg" : "image/png"; delete img.uri;
  }
  if (j.buffers && j.buffers.length) j.buffers[0] = { byteLength: bin.length }; else if (bin.length) j.buffers = [{ byteLength: bin.length }];
  const box = [[Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]];
  for (const m of j.meshes || []) for (const p of m.primitives || []) { const a = j.accessors[p.attributes.POSITION]; if (a && a.min) for (let k = 0; k < 3; k++) { box[0][k] = Math.min(box[0][k], a.min[k]); box[1][k] = Math.max(box[1][k], a.max[k]); } }
  const size = box[0][0] === Infinity ? null : box[1].map((v, k) => +(v - box[0][k]).toFixed(2));
  return { glb: writeGlb(j, bin), anims: (j.animations || []).map(a => a.name).filter(Boolean), rigged: !!(j.skins && j.skins.length), size };
}

const catalog = { version: 1, generated: new Date().toISOString(), packs: {}, models: {}, sounds: {}, textures: {} };
function addPack(id, meta) { catalog.packs[id] = { ...meta, models: 0, sounds: 0, textures: 0 }; fs.mkdirSync(path.join(OUT, id), { recursive: true }); }
function addModel(pack, file) {
  try {
    const e = embed(file); if (e.glb.length > (e.rigged ? MAX_RIGGED : MAX_FILE)) return;
    const name = slug(path.basename(file)), id = pack + "/" + name; if (catalog.models[id]) return;
    fs.writeFileSync(path.join(OUT, pack, name + ".glb"), e.glb);
    catalog.models[id] = { file: pack + "/" + name + ".glb", bytes: e.glb.length, size: e.size, ...(e.rigged ? { rigged: true } : {}), ...(e.anims.length ? { anims: e.anims } : {}) };
    catalog.packs[pack].models++;
  } catch (_) { /* skip a broken model, keep the pack */ }
}
function addSound(pack, file) {
  const b = fs.readFileSync(file); if (b.length > MAX_FILE) return;
  const name = slug(path.basename(file)), id = pack + "/" + name; if (catalog.sounds[id]) return;
  fs.writeFileSync(path.join(OUT, pack, name + ".ogg"), b);
  catalog.sounds[id] = { file: pack + "/" + name + ".ogg", bytes: b.length }; catalog.packs[pack].sounds++;
}
const want = id => !ONLY.length || ONLY.some(o => id.includes(o));

async function kenney() {
  const list = [];
  for (const cat of ["3D", "Audio"]) for (let pg = 1; pg <= 8; pg++) {
    let h; try { h = await get("https://kenney.nl/assets/category:" + cat + (pg > 1 ? "/page:" + pg : "")); } catch (_) { break; }
    const found = [...h.matchAll(/href='https:\/\/kenney\.nl\/assets\/([a-z0-9-]+)'/g)].map(m => m[1]).filter((s, i, a) => a.indexOf(s) === i && !list.some(x => x.s === s));
    if (!found.length && pg > 1) break; found.forEach(s => list.push({ s, cat }));
  }
  for (const { s, cat } of list) {
    const id = "kenney-" + s; if (!want(id)) continue;
    try {
      const page = await get("https://kenney.nl/assets/" + s);
      const zip = (page.match(/https:\/\/kenney\.nl\/media\/pages\/assets\/[^"']+\.zip/) || [])[0]; if (!zip) continue;
      const dir = unzip(await get(zip, "buf")), files = walk(dir);
      addPack(id, { source: "Kenney", url: "https://kenney.nl/assets/" + s, license: "CC0", kind: cat === "Audio" ? "sound" : "model" });
      if (cat === "Audio") files.filter(f => /\.ogg$/i.test(f)).forEach(f => addSound(id, f));
      else { const glb = files.filter(f => /\.glb$/i.test(f)); const pref = glb.filter(f => /glb format/i.test(f)); (pref.length ? pref : glb).forEach(f => addModel(id, f)); }
      fs.rmSync(path.dirname(dir), { recursive: true, force: true });
      if (!catalog.packs[id].models && !catalog.packs[id].sounds) { delete catalog.packs[id]; fs.rmSync(path.join(OUT, id), { recursive: true, force: true }); }
      console.log(id, catalog.packs[id] ? (catalog.packs[id].models || catalog.packs[id].sounds) : 0);
    } catch (e) { console.warn("skip", id, e.message); }
  }
}

async function kaykit() {
  let repos = [];
  try { repos = await get("https://api.github.com/users/KayKit-Game-Assets/repos?per_page=100", "json"); } catch (e) { console.warn("skip kaykit", e.message); return; }
  for (const r of repos) {
    const id = "kaykit-" + slug(r.name.replace(/^KayKit-/i, "").replace(/-?\d+(\.\d+)*$/, "")); if (!want(id)) continue;
    try {
      const dir = unzip(await get("https://codeload.github.com/" + r.full_name + "/zip/refs/heads/" + (r.default_branch || "main"), "buf"));
      addPack(id, { source: "KayKit", url: r.html_url, license: "CC0", kind: "model" });
      const all = walk(dir), glb = all.filter(f => /\.glb$/i.test(f)); (glb.length ? glb : all.filter(f => /\.gltf$/i.test(f))).forEach(f => addModel(id, f));
      fs.rmSync(path.dirname(dir), { recursive: true, force: true });
      console.log(id, catalog.packs[id].models);
    } catch (e) { console.warn("skip", id, e.message); }
  }
}

async function polyhaven() {
  const id = "polyhaven-textures"; if (!want(id)) return;
  try {
    const all = await get("https://api.polyhaven.com/assets?t=textures", "json");
    const top = Object.entries(all).sort((a, b) => (b[1].download_count || 0) - (a[1].download_count || 0)).slice(0, Number(process.env.POLYHAVEN_COUNT || 60));
    addPack(id, { source: "Poly Haven", url: "https://polyhaven.com/textures", license: "CC0", kind: "texture" });
    for (const [key, a] of top) {
      try {
        const files = await get("https://api.polyhaven.com/files/" + key, "json");
        const u = files && files.Diffuse && files.Diffuse["1k"] && files.Diffuse["1k"].jpg && files.Diffuse["1k"].jpg.url; if (!u) continue;
        const b = await get(u, "buf"); if (b.length > MAX_FILE) continue;
        const name = slug(key); fs.writeFileSync(path.join(OUT, id, name + ".jpg"), b);
        catalog.textures[id + "/" + name] = { file: id + "/" + name + ".jpg", bytes: b.length, tags: (a.categories || []).slice(0, 4) }; catalog.packs[id].textures++;
      } catch (_) {}
    }
    console.log(id, catalog.packs[id].textures);
  } catch (e) { console.warn("skip", id, e.message); }
}

(async () => {
  fs.rmSync(OUT, { recursive: true, force: true }); fs.mkdirSync(OUT, { recursive: true });
  await kenney(); await kaykit(); await polyhaven();
  fs.writeFileSync(path.join(OUT, "catalog.json"), JSON.stringify(catalog));
  console.log("assets:", Object.keys(catalog.packs).length, "packs,", Object.keys(catalog.models).length, "models,", Object.keys(catalog.sounds).length, "sounds,", Object.keys(catalog.textures).length, "textures");
})().catch(e => { console.error(e); fs.mkdirSync(OUT, { recursive: true }); fs.writeFileSync(path.join(OUT, "catalog.json"), JSON.stringify(catalog)); });
