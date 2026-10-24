"use strict";
// Assembles a prepared spec plus library modules into one self-contained HTML game.
const fs = require("fs");
const path = require("path");
const { ART, VERSION: ART_VERSION } = require("../library/shared/art.js");
const { FONTS, derivedColors } = require("./spec.js");

const LIB = path.join(__dirname, "..", "library");
const read = (...p) => fs.readFileSync(path.join(LIB, ...p), "utf8");
const KIT_JS = read("shared", "kit.js"), KIT_CSS = read("shared", "kit.css");
const FEEL_JS = read("shared", "feel.js"), FEEL_CSS = read("shared", "feel.css");
const cache = {};
function genreFiles(g) {
  if (cache[g]) return cache[g];
  const dir = path.join(LIB, "genres", g);
  const o = { css: fs.readFileSync(path.join(dir, "runtime.css"), "utf8"), js: fs.readFileSync(path.join(dir, "runtime.js"), "utf8"), logic: fs.existsSync(path.join(dir, "logic.js")) ? fs.readFileSync(path.join(dir, "logic.js"), "utf8") : "" };
  return (cache[g] = o);
}
const COMMON_MODULES = ["ui/mobile-shell@1.0.0", "audio/synth@1.0.0", "feel/uploaded@1.0.0", "bridge/native-revenuecat-analytics@1.0.0", "storage/save-system@1.0.0", "art/kit@" + ART_VERSION];

function esc(s) { return String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c])); }
function safeJSON(o) { return JSON.stringify(o).replace(/</g, "\\u003c").replace(/\u2028/g, "\\u2028").replace(/\u2029/g, "\\u2029"); }

function usedIcons(spec, extra) {
  const s = new Set(["star", "bolt", "chest", "gem", spec.theme.hero]);
  (function walk(o) {
    if (!o || typeof o !== "object") return;
    if (Array.isArray(o)) return o.forEach(walk);
    for (const k of Object.keys(o)) { if ((k === "icon" || k === "hero" || k === "faces") && typeof o[k] === "string") s.add(o[k]); else if (k === "icons" && Array.isArray(o[k])) o[k].forEach(x => typeof x === "string" && s.add(x)); else walk(o[k]); }
  })(spec);
  const art = {}; s.forEach(k => { if (ART[k]) art[k] = ART[k]; });
  if (extra) Object.keys(extra).forEach(k => { art[k] = extra[k]; });
  return art;
}


