"use strict";
// Deterministic quality gates for generated assets. Every message is written so the artist can act on it.
const lumOf = rgb => { const f = c => { c /= 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); }; return 0.2126 * f(rgb[0]) + 0.7152 * f(rgb[1]) + 0.0722 * f(rgb[2]); };
const hexRgb = h => { const n = parseInt(h.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; };
const ratio = (a, b) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
const pct = x => Math.round(x * 100) + "%";

// st = measured stats of a transparent render; bg = the stage color the asset must read against.
function common(st, label, bg, f, w) {
  if (st.coverage < 0.1) f.push(label + ": the picture is too small or too thin (it fills " + pct(st.coverage) + " of the frame). Make shapes bolder and fill more of the canvas");
  if (st.coverage > 0.82) f.push(label + ": the picture is too crowded (it fills " + pct(st.coverage) + " of the frame). Leave breathing room around it");
  if (st.edgePx > 0) f.push(label + ": the art touches or is cut off by the edge of the frame. Keep everything at least 2 units inside the canvas");
  const w1 = st.bbox[2] - st.bbox[0], h1 = st.bbox[3] - st.bbox[1];
  if (Math.max(w1, h1) < 0.62) f.push(label + ": the art only spans " + pct(Math.max(w1, h1)) + " of the frame. Scale it up so the longest side is about 85%");
  if (Math.abs(st.cx - 0.5) > 0.14) f.push(label + ": the art sits off-center horizontally (center of mass at " + pct(st.cx) + " from the left)");
  if (st.lumStd < 0.05) f.push(label + ": the art is one flat tone. Add shading, highlights and a second or third color");
  const cr = ratio(lumOf(st.meanRGB), lumOf(hexRgb(bg)));
  if (cr < 1.35) f.push(label + ": the art blends into the background (contrast " + cr.toFixed(2) + ":1). Use darker or more saturated colors than the stage color " + bg);
  return { cr };
}

function check2d(renders, ctx) {
  const f = [], w = [], big = renders[0].stats, small = renders[renders.length - 1].stats, mid = renders[1].stats;
  const m = common(big, "at full size", ctx.bg, f, w);
  if (small.coverage < 0.07) f.push("at 24px the art almost disappears (" + pct(small.coverage) + " coverage). Thicken thin lines to at least 2.5 units and merge tiny details into bigger shapes");
  if (Math.abs(small.coverage - big.coverage) > 0.22) f.push("small sizes lose too much detail (coverage changes from " + pct(big.coverage) + " to " + pct(small.coverage) + " when shrunk). Use fewer, bolder shapes");
  if (mid.lumStd < 0.04) f.push("at 48px the art turns into a flat blob. Strengthen the contrast between the main shapes");
  return { pass: f.length === 0, failures: f, warnings: w, metrics: { coverage: +big.coverage.toFixed(3), contrast: +m.cr.toFixed(2), lumStd: +big.lumStd.toFixed(3), small: +small.coverage.toFixed(3) } };
}

function check3d(res, ctx) {
  const f = [], w = [];
  if (res.error) return { pass: false, failures: [res.error], warnings: [], metrics: {} };
  const main = res.views[0], MAXTRI = ctx.maxTris || 40000;
  const m = common(main.stats, "in the " + main.view + " view", ctx.bg, f, w);
  if (res.tris > MAXTRI) f.push("the model has " + res.tris + " triangles (limit " + MAXTRI + "). Lower seg values or merge tiny parts");
  if (res.ms > 9000) f.push("the model took " + Math.round(res.ms / 1000) + "s to build, which is too slow. Use fewer parts");
  const d = res.bounds.slice().sort((a, b) => a - b);
  if (d[0] / d[2] < 0.06 && !ctx.allowFlat) f.push("the model is paper-thin (" + res.bounds.join(" × ") + "). Give it real depth, or mark it as a flat sign");
  res.views.forEach(v => {
    if (v.view === main.view) return;
    if (v.stats.coverage < 0.04) f.push("the " + v.view + " view is nearly empty (" + pct(v.stats.coverage) + "). Parts may be missing or misplaced in that direction");
    if (v.stats.edgePx > 0) f.push("the " + v.view + " view is cut off at the frame edge");
  });
  return { pass: f.length === 0, failures: f, warnings: w, metrics: { coverage: +main.stats.coverage.toFixed(3), contrast: +m.cr.toFixed(2), lumStd: +main.stats.lumStd.toFixed(3), tris: res.tris, ms: res.ms } };
}

module.exports = { check2d, check3d, lumOf, ratio };
