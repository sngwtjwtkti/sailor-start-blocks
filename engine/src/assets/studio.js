"use strict";
// The asset loop. Claude writes SVG or model code, Sailor renders it, measures it, shows Claude its own render,
// and Claude fixes what is wrong. Only assets that pass every check and the art-director review are returned.
const { validateSvg } = require("./svg.js");
const { renderSvg, render3d } = require("./render.js");
const { check2d, check3d } = require("./checks.js");

const PASS = 7;           // every review score must reach this
const VIEWS_QA = ["three-quarter", "side", "front", "top"];

const paletteOf = spec => { const p = spec.theme.palette; return { c1: p.art1, c2: p.art2, c3: p.art3, ink: p.ink, bg: p.bg, accent: p.accent, surface: p.surface }; };
const markup3d = png => '<image href="' + png + '" x="0" y="0" width="64" height="64"/>';
const nsOf = key => "k" + key.slice(0, 8);

async function make2d({ brief, palette, setting, claude, browser, key, log, rounds, usage }) {
  let prev = null, problems = [], best = null;
  for (let r = 1; r <= rounds; r++) {
    const out = claude.track(await claude.drawSvg({ brief, palette, setting, prev, problems }), usage);
    const v = validateSvg(out.svg, nsOf(key));
    if (!v.ok) { problems = v.errors; prev = { svg: out.svg, images: [] }; log.info("asset 2d round", r, "invalid:", v.errors[0]); continue; }
    let renders;
    try { renders = await renderSvg(browser, v.svg, palette, { sizes: [256, 48, 24], bg: palette.bg }); }
    catch (e) { problems = [e.message]; prev = { svg: out.svg, images: [] }; continue; }
    const images = [{ label: "Your drawing at full size on the game background:", png: renders[0].onBg }, { label: "The same drawing at 48 pixels:", png: renders[1].onBg }];
    const chk = check2d(renders, { bg: palette.bg });
    prev = { svg: out.svg, images };
    if (!chk.pass) { problems = chk.failures; log.info("asset 2d round", r, "checks:", chk.failures[0]); if (!best) best = { weak: true, v, renders, chk, scores: null }; continue; }
    const rev = claude.track(await claude.reviewAsset({ kind: "2d", brief, images, metrics: chk.metrics }), usage);
    const min = Math.min(...Object.values(rev.scores));
    const cand = { v, renders, chk, scores: rev.scores, min, rounds: r };
    if (!best || best.weak || min > best.min) best = cand;
    if (min >= PASS && !rev.blocking_issues.length) return { ok: true, kind: "2d", markup: v.svg, preview: renders[0].png, qa: { rounds: r, scores: rev.scores, metrics: chk.metrics } };
    problems = rev.blocking_issues.map(i => i.problem + " Fix: " + i.fix); Object.entries(rev.scores).forEach(([k, s]) => { if (s < PASS) problems.push(k + " scored " + s + "/10"); });
  }
  if (best && !best.weak && best.min >= 6) return { ok: true, kind: "2d", markup: best.v.svg, preview: best.renders[0].png, qa: { rounds, scores: best.scores, metrics: best.chk.metrics, note: "accepted at the quality floor" } };
  return { ok: false, reason: (problems[0] || "did not reach the quality bar") };
}

async function make3d({ brief, palette, setting, claude, browser, log, rounds, usage }) {
  let prev = null, problems = [], best = null;
  for (let r = 1; r <= rounds; r++) {
    const out = claude.track(await claude.drawModel({ brief, palette, setting, prev, problems }), usage);
    const views = [out.view].concat(VIEWS_QA.filter(v => v !== out.view));
    let res;
    try { res = await render3d(browser, out.code, palette, { views, size: 256, bg: palette.bg }); }
    catch (e) { res = { error: e.message }; }
    if (res.error) { problems = [res.error]; prev = { code: out.code, images: [] }; log.info("asset 3d round", r, "error:", res.error.slice(0, 120)); continue; }
    const images = res.views.map(v => ({ label: "Your model, " + v.view + " view, on the game background:", png: v.onBg }));
    const chk = check3d(res, { bg: palette.bg });
    prev = { code: out.code, images };
    if (!chk.pass) { problems = chk.failures; log.info("asset 3d round", r, "checks:", chk.failures[0]); continue; }
    const rev = claude.track(await claude.reviewAsset({ kind: "3d", brief, images, metrics: chk.metrics }), usage);
    const min = Math.min(...Object.values(rev.scores));
    const cand = { code: out.code, view: out.view, res, chk, scores: rev.scores, min, rounds: r };
    if (!best || min > best.min) best = cand;
    const done = c => ({ ok: true, kind: "3d", code: c.code, view: c.view, png: c.res.views[0].png, markup: markup3d(c.res.views[0].png), preview: c.res.views[0].png, qa: { rounds: c.rounds, scores: c.scores, metrics: c.chk.metrics } });
    if (min >= PASS && !rev.blocking_issues.length) return done(cand);
    problems = rev.blocking_issues.map(i => i.problem + " Fix: " + i.fix); Object.entries(rev.scores).forEach(([k, s]) => { if (s < PASS) problems.push(k + " scored " + s + "/10"); });
  }
  if (best && best.min >= 6) { const d = { ok: true, kind: "3d", code: best.code, view: best.view, png: best.res.views[0].png, markup: markup3d(best.res.views[0].png), preview: best.res.views[0].png, qa: { rounds, scores: best.scores, metrics: best.chk.metrics, note: "accepted at the quality floor" } }; return d; }
  return { ok: false, reason: (problems[0] || "did not reach the quality bar") };
}

// Re-render stored model code in a new palette (reusing a library model costs no Claude calls).
async function recolor3d({ code, view, palette, browser }) {
  const res = await render3d(browser, code, palette, { views: [view || "three-quarter"], size: 256, bg: palette.bg });
  if (res.error) throw new Error(res.error);
  return { png: res.views[0].png, markup: markup3d(res.views[0].png) };
}

async function makeAsset(o) {
  const rounds = o.rounds || Number(process.env.SAILOR_ASSET_ROUNDS || 3), usage = o.usage || { input_tokens: 0, output_tokens: 0 };
  const args = Object.assign({ log: { info() {}, warn() {} } }, o, { rounds, usage });
  const claude = Object.assign({}, o.claude, { track: (r, u) => { u.input_tokens += r.usage.input_tokens || 0; u.output_tokens += r.usage.output_tokens || 0; return r.input; } });
  args.claude = claude;
  const t0 = Date.now();
  const res = o.kind === "3d" ? await make3d(args) : await make2d(args);
  res.seconds = Math.round((Date.now() - t0) / 1000); res.usage = usage;
  return res;
}

module.exports = { makeAsset, recolor3d, paletteOf, markup3d, PASS };
