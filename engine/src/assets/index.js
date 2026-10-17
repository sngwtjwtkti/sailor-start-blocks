"use strict";
// Gets custom art for a game: reuse from the library when possible, otherwise run the studio loop.
const { makeAsset, recolor3d, paletteOf } = require("./studio.js");
const { createLibrary, keyFor } = require("./library.js");

const MAX_ITEMS = 4, CONCURRENCY = 2;
const enabled = () => process.env.SAILOR_CUSTOM_ART !== "off";

async function pool(items, n, fn) { const out = new Array(items.length); let i = 0; await Promise.all(Array.from({ length: Math.min(n, items.length) }, async () => { while (i < items.length) { const k = i++; out[k] = await fn(items[k], k); } })); return out; }

// Returns { art: {iconId: svgFragment}, meta: [...] }. Never throws: any asset that cannot reach the bar falls back to the built-in kit icon.
async function prepareArt({ spec, claude, browser, db, log = console, onProgress, memo }) {
  const items = (spec.customArt || []).slice(0, MAX_ITEMS);
  if (!enabled() || !items.length) return { art: {}, meta: [] };
  const lib = db ? createLibrary(db) : null, palette = paletteOf(spec), art = {}, meta = [], cache = memo || new Map(), usage = { input_tokens: 0, output_tokens: 0 };
  let done = 0;
  await pool(items, CONCURRENCY, async item => {
    const key = keyFor(item.kind, item.brief), ck = key + "|" + (item.kind === "3d" ? JSON.stringify(palette) : "");
    try {
      let res = cache.get(ck);
      if (!res) {
        const hit = lib ? await lib.get(key).catch(() => null) : null;
        if (hit && item.kind === "2d" && hit.markup) res = { ok: true, kind: "2d", markup: hit.markup, fromLibrary: true };
        else if (hit && item.kind === "3d" && hit.code) { const r = await recolor3d({ code: hit.code, view: hit.view, palette, browser }); res = { ok: true, kind: "3d", markup: r.markup, fromLibrary: true }; }
        if (res && lib) lib.touch(key, hit.uses);
        if (!res) {
          res = await makeAsset({ kind: item.kind, brief: item.brief, palette, setting: spec.theme.setting, claude, browser, key, log });
          usage.input_tokens += res.usage.input_tokens; usage.output_tokens += res.usage.output_tokens;
          if (res.ok && lib) await lib.put({ key, kind: item.kind, brief: item.brief, markup: item.kind === "2d" ? res.markup : null, code: item.kind === "3d" ? res.code : null, view: item.kind === "3d" ? res.view : null, qa: res.qa, uses: 1 });
        }
        cache.set(ck, res);
      }
      if (res.ok) { art[item.icon] = res.markup; meta.push({ icon: item.icon, kind: item.kind, brief: item.brief, key, fromLibrary: !!res.fromLibrary, qa: res.qa || null }); }
      else log.warn("custom art skipped for", item.icon, "-", res.reason);
    } catch (e) { log.warn("custom art failed for", item.icon, "-", e.message); }
    done++; if (onProgress) onProgress(done, items.length);
  });
  return { art, meta, usage };
}
module.exports = { prepareArt, MAX_ITEMS };
