"use strict";
// The open builder loop. A game is many named files (src/open/files.js). Claude writes them across as many answers as the
// game needs, then Sailor lints it, runs it in a real browser, plays the playtest Claude wrote, measures it, and an art
// director reviews it. Claude gets the exact results plus an index of the files and opens only the files it needs
// (read_files), then fixes them with small targeted edits (edit_game). Nothing ever holds the whole game in one answer
// or in the conversation, so a game has no size ceiling.
const { OPEN_BUILDER } = require("./prompts.js");
const { assemble } = require("../assemble.js");
const open = require("../genres/open.js");
const N = require("./narrate.js");
const F = require("./files.js");
const ASSETS = require("../asset-library.js");

const MORE = { type: "boolean", description: "true if more files (or more of a file) follow in the next answer; false when the game is complete." };
const FILES = { type: "array", description: "Game files in load order, each a few hundred lines with one clear responsibility (e.g. engine/input.js, world/city.js, hero/swing.js, missions/robbery.js, ui/hud.js, main.js). All files share one global scope and run in order.",
  items: { type: "object", required: ["path", "code"], properties: {
    path: { type: "string", description: "File path ending in .js, e.g. world/city.js" },
    code: { type: "string", description: "The complete content of this file." },
    before: { type: "string", description: "Optional: for a NEW file, the path of an existing file it must load before. New files load last otherwise." },
    append: { type: "boolean", description: "Optional: true to continue an existing file exactly where it ends (used when Sailor tells you a file was cut off). code is then only the rest of that file." } } } };
const baseGame = open.schema.properties.game;
const submitSchema = JSON.parse(JSON.stringify(open.schema));
submitSchema.required = submitSchema.required.concat(["files", "more"]);
submitSchema.properties.files = FILES; submitSchema.properties.more = MORE;
submitSchema.properties.game = { type: "object", required: ["playtest"], properties: { files: { type: "object", properties: { css: { type: "string" }, html: { type: "string" } } }, playtest: baseGame.properties.playtest, controls: baseGame.properties.controls } };
const SUBMIT_TOOL = { name: "submit_game", description: "Start a brand-new game: title, summary, theme, sound, monetization, the playtest, optional css/html, and its first files. Set more: true and keep sending files with write_files until the game is complete. Only for the first version of a brand-new game.", input_schema: submitSchema };
const WRITE_TOOL = { name: "write_files", description: "Create new files or fully replace existing ones (and optionally delete files). Use it to keep writing a new game file by file, to add new systems to a game, or to rewrite a file almost entirely. Prefer edit_game for changes inside existing files.",
  input_schema: { type: "object", required: ["files", "more"], properties: { files: FILES, delete: { type: "array", items: { type: "string" }, description: "Paths of files to remove." }, css: { type: "string", description: "Optional: full new style.css." }, html: { type: "string", description: "Optional: full new body.html." }, more: MORE } } };
// Older checkpoints may still be mid-way through a single-file game written with add_code.
const ADD_TOOL = { name: "add_code", description: "Legacy: continue the last file exactly where it ended. Prefer write_files.",
  input_schema: { type: "object", required: ["js", "more"], properties: { js: { type: "string" }, css: { type: "string" }, html: { type: "string" }, more: MORE } } };
const READ_TOOL = { name: "read_files", description: "Open game files to read their exact current code before editing them. Free: it does not use a test round. Open only what you need.",
  input_schema: { type: "object", required: ["paths"], properties: { paths: { type: "array", maxItems: 12, items: { type: "string" }, description: "File paths from the index, or css / html." } } } };
const playtestSchema = baseGame.properties.playtest;
const EDIT_TOOL = {
  name: "edit_game",
  description: "Change the current game with exact find-and-replace edits inside files. Each find must be copied exactly from the file's current code (open it with read_files first) and match exactly one place in that file. Only send what changes.",
  input_schema: {
    type: "object", required: ["edits"],
    properties: {
      edits: { type: "array", maxItems: 60, items: { type: "object", required: ["file", "find", "replace"], properties: {
        file: { type: "string", description: "A file path from the index (e.g. hero/swing.js), or css, or html." },
        find: { type: "string", description: "Exact existing text (a few full lines, enough to be unique in that file)." },
        replace: { type: "string", description: "The new text that replaces it." } } } },
      replace_files: { type: "object", description: "Rare: full new css or html. For JavaScript files use write_files.", properties: { css: { type: "string" }, html: { type: "string" } } },
      playtest: Object.assign({}, playtestSchema, { description: "Optional: the complete new playtest, only if it needs to change." }),
      title: open.schema.properties.title, summary: open.schema.properties.summary,
      theme: open.schema.properties.theme, sound: open.schema.properties.sound, monetization: open.schema.properties.monetization
    }
  }
};
const PROJ = require("../project/submit.js");
const TOOLS = [PROJ.projectTool(), SUBMIT_TOOL, WRITE_TOOL, ADD_TOOL, EDIT_TOOL, READ_TOOL];
const PASS = 7;
const MAX_PARTS = Number(process.env.SAILOR_MAX_PARTS || 200); // a runaway guard on answers per build, not a size limit
const MAX_READS = 6;     // read_files answers per round before Claude must act
const SMALL = 60000;     // games up to this size are shown in full; bigger ones as an index plus the files that matter
const MAX_CUTS = Number(process.env.SAILOR_MAX_CUTS || 2); // consecutive cut-off answers with nothing salvageable before pausing

