"use strict";
// Static checks on code written by Claude for an open game. The content-security policy is the real wall
// (games cannot reach the network at all); this catches mistakes early with messages Claude can act on.
const vm = require("vm");
const LIMITS = { js: 50000000, css: 120000, html: 40000 }; // games are many files and Claude reads only the ones it changes, so this is just a sanity bound
const FONT_HOSTS = /^https?:\/\/(fonts\.googleapis\.com|fonts\.gstatic\.com)/;
const RULES = [
  [/\bfetch\s*\(/, "network calls are blocked: games run fully offline"],
  [/\b(XMLHttpRequest|WebSocket|EventSource|sendBeacon|RTCPeerConnection)\b/, "network APIs are blocked: games run fully offline"],
  [/\beval\s*\(|\bnew\s+Function\b|\b(setTimeout|setInterval)\s*\(\s*["'`]/, "running code from strings is blocked; pass real functions instead"],
  [/\bimport\s*\(|\bimportScripts\b|\brequire\s*\(|^\s*import\s.+from\s/, "modules and imports are not available; everything is in this one script (Kit, Studio, THREE and Sailor3D are already loaded as globals)"],
  [/document\.cookie|\b(localStorage|sessionStorage|indexedDB)\b/, "use Kit.store(key).get() and .set(obj) for saving, not browser storage directly"],
  [/\bwindow\.(top|parent)\b|\bpostMessage\b|\bparent\.postMessage/, "talking to the page around the game is not allowed (use Kit.bridge.track for analytics)"],
  [/\b(alert|confirm|prompt)\s*\(/, "browser dialogs are blocked; use Kit.modal and Kit.toast"],
  [/document\.write\b/, "document.write is not allowed"],
  [/\bnew\s+(Shared)?Worker\b|navigator\.serviceWorker/, "workers are blocked"]
];
function lint(files) {
  const errors = [], js = files.js || "", css = files.css || "", html = files.html || "";
  if (!js.trim()) return ["game.js is empty"];
  Object.keys(LIMITS).forEach(k => { const v = files[k] || ""; if (v.length > LIMITS[k]) errors.push(k + " is " + v.length + " characters; the limit is " + LIMITS[k] + ". Simplify or generate repeated content with loops"); });
  try { new vm.Script(js, { filename: "game.js" }); }
  catch (e) { const m = String(e.stack || "").match(/game\.js:(\d+)/); errors.push("JavaScript syntax error" + (m ? " in game.js line " + m[1] : "") + ": " + e.message); return errors; }
  js.split("\n").forEach((line, i) => {
    const code = line.replace(/(^|[^:"'`\\])\/\/.*$/, "$1");
    RULES.forEach(([re, msg]) => { if (re.test(code) && errors.length < 12) errors.push("game.js line " + (i + 1) + ": " + msg); });
  });
  [["game.js", js], ["style.css", css], ["body.html", html]].forEach(([name, text]) => {
    (text.match(/https?:\/\/[^\s"'`)]+/g) || []).forEach(u => { if (!FONT_HOSTS.test(u) && errors.length < 12) errors.push(name + ": external URL " + u.slice(0, 60) + " is not allowed. Everything must be self-contained (draw with canvas, SVG, CSS or Sailor3D)"); });
  });
  if (/@import/i.test(css)) errors.push("style.css: @import is not allowed");
  if (/<(script|link|iframe|object|embed)\b/i.test(html)) errors.push("body.html: script, link, iframe, object and embed tags are not allowed. Put code in game.js and styles in style.css");
  return errors;
}
module.exports = { lint, LIMITS };
