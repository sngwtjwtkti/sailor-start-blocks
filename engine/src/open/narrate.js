"use strict";
// Live status sentences built only from what Claude is already writing and what the playtest is already doing.
// No extra model calls: every sentence is read from the streamed code, the playtest steps and the test results.
const human = id => String(id).replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/[_$]+/g, " ").toLowerCase().trim();
const clip = (s, n) => { s = String(s || "").replace(/\s+/g, " ").trim(); return s.length > n ? s.slice(0, n - 1).trim() + "…" : s; };
const fmt = n => n.toLocaleString("en-US");
// Claude starts every section of game.js with "// == Section: what it does ==". Inside streamed JSON newlines are "\n".
const HEADER = /\/\/ ?==\s*([^=\\\n]{3,110}?)\s*==/g;
const DEF = /(?:function\s+([A-Za-z_$][\w$]{2,})\s*\(|class\s+([A-Z][\w$]{2,})|(?:const|let)\s+([A-Za-z_$][\w$]{3,})\s*=\s*(?:\([^)]*\)|[A-Za-z_$][\w$]*)\s*=>)/g;
const last = (re, s) => { let m, out = null; re.lastIndex = 0; while ((m = re.exec(s))) out = m; return out; };

// Partial tool input JSON while Claude writes new code (submit_game / add_code).
function codeLine(partial, partNo, baseLines) {
  const s = String(partial || "");
  const lines = (baseLines || 0) + (s.match(/\\n/g) || []).length;
  const tail = s.slice(-6000);
  const h = last(HEADER, s), d = last(DEF, tail);
  const where = partNo > 1 ? "part " + partNo + ", " : "";
  const count = " (" + where + fmt(lines) + (lines === 1 ? " line" : " lines") + " so far)";
  if (h && d) return "Writing " + clip(h[1], 90) + ": now on " + human(d[1] || d[2] || d[3]) + count;
  if (h) return "Writing " + clip(h[1], 110) + count;
  if (d) return "Writing " + human(d[1] || d[2] || d[3]) + count;
  if (/"playtest"/.test(tail)) return "Writing the playtest Sailor will play in a real browser" + count;
  if (/"theme"/.test(s) && lines < 3) return "Choosing the palette, font and look of the game";
  return "Planning the code structure" + count;
}

// Partial edit_game JSON: which fix Claude is writing right now.
function editLine(partial) {
  const s = String(partial || "");
  const n = (s.match(/"find"\s*:/g) || []).length;
  if (!n) return /"playtest"/.test(s) ? "Rewriting the playtest to cover the change" : "Working out exactly which lines to change";
  const h = last(HEADER, s), d = last(DEF, s.slice(-4000));
  const what = h ? clip(h[1], 80) : d ? human(d[1] || d[2] || d[3]) : "";
  return "Writing fix " + n + (what ? ": " + what : "");
}

// One playtest step, described the way a person would play it.
function playtestLine(i, n, s, label) {
  const at = (x, y) => (x <= 1 && y <= 1) ? (y < 0.34 ? "the top" : y > 0.66 ? "the bottom" : "the middle") + " of the screen" : "(" + Math.round(x) + ", " + Math.round(y) + ")";
  const act = s.msg ? clip(s.msg, 90)
    : s.do === "tap" ? "tapping " + at(s.x, s.y)
    : s.do === "swipe" ? "swiping " + (Math.abs((s.y2 || 0) - (s.y || 0)) > Math.abs((s.x2 || 0) - (s.x || 0)) ? ((s.y2 > s.y) ? "down" : "up") : ((s.x2 > s.x) ? "right" : "left"))
    : s.do === "key" ? "pressing " + s.key
    : s.do === "hold" ? "holding " + s.key + " for " + (s.ms || 400) + "ms"
    : s.do === "click" ? "pressing the \"" + clip(s.text, 30) + "\" button"
    : s.do === "act" ? "triggering " + human(s.name || "an action")
    : s.do === "shot" ? "taking a screenshot of " + human(s.name || "the screen")
    : s.do === "assert" ? "checking " + clip(s.expr, 70)
    : "letting the game run for " + ((s.ms || 300) / 1000) + "s";
  return "Playtest step " + (i + 1) + " of " + n + (label ? " " + label : "") + ": " + act;
}

function fixLine(round, issues) {
  const list = (issues || []).filter(Boolean);
  if (!list.length) return "Round " + round + ": improving what the review found";
  return "Round " + round + ": fixing \"" + clip(list[0], 110) + "\"" + (list.length > 1 ? " and " + (list.length - 1) + " more" : "");
}

module.exports = { codeLine, editLine, playtestLine, fixLine, human };