class OpenBuildError extends Error { constructor(m) { super(m); this.userFacing = true; } }

const clean = s => { const r = JSON.parse(JSON.stringify(s)); delete r.id; delete r.genre; delete r.fit; return r; };
const marked = js => String(js || "").split("\n").some(r => F.MARK.test(r));
// Every game is kept as files; an older single-file game is split at its section headers (the code itself is unchanged).
function asFiles(raw) { if (!raw || !raw.game || !raw.game.files) return raw; const r = JSON.parse(JSON.stringify(raw)); if (!marked(r.game.files.js)) r.game.files.js = F.join(F.split(r.game.files.js)); return r; }
const paths = js => F.split(js).map(m => m.path);

// What Claude sees of the game: the index of every file, then the full code of the files that matter right now.
function view(raw, focus, label) {
  const proj = require("../godot-build.js").projectFor(raw.game.files.js);
  if (proj) return [label || "CURRENT GAME", "CURRENT GAMEPROJECT (Godot). Change the game by sending submit_project with the complete updated project:", JSON.stringify(proj), "--- playtest ---\n" + JSON.stringify(raw.game.playtest)].join("\n");
  if (!/^CURRENT CODE/.test(label || "")) label = (label || "THE GAME") + " (an older game written as code; rebuild it as a GameProject with submit_project, keeping its idea, content and features)";
  const js = raw.game.files.js, mods = F.split(js), all = js.length <= SMALL;
  const pick = all ? mods : mods.filter(m => (focus || []).includes(m.path));
  const L = [label || "CURRENT CODE", "GAME FILES (" + mods.length + " files, " + F.total(js).toLocaleString("en-US") + " lines; they load in this order):", F.index(js)];
  if (pick.length) L.push("", all ? "All files:" : "Files relevant right now (open any other file with read_files before editing it):", pick.map(m => F.show(m.path, m.code)).join("\n"));
  else L.push("", "Open the files you need with read_files before editing them.");
  L.push("--- css ---\n" + (raw.game.files.css || ""), "--- html ---\n" + (raw.game.files.html || ""), "--- playtest ---\n" + JSON.stringify(raw.game.playtest));
  return L.join("\n");
}
const snapshot = (raw, focus) => view(raw, focus, "CURRENT CODE (after your edits; copy find text from here)");
const mentioned = (raw, text) => paths(raw.game.files.js).filter(p => String(text).includes(p));

const opening = (prompt, request, prev) => prev
  ? "Here is the current game.\n\nOriginal idea: " + prompt + "\n\nTitle: " + prev.title + "\n" + view(prev, [], "THE GAME") +
    "\n\nThe person now asks: " + request + "\n\nApply this fully and visibly. Send submit_project with the complete updated GameProject, keep everything that works, and update the playtest if it needs to cover the change."
  : "The person's idea:\n\n" + prompt + (request ? "\n\nThey also said: " + request : "") + "\n\nBuild this game. Plan the mechanics, world and feel first, then send it as one complete GameProject with submit_project (engine godot-4), as rich as the game deserves. Make it a finished, polished game, not a demo.";