// Open games: the author's own files plus the kit and (when used) the 3D engine, inside a locked-down page.
// connect-src allows only in-page data:/blob: (the model loader decodes inlined assets that way); never the network.
const CSP = "default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'unsafe-inline' https://fonts.googleapis.com; font-src https://fonts.gstatic.com; img-src data: blob:; media-src data: blob:; connect-src data: blob:; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";
let S3D = null, STUDIO = null, PHYS = null;
const ASSETS = require("./asset-library.js");
// Published builds may talk to Sailor's game backend (players, saves, leaderboards) and nothing else.
const PUBLIC_KEY_DEFAULT = "sb_publishable_bdBx6s5Np7XzhOwOS9ZwRA_xDs0sv2I";
function backendFor(opts) {
  if (opts.qa || !opts.gameId || !process.env.SUPABASE_URL) return null;
  return { url: process.env.SUPABASE_URL.replace(/\/$/, ""), key: process.env.SAILOR_PUBLIC_KEY || process.env.SUPABASE_PUBLISHABLE_KEY || PUBLIC_KEY_DEFAULT, game: opts.gameId };
}
function apiTag(api) { return api ? "window.__SAILOR_API__=" + safeJSON(api) + ";" : ""; }
function assembleOpen(spec, opts = {}) {
  const p = spec.theme.palette, d = derivedColors(p), font = spec.theme.font, f = spec.game.files;
  S3D = S3D || read("shared", "sailor3d.js");
  const uses3d = /Sailor3D/.test(f.js);
  // Studio: the warm stylized mobile 3D chassis on three.js, inlined so games stay fully offline.
  const usesStudio = /\bStudio\.|\bnew\s+Studio\b/.test(f.js);
  if (usesStudio && !STUDIO) STUDIO = { three: read("vendor", "three.iife.js"), gltf: read("vendor", "three-gltf.iife.js"), js: read("shared", "studio.js"), css: read("shared", "studio.css") };
  // Real rigid-body physics (Rapier WASM), inlined only when the game asks for Studio.physics.
  const usesPhysics = usesStudio && /\bStudio\.physics\b/.test(f.js);
  if (usesPhysics && !PHYS) PHYS = read("vendor", "rapier.iife.js") + "\n" + read("shared", "physics.js");
  // Asset library: only the models/sounds/textures this game names are inlined (base64), so it stays offline.
  const lib = usesStudio ? ASSETS.inline(f.js) : null;
  const assetErrors = lib ? lib.missing.map(v => "Library asset " + v.id + ": " + v.reason + ". Choose a smaller available asset or remove its reference; do not rebuild unrelated game files.") : [];
  const libTag = lib && lib.count ? "<script>window.__SAILOR_ASSETS__=" + JSON.stringify(lib.data) + ";</script>\n<script>" + STUDIO.gltf + "</script>\n" : "";
  const vars = `:root{--bg:${p.bg};--surface:${p.surface};--ink:${p.ink};--muted:${d.muted};--line:${d.line};--accent:${p.accent};--accent-ink:${d.accentInk};--c1:${p.art1};--c2:${p.art2};--c3:${p.art3};--scene:${p.scene};--font:"${font}",ui-rounded,system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;color-scheme:light}`;
  const api = backendFor(opts);
  const csp = api ? CSP.replace("connect-src data: blob:", "connect-src data: blob: " + api.url) : CSP;
  const body = (f.html && f.html.trim()) ? f.html : '<div id="app"></div>';
  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, viewport-fit=cover">
<meta name="theme-color" content="${p.bg}">
<meta name="generator" content="Sailor engine (open builder)">
<title>${esc(spec.title)}</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=${FONTS[font]}&display=swap" rel="stylesheet">
<style>${vars}</style>
<style>${KIT_CSS}</style>
<style>${FEEL_CSS}</style>
${usesStudio ? "<style>" + STUDIO.css + "</style>\n" : ""}<style>${f.css || ""}</style>
</head>
<body>
${body}
<script>window.__SPEC__=${safeJSON(spec)};window.__ART__=${safeJSON(usedIcons(spec, opts.art))};window.__SAILOR_QA__=${opts.qa ? "true" : "false"};${apiTag(backendFor(opts))}</script>
<script>${KIT_JS}</script>
<script>${FEEL_JS}</script>
${uses3d ? "<script>" + S3D + "</script>\n" : ""}${usesStudio ? "<script>" + STUDIO.three + "</script>\n" + libTag + "<script>" + STUDIO.js + "</script>\n" + (usesPhysics ? "<script>" + PHYS + "</script>\n" : "") : ""}<script>${f.js}</script>
<script>Feel.attach(document.getElementById("app"));</script>
</body>
</html>`;
  return { html, assetErrors };
}

function assemble(spec, opts = {}) {
  if (spec.genre === "open") return assembleOpen(spec, opts);
  const genre = spec.genre || "idle";
  const p = spec.theme.palette, d = derivedColors(p), font = spec.theme.font;
  const g = genreFiles(genre);
  const vars = `:root{--bg:${p.bg};--surface:${p.surface};--ink:${p.ink};--muted:${d.muted};--line:${d.line};--accent:${p.accent};--accent-ink:${d.accentInk};--c1:${p.art1};--c2:${p.art2};--c3:${p.art3};--scene:${p.scene};--font:"${font}",ui-rounded,system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;color-scheme:light}`;
  const shared = (genre === "idle" ? "" : `<style>${KIT_CSS}</style>`) + `<style>${FEEL_CSS}</style>`;
  const kit = `<script>${KIT_JS}</script>\n<script>${FEEL_JS}</script>\n`;
  const logic = g.logic ? `<script>${g.logic}</script>\n` : "";
  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, viewport-fit=cover">
<meta name="theme-color" content="${p.bg}">
<meta name="generator" content="Sailor engine">
<title>${esc(spec.title)}</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=${FONTS[font]}&display=swap" rel="stylesheet">
<style>${vars}</style>
${shared}<style>${g.css}</style>
</head>
<body>
<div id="app"></div>
<script>window.__SPEC__=${safeJSON(spec)};window.__ART__=${safeJSON(usedIcons(spec, opts.art))};window.__SAILOR_QA__=${opts.qa ? "true" : "false"};${apiTag(backendFor(opts))}</script>
${kit}${logic}<script>${g.js}</script>
<script>Feel.attach(document.getElementById("app"));</script>
</body>
</html>`;
  return { html };
}
module.exports = { assemble, COMMON_MODULES };
