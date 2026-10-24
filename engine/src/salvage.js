"use strict";
// When Claude's answer is cut off mid-way, everything it already wrote was paid for and is kept: finished files, the
// game's details, and even the file that was cut (up to its last complete line). Only the rest of that one file is
// asked for again, so a cut-off answer is never regenerated from scratch.

// Returns the complete objects of the top-level array `key` in a truncated JSON text, plus the path of the cut item.
function completeItems(json, key) {
  const text = String(json || "");
  const at = text.search(new RegExp('"' + key + '"\\s*:\\s*\\['));
  if (at < 0) return { items: [], cut: "" };
  let i = text.indexOf("[", at) + 1, depth = 0, start = -1, inStr = false, esc = false;
  const items = [];
  for (; i < text.length; i++) {
    const c = text[i];
    if (inStr) { if (esc) esc = false; else if (c === "\\") esc = true; else if (c === '"') inStr = false; continue; }
    if (c === '"') { inStr = true; continue; }
    if (c === "{") { if (depth === 0) start = i; depth++; }
    else if (c === "}") { depth--; if (depth === 0 && start >= 0) { try { items.push(JSON.parse(text.slice(start, i + 1))); } catch (e) {} start = -1; } }
    else if (c === "]" && depth === 0) return { items, cut: "" };
  }
  const tail = start >= 0 ? text.slice(start) : "";
  const m = tail.match(/"(?:path|file)"\s*:\s*"([^"]{1,120})"/);
  return { items, cut: m ? m[1] : "" };
}

// Parses JSON that may end abruptly. Returns everything written so far; a string cut mid-way is returned as far as
// it got and reported in `cutString` (with the object that holds it), unfinished keys/numbers are dropped.
const CUT = Symbol("cut");
function parsePartial(json) {
  const s = String(json || ""); let i = 0, cutHolder = null, cutKey = null;
  const ws = () => { while (i < s.length && /\s/.test(s[i])) i++; };
  function str() {
    i++; let out = "";
    while (i < s.length) {
      const c = s[i];
      if (c === '"') { i++; return out; }
      if (c === "\\") {
        if (i + 1 >= s.length) break;
        const n = s[i + 1];
        if (n === "u") { if (i + 6 > s.length) break; out += String.fromCharCode(parseInt(s.slice(i + 2, i + 6), 16)); i += 6; continue; }
        out += ({ n: "\n", t: "\t", r: "\r", b: "\b", f: "\f" })[n] || n; i += 2; continue;
      }
      out += c; i++;
    }
    i = s.length; return { [CUT]: out };
  }
  function val(holder, key) {
    ws(); if (i >= s.length) return undefined;
    const c = s[i];
    if (c === '"') { const v = str(); if (v && v[CUT] !== undefined) { cutHolder = holder; cutKey = key; return v[CUT]; } return v; }
    if (c === "{") {
      i++; const o = {};
      for (;;) {
        ws(); if (i >= s.length) return o;
        if (s[i] === "}") { i++; return o; }
        if (s[i] === ",") { i++; continue; }
        if (s[i] !== '"') return o;
        const k = str(); if (typeof k !== "string") return o;
        ws(); if (s[i] !== ":") return o; i++;
        ws(); if (i >= s.length) return o;
        const v = val(o, k); if (v !== undefined) o[k] = v;
        if (i >= s.length) return o;
      }
    }
    if (c === "[") {
      i++; const a = [];
      for (;;) {
        ws(); if (i >= s.length) return a;
        if (s[i] === "]") { i++; return a; }
        if (s[i] === ",") { i++; continue; }
        const v = val(a, a.length); if (v !== undefined) a.push(v);
        if (i >= s.length) return a;
      }
    }
    const m = s.slice(i).match(/^(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null)/);
    if (!m || i + m[0].length >= s.length && /\d$/.test(m[0])) { i = s.length; return undefined; } // a number may still be growing
    i += m[0].length; return JSON.parse(m[0]);
  }
  const value = val(null, null);
  return { value, cutHolder, cutKey };
}

// A file whose code was cut mid-way is kept up to its last complete line.
function keepCutFile(file) {
  if (!file || typeof file.path !== "string" || typeof file.code !== "string") return null;
  const at = file.code.lastIndexOf("\n");
  if (at < 0) return null;
  const code = file.code.slice(0, at);
  if (!code.trim()) return null;
  const rows = code.split("\n");
  return { path: file.path, code, lines: rows.length, tail: rows.slice(-4).join("\n") };
}