const stripMore = input => { const r = JSON.parse(JSON.stringify(input)); delete r.more; return r; };
// A new game from submit_game: its files are joined into game.js with file markers.
function fromSubmit(input) {
  const r = stripMore(input), list = r.files; delete r.files;
  r.game = r.game || {}; r.game.files = Object.assign({ css: "", html: "" }, r.game.files || {});
  if (Array.isArray(list) && list.length) { const w = F.write(r.game.files.js && marked(r.game.files.js) ? r.game.files.js : "", { files: list }); r.game.files.js = w.js; }
  else if (r.game.files.js && !marked(r.game.files.js)) r.game.files.js = F.join([{ path: "main.js", code: r.game.files.js }]);
  return r;
}
function writeFiles(cur, input) {
  const next = JSON.parse(JSON.stringify(cur)), f = next.game.files;
  const w = F.write(marked(f.js) ? f.js : F.join(F.split(f.js)), input);
  f.js = w.js; if (typeof input.css === "string") f.css = input.css; if (typeof input.html === "string") f.html = input.html;
  return { raw: next, errors: w.errors };
}
function appendPart(cur, input) {
  const next = JSON.parse(JSON.stringify(cur)), f = next.game.files;
  if (marked(f.js)) { const mods = F.split(f.js); f.js = F.append(f.js, mods.length ? mods[mods.length - 1].path : "main.js", input.js || ""); }
  else f.js = (f.js || "") + (f.js && !f.js.endsWith("\n") ? "\n" : "") + (input.js || "");
  if (input.css) f.css = (f.css || "") + "\n" + input.css;
  if (input.html) f.html = (f.html || "") + "\n" + input.html;
  return next;
}
function readFiles(cur, input) {
  const js = cur ? cur.game.files.js : "", out = [], missing = [];
  (input.paths || []).forEach(p => {
    const k = String(p).trim().toLowerCase();
    if (k === "css" || k === "style.css") out.push(F.show("css", cur ? cur.game.files.css || "" : ""));
    else if (k === "html" || k === "body.html") out.push(F.show("html", cur ? cur.game.files.html || "" : ""));
    else if (k.startsWith("assets/") && F.get(js, p) === null) { const l = ASSETS.listPack(k); if (l) out.push(l); else missing.push(p + " (asset packs: " + Object.keys(ASSETS.catalog().packs).join(", ") + ")"); }
    else { const c = F.get(js, p); if (c === null) missing.push(p); else out.push(F.show(F.cleanPath(p), c)); }
  });
  return "FILE CONTENTS (exact current code)\n" + out.join("\n") + (missing.length ? "\n\nNot found: " + missing.join(", ") + ". The files are:\n" + F.index(js) : "");
}
const count = (hay, needle) => { let n = 0, i = 0; while ((i = hay.indexOf(needle, i)) >= 0) { n++; i += needle.length; } return n; };
// Applies an edit_game answer. Returns the new raw submission, or the exact reasons it could not be applied.
function applyEdits(cur, input) {
  const next = JSON.parse(JSON.stringify(cur)), files = next.game.files, errors = [];
  const rf = input.replace_files || {};
  ["js", "css", "html"].forEach(k => { if (typeof rf[k] === "string") files[k] = rf[k]; });
  (input.edits || []).forEach((e, i) => {
    const label = "Edit " + (i + 1) + " (" + e.file + ")";
    let key = String(e.file || "").trim(), get, put;
    if (/^(css|style\.css)$/i.test(key)) { get = () => files.css || ""; put = v => { files.css = v; }; }
    else if (/^(html|body\.html)$/i.test(key)) { get = () => files.html || ""; put = v => { files.html = v; }; }
    else if (!marked(files.js)) { get = () => files.js || ""; put = v => { files.js = v; }; }
    else {
      const list = paths(files.js);
      if (key === "js" && list.length === 1) key = list[0];
      if (F.get(files.js, key) === null) { errors.push(label + ": there is no file " + JSON.stringify(e.file) + ". Use a path from the index: " + list.slice(0, 40).join(", ")); return; }
      get = () => F.get(files.js, key); put = v => { files.js = F.set(files.js, key, v); };
    }
    if (!e.find) { errors.push(label + ": find is empty. Copy a few exact lines from the current code."); return; }
    const text = get(), n = count(text, e.find);
    if (n === 0) errors.push(label + ": the find text was not found in that file. Open it with read_files and copy the text exactly, including spaces. It started with: " + JSON.stringify(e.find.slice(0, 80)));
    else if (n > 1) errors.push(label + ": the find text matches " + n + " places in that file. Include more surrounding lines so it matches exactly one.");
    else put(text.replace(e.find, () => e.replace));
  });
  if (Array.isArray(input.playtest) && input.playtest.length) next.game.playtest = input.playtest;
  ["title", "summary", "theme", "sound", "monetization"].forEach(k => { if (input[k] !== undefined) next[k] = input[k]; });
  return { raw: next, errors };
}

function qaReport(qa, round) {
  const n = qa.checks.length, good = qa.checks.filter(c => c.ok).length, L = [];
  L.push("ROUND " + round + " RESULT: " + (qa.passed ? "all automated checks passed" : qa.failures.length + " problem" + (qa.failures.length === 1 ? "" : "s") + " found") + " (" + good + " of " + n + " checks passed).");
  if (qa.failures.length) { L.push("PROBLEMS TO FIX:"); qa.failures.slice(0, 14).forEach((f, i) => L.push((i + 1) + ". " + f)); }
  if (qa.warnings && qa.warnings.length) { L.push("WARNINGS:"); qa.warnings.slice(0, 6).forEach(w => L.push("- " + w)); }
  if (qa.perf) L.push("PERFORMANCE on the test machine (software rendering, phones are faster): " + qa.perf.fps + " fps" + (qa.perf.tris ? ", " + qa.perf.tris + " triangles, " + qa.perf.draws + " draw calls" : "") + ".");
  if (qa.finalState) L.push("GAME STATE at the end of the playtest: " + JSON.stringify(qa.finalState));
  L.push("Screenshots from the run are attached (" + qa.screenshots.map(s => s.name).join(", ") + ").");
  L.push("Fix these: open the files involved with read_files, change them with edit_game (or write_files for new systems), and keep everything that works.");
  return L.join("\n");
}
function reviewReport(rev, round) {
  const L = ["ROUND " + round + " ART DIRECTOR REVIEW: scores " + JSON.stringify(rev.scores) + " (every score must be at least " + PASS + ")."];
  if (rev.blocking_issues.length) { L.push("ISSUES TO FIX:"); rev.blocking_issues.forEach((i, k) => L.push((k + 1) + ". " + i.problem + " Fix: " + i.fix)); }
  Object.entries(rev.scores).forEach(([k, v]) => { if (v < PASS) L.push("- " + k.replace("_", " ") + " scored " + v + "/10"); });
  L.push("Improve these: open the files involved with read_files, change them with edit_game or write_files, keep what works.");
  return L.join("\n");
}
const pickShots = qa => { const order = ["first-launch"].concat(qa.screenshots.map(s => s.name).filter(n => !["first-launch", "small-phone", "end-of-playtest"].includes(n))).concat(["small-phone", "end-of-playtest"]); const seen = new Set(), out = []; order.forEach(n => { const s = qa.screenshots.find(x => x.name === n); if (s && !seen.has(n) && out.length < 6) { seen.add(n); out.push(s); } }); return out; };
const imageBlocks = shots => shots.filter(s => s && typeof s.png === "string" && s.png.length > 100).flatMap(s => [{ type: "text", text: "Screenshot: " + s.name }, { type: "image", source: { type: "base64", media_type: "image/png", data: s.png } }]);


