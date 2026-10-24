"use strict";
// A game is many named files. They are stored joined in game.js, each starting with a "// @file <path>" line, so the
// browser, storage and every older version keep working unchanged. Claude only ever reads the files it needs, so a game
// has no size ceiling: the conversation holds an index of the files plus the few being changed, never the whole game.
const MARK = /^\/\/ @file ([^\s]+)\s*$/;
const HEADER = /^\s*\/\/ ?==\s*(.{3,110}?)\s*==\s*$/;
const PER_FILE = 450; // lines per file when an older single-file game is split up

const slug = s => String(s).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 40) || "part";
const cleanPath = p => { const s = String(p || "").trim().replace(/^\/+/, "").replace(/[^A-Za-z0-9._\/-]/g, "-"); return /\.js$/.test(s) ? s : s + ".js"; };
const lines = s => (String(s || "").match(/\n/g) || []).length + (s && !String(s).endsWith("\n") ? 1 : 0);

// Older single-file games are split at their section headers into files of a few hundred lines. The code is unchanged.
function splitLegacy(js) {
  const rows = String(js || "").split("\n"), out = [], used = new Set();
  let cur = null;
  const name = h => { let n = cleanPath(slug(h)); let k = 2; while (used.has(n)) n = cleanPath(slug(h) + "-" + k++); used.add(n); return n; };
  rows.forEach((row, i) => {
    const h = row.match(HEADER);
    if (!cur || (h && cur.rows.length >= PER_FILE / 3) || cur.rows.length >= PER_FILE * 2) {
      cur = { path: name(h ? h[1] : out.length ? "part-" + (out.length + 1) : "main"), rows: [] }; out.push(cur);
    }
    cur.rows.push(row);
  });
  return out.map(m => ({ path: m.path, code: m.rows.join("\n") })).filter(m => m.code.trim() || out.length === 1);
}

function split(js) {
  const s = String(js || "");
  if (!s.split("\n").some(r => MARK.test(r))) return s.trim() ? splitLegacy(s) : [];
  const out = []; let cur = null;
  s.split("\n").forEach(row => {
    const m = row.match(MARK);
    if (m) { cur = { path: m[1], rows: [] }; out.push(cur); }
    else if (cur) cur.rows.push(row);
    else if (row.trim()) { cur = { path: "main.js", rows: [row] }; out.push(cur); }
  });
  return out.map(m => ({ path: m.path, code: m.rows.join("\n").replace(/\n+$/, "") }));
}
const join = mods => mods.map(m => "// @file " + m.path + "\n" + String(m.code || "").replace(/\n+$/, "")).join("\n") + "\n";

// Writes (creates or fully replaces) files and deletes files. New files go before `before` or at the end.
function write(js, input) {
  const mods = split(js), errors = [];
  (input.files || []).forEach(f => {
    if (!f || typeof f.code !== "string") { errors.push("each file needs a path and its code"); return; }
    const path = cleanPath(f.path), i = mods.findIndex(m => m.path === path);
    // append: continue a file that was cut off at the end of an earlier answer, exactly where it stopped.
    if (i >= 0 && f.append) mods[i].code = mods[i].code + (mods[i].code && !mods[i].code.endsWith("\n") ? "\n" : "") + f.code;
    else if (i >= 0) mods[i].code = f.code;
    else {
      const b = f.before ? mods.findIndex(m => m.path === cleanPath(f.before)) : -1;
      if (b >= 0) mods.splice(b, 0, { path, code: f.code }); else mods.push({ path, code: f.code });
    }
  });
  const written = new Set((input.files || []).filter(f => f && f.path).map(f => cleanPath(f.path)));
  (input.delete || []).forEach(p => { const k = cleanPath(p); if (written.has(k)) return; const i = mods.findIndex(m => m.path === k); if (i >= 0) mods.splice(i, 1); else errors.push("delete: there is no file " + p); });
  return { js: join(mods), errors };
}
// Appends code to a file (continuing a file that was too long for one answer).
function append(js, path, code) {
  const mods = split(js); let m = mods.find(x => x.path === cleanPath(path));
  if (!m) { m = { path: cleanPath(path || "main.js"), code: "" }; mods.push(m); }
  m.code = m.code + (m.code && !m.code.endsWith("\n") ? "\n" : "") + code;
  return join(mods);
}
function get(js, path) { const m = split(js).find(x => x.path === cleanPath(path)); return m ? m.code : null; }
function set(js, path, code) { const mods = split(js), m = mods.find(x => x.path === cleanPath(path)); if (!m) return null; m.code = code; return join(mods); }

// The table of contents Claude sees instead of the whole game.
function index(js) {
  const mods = split(js);
  return mods.map((m, i) => {
    const hs = m.code.split("\n").map(r => r.match(HEADER)).filter(Boolean).map(h => h[1]).slice(0, 6);
    return (i + 1) + ". " + m.path + " (" + lines(m.code) + " lines)" + (hs.length ? ": " + hs.join(" | ") : "");
  }).join("\n") || "(no files yet)";
}
const show = (path, code) => "--- " + path + " ---\n" + code;
// Turns "game.js line 1234" (a line in the joined script) into "city.js line 12".
function locate(js, text) {
  const rows = String(js || "").split("\n"), starts = [];
  rows.forEach((r, i) => { const m = r.match(MARK); if (m) starts.push({ path: m[1], at: i + 1 }); });
  if (!starts.length) return text;
  return String(text).replace(/game\.js(?::| line )(\d+)/g, (all, n) => {
    n = Number(n); let s = null; starts.forEach(x => { if (x.at < n) s = x; });
    return s ? s.path + " line " + (n - s.at) : all;
  });
}
const total = js => lines(js);

module.exports = { split, join, write, append, get, set, index, show, locate, cleanPath, lines, total, MARK };