// Splits a cut list of files into finished files and the one that was cut (kept up to its last full line).
function filesOf(list, parsed) {
  const files = [], arr = Array.isArray(list) ? list : [];
  let partial = null, cut = "";
  arr.forEach(f => {
    const isCut = parsed.cutHolder === f && parsed.cutKey === "code";
    const last = f === arr[arr.length - 1];
    if (isCut) { const k = keepCutFile(f); cut = f && f.path || ""; if (k) { partial = k; files.push({ path: k.path, code: k.code }); } return; }
    if (f && typeof f.path === "string" && typeof f.code === "string" && f.code.trim()) {
      // The last item may be cut right after its code string; it is complete only if its closing brace was seen.
      files.push(f.before ? { path: f.path, code: f.code, before: f.before } : { path: f.path, code: f.code, ...(f.append ? { append: true } : {}) });
    } else if (last && f && f.path) cut = f.path;
  });
  return { files, partial, cut };
}

// A cut-off write_files answer becomes a write_files of everything it finished (with more: true), or null.
function salvageWrite(partial) {
  if (!partial || partial.name !== "write_files") return null;
  const p = parsePartial(partial.json), v = p.value || {};
  const { files, partial: part, cut } = filesOf(v.files, p);
  if (!files.length) return null;
  const input = { files, more: true };
  if (typeof v.css === "string" && p.cutHolder !== v) input.css = v.css;
  if (typeof v.html === "string" && p.cutHolder !== v) input.html = v.html;
  return { use: { type: "tool_use", id: partial.id, name: "write_files", input }, cut, partial: part };
}

// A cut-off submit_game (a brand-new game) keeps its details and every file it wrote, and continues as a draft.
function salvageSubmit(partial) {
  if (!partial || partial.name !== "submit_game") return null;
  const p = parsePartial(partial.json), v = p.value || {};
  let { files, partial: part, cut } = filesOf(v.files, p);
  // Some answers put the whole game into game.files.js; that code is kept as a file too.
  const gf = v.game && v.game.files;
  if (!files.length && gf && typeof gf.js === "string") {
    const f = { path: "main.js", code: gf.js };
    if (p.cutHolder === gf && p.cutKey === "js") { const k = keepCutFile(f); if (k) { part = k; files = [{ path: k.path, code: k.code }]; cut = "main.js"; } }
    else if (gf.js.trim()) files = [f];
  }
  if (!files.length) return null;
  const input = {};
  ["title", "summary", "theme", "sound", "monetization"].forEach(k => { if (v[k] !== undefined && p.cutHolder !== v[k]) input[k] = v[k]; });
  const game = {};
  if (v.game && Array.isArray(v.game.playtest)) game.playtest = v.game.playtest.filter(s => s && typeof s === "object" && s.do);
  if (v.game && typeof v.game.controls === "string") game.controls = v.game.controls;
  if (gf && (typeof gf.css === "string" || typeof gf.html === "string")) game.files = { ...(typeof gf.css === "string" ? { css: gf.css } : {}), ...(typeof gf.html === "string" ? { html: gf.html } : {}) };
  input.game = game; input.files = files; input.more = true;
  return { use: { type: "tool_use", id: partial.id, name: "submit_game", input }, cut, partial: part };
}

// A cut-off edit_game answer keeps its finished edits; the cut edit's file is named so only it is redone.
function salvageEdits(partial) {
  if (!partial || partial.name !== "edit_game") return null;
  const { items, cut } = completeItems(partial.json, "edits");
  const edits = items.filter(e => e && typeof e.file === "string" && typeof e.find === "string" && e.find && typeof e.replace === "string");
  if (!edits.length) return null;
  return { use: { type: "tool_use", id: partial.id, name: "edit_game", input: { edits } }, cut };
}

// Any cut-off answer that still holds finished, usable work.
const salvage = partial => salvageWrite(partial) || salvageSubmit(partial) || salvageEdits(partial);

module.exports = { completeItems, parsePartial, salvageWrite, salvageSubmit, salvageEdits, salvage };