// Keep the conversation small: code already saved in files is replaced by its file list, older snapshots, file reads and
// screenshots are dropped. Messages from `keep` on (the current round) stay untouched.
const stub = b => {
  const saved = list => (list || []).map(f => ({ path: f.path, code: "(saved in the game files; open it with read_files)" }));
  if (b.name === "submit_game") return { title: b.input.title, summary: b.input.summary, files: saved(b.input.files), game: { files: { js: "(an earlier version, omitted to save space)" }, playtest: [] }, more: b.input.more };
  if (b.name === "write_files") return { files: saved(b.input.files), delete: b.input.delete, more: b.input.more };
  if (b.name === "add_code") return { js: "(saved in the game files)", more: b.input.more };
  return b.input;
};
function compact(messages, keep) {
  const end = keep === undefined ? messages.length - 1 : keep;
  messages.forEach((m, i) => {
    if (i === 0 || i >= end) return;
    if (m.role === "assistant") m.content = m.content.map(b => b.type === "tool_use" ? { type: "tool_use", id: b.id, name: b.name, input: stub(b) } : b);
    if (m.role === "user") m.content = m.content.map(b => b.type === "tool_result" ? { type: "tool_result", tool_use_id: b.tool_use_id, content: (Array.isArray(b.content) ? b.content.filter(c => c.type === "text" && !/^Screenshot:/.test(c.text)).map(c => /^CURRENT CODE/.test(c.text) ? { type: "text", text: "(an earlier code snapshot, omitted to save space)" } : /^FILE CONTENTS/.test(c.text) ? { type: "text", text: "(file contents shown earlier, omitted; open files again with read_files)" } : c) : b.content) } : b);
  });
}
const failKey = list => JSON.stringify((list || []).slice(0, 14));
const ALL = TOOLS.map(t => t.name);
// Godot only: every new answer is GameProject data compiled by Sailor; Claude never writes engine or three.js code.
// Legacy code tools stay defined only so older checkpoints mid-draft can finish replaying.
const GODOT_ONLY = ["submit_project", "read_files"];
// The tools that make sense right now. read_files is free but bounded per round so Claude always gets to acting.
function allowedTools(cur, draft, reads) {
  // Before the game exists, the asset library can still be browsed (free) so the first files use real models.
  if (!cur) return reads < MAX_READS ? ["submit_game", "submit_project", "read_files"] : ["submit_game", "submit_project"];
  const read = reads < MAX_READS ? ["read_files"] : [];
  return draft ? ["write_files", "add_code", "edit_game"].concat(read) : ["write_files"].concat(read);
}
function howTo(allowed) {
  if (allowed[0] === "submit_game") return "Start the game with submit_project (GameProject data with engine \"godot-4\", compiled by Sailor)." + (allowed.includes("read_files") ? " You may first browse asset packs with read_files (paths like \"assets/kenney-nature-kit?q=snow\")." : "");
  if (!allowed.includes("add_code")) return "Send submit_project with the complete updated GameProject (engine \"godot-4\")" + (allowed.includes("read_files") ? ", or read_files to browse asset packs first." : ".");
  const L = [];
  if (allowed.includes("write_files")) L.push("write_files with ONE or TWO small files (at most 250 lines each) and more: true while more files follow");
  if (allowed.includes("edit_game")) L.push("edit_game with a few small exact replacements");
  if (allowed.includes("read_files")) L.push("read_files to open a file first if you need its exact code");
  return "Use " + L.join(", or ") + ".";
}
// Continuation guidance lives in one replaceable block, so repeated pauses never stack contradictory instructions.
const GUIDE = "[Sailor guidance] ";
function dropGuidance(messages) {
  messages.forEach(m => { if (m.role === "user" && Array.isArray(m.content)) m.content = m.content.filter(b => !(b.type === "text" && (b.text.startsWith(GUIDE) || /^\s*(CONTINUATION GUIDANCE|Your last answer exceeded its budget)/.test(b.text)))); });
  const last = messages[messages.length - 1];
  if (last && last.role === "user" && Array.isArray(last.content) && !last.content.length) last.content.push({ type: "text", text: GUIDE + "Continue from the saved files." });
}
function addGuidance(messages, text) {
  dropGuidance(messages);
  const last = messages[messages.length - 1], block = { type: "text", text: GUIDE + text };
  if (last && last.role === "user") { if (Array.isArray(last.content)) last.content.push(block); else last.content = [{ type: "text", text: String(last.content || "") }, block]; }
  else messages.push({ role: "user", content: [block] });
}
// submit_game for a game that already exists: its files, styles, playtest and details are applied as a write.
function submitAsWrite(input) {
  const g = (input && input.game) || {}, f = g.files || {}, meta = {};
  ["title", "summary", "theme", "sound", "monetization"].forEach(k => { if (input[k] !== undefined) meta[k] = input[k]; });
  // A whole-game js in the submit is written file by file (same paths replace, other files stay), never dropped.
  let files = Array.isArray(input.files) ? input.files.slice() : [];
  if (!files.length && typeof f.js === "string" && f.js.trim()) files = marked(f.js) ? F.split(f.js).map(m => ({ path: m.path, code: m.code })) : [{ path: "main.js", code: f.js }];
  const out = { files, more: input.more === true, meta };
  if (typeof f.css === "string" && f.css) out.css = f.css;
  if (typeof f.html === "string" && f.html) out.html = f.html;
  if (Array.isArray(g.playtest) && g.playtest.length) out.playtest = g.playtest;
  return out;
}
const salvageNote = turn => {
  const s = turn && turn.salvaged; if (!s) return "";
  const what = s.kind === "edit_game" ? "Its finished edits (in " + s.files.join(", ") + ") were applied" : "Everything it wrote was saved (" + s.files.join(", ") + ")";
  if (s.partial) return "Your last answer was cut off because it was too long. " + what + ". " + s.partial.path + " was cut off mid-way: it is saved up to its line " + s.partial.lines + ", which ends with:\n" + s.partial.tail +
    "\n\nDo NOT rewrite it. Continue it with write_files: { path: \"" + s.partial.path + "\", append: true, code: <only the rest of that file, starting from the next line> }, then carry on with the next files. Keep each file under 300 lines and each answer to at most two files from now on.\n\n";
  return "Your last answer was cut off because it was too long. " + what + (s.cut ? "; the part for " + s.cut + " was cut off mid-way and was NOT applied, so send it again in smaller pieces" : "") + ". Keep each answer to at most two files or a few edits from now on.\n\n";
};
const lastPath = json => { const m = String(json || "").match(/"path"\s*:\s*"([^"]{1,80})"(?![\s\S]*"path"\s*:)/); return m ? m[1] : ""; };

async function buildOpenGame({ prompt, request, prevSpec, gameId, claude, browser, log = console, step = async () => {}, say = () => {}, track = r => r.input, rounds, resume, save = async () => {}, foundry = null, godotQA = browser ? undefined : false }) {
  const maxRounds = rounds || Number(process.env.SAILOR_OPEN_ROUNDS || 5);
  const prev = prevSpec ? asFiles(clean(prevSpec)) : null;
  // A resumed build continues with Claude's exact conversation, round, current code and best game so far, as if never interrupted.
  const messages = resume ? resume.messages : [{ role: "user", content: [{ type: "text", text: opening(prompt, request, prev) }] }];
  let best = resume ? resume.best : null, lastIssue = resume ? resume.lastIssue : "";
  let pending = resume ? resume.pending : null;
  let cur = resume ? (resume.cur || null) : prev;
  let lastFails = resume ? (resume.lastFails || "") : "", retried = false;
  let draft = resume ? !!resume.draft : false, parts = resume ? (resume.parts || 0) : 0, lastIssues = resume ? (resume.lastIssues || []) : [];
  // Consecutive answers that produced nothing usable (cut off with nothing salvageable, or an unavailable tool). The
  // builder continues on its own and only pauses after MAX_CUTS in a row. A Continue tap starts a fresh run of chances.
  let cuts = 0, misses = 0;
  if (cur && !draft) cur = asFiles(cur);
  if (resume) dropGuidance(messages);
  let roundStart = messages.length, reads = 0, touched = [];
  // Round limit travels with the checkpoint, so a Continue after "needs more rounds" really gets more rounds.
  let limit = Math.max(maxRounds, (resume && resume.limit) || 0), extended = !!(resume && resume.limit);
  for (let r = resume ? resume.round : 1; r <= limit; r++) {
    const curBefore = cur, failsBefore = lastFails, draftBefore = draft, partsBefore = parts;
    const state = done => ({ messages: done ? messages.slice(0, -1) : messages, round: r, limit, best, lastIssue, lastIssues, cur: done ? curBefore : cur, lastFails: done ? failsBefore : lastFails, draft: done ? draftBefore : draft, parts: done ? partsBefore : parts, cuts, pending: done || pending || null });
    // Saved before every Claude call: a crash, redeploy or outage never costs a round that was already paid for.
    await save(state());
    const lines = cur ? F.total(cur.game.files.js) : 0;
    if (draft) await step(2, "Writing file " + (parts + 1) + " of your game (" + lines.toLocaleString("en-US") + " lines written)");
    else if (reads) await step(2, "Reading the game's code before changing it");
    else await step(2, r === 1 ? (cur ? "Applying your changes: " + String(request || "").slice(0, 120) : "Planning your game from scratch") : N.fixLine(r, lastIssues));
    let turn;
    const pause = (e, done) => { e.checkpoint = state(done); return e; };
    const tool = draft ? WRITE_TOOL : PROJ.projectTool();
    // What this moment allows. Claude may still answer with any offered tool: nothing it writes is ever thrown away
    // unread, and a tool that does not fit gets a clear explanation instead of an unusable, paid, discarded answer.
    const allowed = allowedTools(cur, draft, reads);
    const partNo = draft ? parts + 1 : 1;
    const onDelta = (json, name) => {
      if (name === "edit_game") return say(N.editLine(json));
      if (name === "read_files") return say("Opening the files it needs to change");
      const p = lastPath(json), t = N.codeLine(json, partNo, lines);
      say(p ? t.replace(/^Writing /, "Writing " + p + ": ").replace(/^Planning the code structure/, "Writing " + p) : t);
    };
    if (pending) { turn = pending; pending = null; }
    else try { turn = await claude.converse({ system: OPEN_BUILDER, messages, tool, tools: TOOLS, accept: draft ? ALL : GODOT_ONLY, onDelta }); track({ input: null, usage: turn.usage }); cuts = 0; }
    catch (e) {
      if (e.usage) track({ input: null, usage: e.usage });
      if (e.code === "OUTPUT_LIMIT") {
        cuts++;
        addGuidance(messages, "Your last answer was cut off before it finished and nothing in it could be used, so it was not applied. Do NOT repeat it. Continue from the saved files with a smaller answer: " + howTo(allowed) + " Preserve every requested feature; only the size of one answer is bounded.");
        if (cuts > MAX_CUTS) throw pause(e);
        log.warn("open round", r, "answer cut off; continuing automatically with smaller files (" + cuts + " of " + MAX_CUTS + ")");
        say("That part was too long, so Sailor is writing it in smaller files");
        r--; continue;
      }
      if (e.code === "CREDITS" || e.code === "PROVIDER" || e.code === "STOPPED") throw pause(e);
      if (/Claude error 4\d\d/.test(e.message) && !/too long|max_tokens/i.test(e.message)) throw e;
      log.warn("open round", r, "claude failed:", e.message);
      // One retry of the round at most per build; repeating the same request again just repeats the same bill.
      if (retried || r >= limit) break;
      retried = true; r--; continue;
    }
    // A brand-new-game answer for a game that already exists is still real work: its files are written into the game.
    if (turn.use.name === "submit_game" && cur) turn = { ...turn, use: { ...turn.use, name: "write_files", input: submitAsWrite(turn.use.input) } };
    if (turn.use.name === "submit_project") {
      // Custom models (source.type "foundry") are generated once, metered, vaulted, then compiled like library assets.
      let input = turn.use.input, fnotes = [];
      if (foundry && input && input.project) {
        try { const fr = await foundry.resolve(input.project, say); input = { ...input, project: fr.project }; fnotes = fr.notes; }
        catch (e) { messages.push({ role: "assistant", content: [turn.use] }); await save(state(turn)); throw pause(e, turn); }
        if (fnotes.length) log.info("foundry", fnotes.join(" | "));
      }
      const c = PROJ.projectToSubmit(input);
      if (!c.ok) {
        messages.push({ role: "assistant", content: [turn.use] });
        await save(state(turn));
        misses++;
        messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, is_error: true, content: [{ type: "text", text: "The GameProject did not pass checks:\n- " + c.errors.slice(0, 20).join("\n- ") + "\nSend submit_project again with only these fixed." }] }] });
        if (misses > MAX_CUTS) { const e = new Error("GameProject kept failing checks"); e.code = "STUCK"; throw pause(e); }
        r--; continue;
      }
      // A resubmitted project replaces the whole game, so the compiled main.js is the only file and stays bound to Godot.
      if (cur) { const w = submitAsWrite(c.input); w.delete = paths(cur.game.files.js).filter(x => x !== "main.js"); turn = { ...turn, use: { ...turn.use, name: "write_files", input: w } }; }
      else turn = { ...turn, use: { ...turn.use, name: "submit_game", input: c.input } };
    }
    messages.push({ role: "assistant", content: [turn.use] });
    // Persist the paid answer BEFORE lint/browser QA, including its replayable pending tool.
    await save(state(turn));
    let text, images = [], name = turn.use.name, input = turn.use.input || {}, isEdit = name === "edit_game" || (name === "write_files" && !draft);
    let candidate = null, editErrors = [], draftEdited = false;
    if (!allowed.includes(name)) {
      misses++;
      const why = name === "read_files" ? "You have already opened " + reads + " sets of files this round; act on them now." : !cur ? "There is no game yet, so start it with submit_game." : name + " is not available right now.";
      messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, is_error: true, content: [{ type: "text", text: why + " Nothing was lost. " + howTo(allowed) }] }] });
      if (misses > MAX_CUTS) { const e = new Error("Claude kept answering with a tool that does not fit this step"); e.code = "STUCK"; throw pause(e); }
      r--; continue;
    }
    misses = 0;
    // Reading files is free: it never uses up a test round.
    if (name === "read_files") {
      reads++; const ps = (input.paths || []).map(String); touched = touched.concat(ps.map(F.cleanPath));
      say("Read " + ps.slice(0, 4).join(", ") + (ps.length > 4 ? " and " + (ps.length - 4) + " more" : ""));
      compact(messages, roundStart);
      messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, content: [{ type: "text", text: cur || (input.paths || []).every(x => /^assets\//i.test(String(x).trim())) ? readFiles(cur, input) : "There is no game yet: only asset packs (assets/...) can be opened. Start the game with submit_game." }] }] });
      r--; continue;
    }
    // While a game is still being written, a fix inside an existing file is applied right away and writing carries on.
    if (draft && name === "edit_game") {
      const a = applyEdits(cur, input); parts++;
      if (!a.errors.length) cur = a.raw;
      touched = touched.concat((input.edits || []).map(e => F.cleanPath(e.file)));
      compact(messages);
      const note = salvageNote(turn) + (a.errors.length ? "These edits could not be applied (nothing else changed):\n" + a.errors.slice(0, 10).map((x, i) => (i + 1) + ". " + x).join("\n") + "\n\n" + snapshot(cur, Array.from(new Set(touched))) : "Applied.");
      messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, content: [{ type: "text", text: note + "\n\nThe game has these files (" + F.total(cur.game.files.js) + " lines):\n" + F.index(cur.game.files.js) + "\n\nContinue writing with write_files. When the game is complete, send write_files with more: false (files may be an empty list)." }] }] });
      if (parts >= MAX_PARTS) { draft = false; candidate = cur; draftEdited = true; }
      else { r--; roundStart = messages.length; reads = 0; touched = []; continue; }
    }
    if (name === "submit_game") { cur = fromSubmit(input); parts = 1; draft = input.more === true; candidate = cur; touched = paths(cur.game.files.js); }
    else if (name === "add_code") {
      if (!cur) editErrors = ["There is no game yet. Start it with submit_game."];
      else { cur = appendPart(cur, input); parts++; draft = input.more === true; candidate = cur; }
    }
    else if (name === "write_files") {
      if (!cur) editErrors = ["There is no game yet. Start it with submit_game."];
      else { const w = writeFiles(cur, input); editErrors = w.errors; candidate = w.raw; if (draft || !w.errors.length) cur = w.raw; parts++; touched = touched.concat((input.files || []).map(f => F.cleanPath(f.path)));
        if (input.meta) Object.assign(cur, input.meta), Object.assign(candidate, input.meta);
        if (Array.isArray(input.playtest) && input.playtest.length) { cur.game.playtest = input.playtest; candidate.game.playtest = input.playtest; }
        draft = input.more === true; }
    }
    else if (name === "edit_game" && !draftEdited) {
      if (!cur) { editErrors = ["There is no game yet to edit. Submit the game with submit_game."]; }
      else { const a = applyEdits(cur, input); candidate = a.raw; editErrors = a.errors; touched = touched.concat((input.edits || []).map(e => F.cleanPath(e.file))); }
    }
    // More of the game is coming: acknowledge it and ask for the next files. Writing never uses up a test round.
    if (draft && !editErrors.length) {
      const js = cur.game.files.js, n = F.total(js), last = parts >= MAX_PARTS - 1;
      log.info("open round", r, "part", parts, "received,", n, "lines in", paths(js).length, "files");
      say("Part " + parts + " written: " + n.toLocaleString("en-US") + " lines of game code so far in " + paths(js).length + " files");
      compact(messages);
      const cutNote = salvageNote(turn);
      messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, content: [{ type: "text", text: cutNote + "Saved. The game now has these files (" + n + " lines):\n" + F.index(js) + "\n\nContinue with write_files: the next files of the game (never repeat a file that is already written unless you are replacing it). To continue a file that was cut short, use edit_game later or send its rest as a new file that loads right after it." + (last ? " This must be the LAST answer: finish the game completely and set more: false." : " Set more: false on the answer that completes the game.") }] }] });
      if (parts < MAX_PARTS) { r--; roundStart = messages.length; continue; }
      draft = false; messages.pop(); // forced finish: the acknowledgement is replaced by the test results below
    }
    const prep = editErrors.length || !candidate ? { ok: false, errors: editErrors.length ? editErrors : ["Nothing was submitted."] } : open.prepare(candidate, gameId, { baseline: prev ? prev.game.files.js : "" });
    const where = s => candidate ? F.locate(candidate.game.files.js, s) : s;
    if (!prep.ok) {
      const errs = prep.errors.map(where);
      lastIssue = errs[0]; lastIssues = errs;
      text = "ROUND " + r + ": your " + (isEdit ? "changes were" : "submission was") + " rejected before it ran" + (isEdit && !editErrors.length ? " (they applied, but the result breaks the rules)" : "") + ". Fix these:\n" + errs.slice(0, 14).map((e, i) => (i + 1) + ". " + e).join("\n");
      if (isEdit && !editErrors.length) cur = candidate; // changes applied; keep them so the next edit builds on them
      if (!isEdit && candidate && parts > 1) cur = candidate; // a multi-part game is fixed with edits, never re-written
      if (candidate) touched = touched.concat(mentioned(candidate, text));
      log.info("open round", r, "rejected:", errs[0]);
    } else {
      cur = candidate;
      await step(3, "Round " + r + ": assembling " + paths(cur.game.files.js).length + " files");
      if (foundry) await foundry.hydrate(cur.game.files.js).catch(e => log.warn("foundry hydrate", e.message));
      const { html, assetErrors } = assemble(prep.spec, { qa: true });
      await step(4, "Round " + r + ": playing it on 3 screen sizes");
      let qa;
      try { qa = assetErrors && assetErrors.length ? { passed: false, failures: assetErrors, checks: assetErrors.map(name => ({ name, ok: false })), warnings: [], screenshots: [], perf: null } : await open.qa(browser, html, prep.spec, say); }
      catch (e) { throw pause(e, turn); }
      // Godot games are also test-played on the REAL Godot export players get; the art director judges those screenshots.
      const gproj = require("../godot-build.js").projectFor(cur.game.files.js);
      if (gproj && godotQA !== false) {
        let g;
        try { g = await (godotQA || require("../godot-qa.js").godotQA)(browser, gproj, { say }); }
        catch (e) { throw pause(e, turn); }
        qa = { ...qa, passed: qa.passed && g.passed, failures: qa.failures.concat(g.failures), warnings: (qa.warnings || []).concat(g.warnings), checks: (qa.checks || []).concat(g.checks), screenshots: g.screenshots.length ? g.screenshots : qa.screenshots };
      }
      log.info("open round", r, qa.passed ? "qa passed" : qa.failures.length + " failures", JSON.stringify(qa.perf || {}));
      if (!qa.passed) {
        qa.failures = qa.failures.map(where);
        lastIssue = qa.failures[0]; lastIssues = qa.failures; text = qaReport(qa, r); images = pickShots(qa);
        const k = failKey(qa.failures);
        if (k === lastFails) text = "THE SAME PROBLEMS ARE STILL THERE: your last change did not fix them. Look at the cause again and take a different approach.\n" + text;
        lastFails = k;
      } else {
        lastFails = "";
        await step(5, "Round " + r + ": art director review");
        let rev;
        try { rev = track(await claude.review(prompt + (request ? "\n\nREQUIRED CURRENT REVISION (judge whether this was fully implemented, not just the original idea): " + request : ""), prep.spec, qa.screenshots)); }
        catch (e) { if (e.code === "CREDITS" || e.code === "PROVIDER" || e.code === "STOPPED") throw pause(e, turn); throw e; }
        const min = Math.min.apply(null, Object.values(rev.scores));
        log.info("open round", r, "review", JSON.stringify(rev.scores), rev.blocking_issues.length + " issues");
        if (!best || min > best.min) best = { spec: prep.spec, notes: prep.notes, qa, rev, min, rounds: r };
        if (min >= PASS && !rev.blocking_issues.length) return { spec: prep.spec, notes: prep.notes, qa, rev, rounds: r };
        lastIssue = rev.blocking_issues[0] ? rev.blocking_issues[0].problem : "the review scores were below the bar";
        lastIssues = rev.blocking_issues.map(i => i.problem);
        text = qaReport(qa, r) + "\n\n" + reviewReport(rev, r); images = pickShots(qa);
      }
      touched = touched.concat(mentioned(cur, text));
    }
    compact(messages);
    const blocks = [{ type: "text", text: salvageNote(turn) + text }];
    if (cur && (isEdit || parts > 1 || name === "edit_game")) blocks.push({ type: "text", text: snapshot(cur, Array.from(new Set(touched))) });
    messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, content: blocks.concat(imageBlocks(images)) }] });
    roundStart = messages.length; reads = 0; touched = [];
    await save({ ...state(), round: r + 1 });
    if (r >= limit && !best && !extended) { extended = true; limit += maxRounds; log.info("open round", r, "nothing playable yet; continuing automatically up to round", limit); continue; }
    if (r >= limit) break;
  }
  // Paid work is never thrown away: the best version that passed every playtest is shipped, with what is still open.
  if (best) return { spec: best.spec, notes: best.notes, qa: best.qa, rev: best.rev, rounds: best.rounds, note: best.min >= PASS ? "" : "shipped the best playable version", remaining: best.min >= PASS ? [] : (best.rev.blocking_issues || []).map(i => i.problem).slice(0, 3) };
  // Nothing has passed a playtest yet: pause with everything saved; Continue grants more rounds from exactly here.
  const e = new Error("Needs more rounds: " + String(lastIssue).slice(0, 160)); e.code = "ROUNDS";
  e.checkpoint = { messages, round: limit + 1, limit: limit + maxRounds, best, lastIssue, lastIssues, cur, lastFails, draft, parts, cuts: 0, pending: null };
  throw e;
}

module.exports = { buildOpenGame, SUBMIT_TOOL, WRITE_TOOL, READ_TOOL, ADD_TOOL, EDIT_TOOL, appendPart, writeFiles, readFiles, asFiles, fromSubmit, OpenBuildError, qaReport, compact, applyEdits };
