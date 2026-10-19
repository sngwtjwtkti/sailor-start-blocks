"use strict";
// The open builder loop. Claude writes a complete game once; Sailor lints it, runs it in a real browser, plays the playtest
// Claude wrote, measures it, and an art director reviews it. Claude receives the exact results (with screenshots) and fixes
// the game with small targeted edits (edit_game), round after round, until it passes. Fix rounds never re-type the whole game:
// that was the single biggest cost (a 60KB game is ~20k output tokens per rewrite).
const { OPEN_BUILDER } = require("./prompts.js");
const { assemble } = require("../assemble.js");
const open = require("../genres/open.js");
const N = require("./narrate.js");

const MORE = { type: "boolean", description: "true if game.js continues in the next answer (add_code); false when this is the whole game." };
const SUBMIT_TOOL = { name: "submit_game", description: "Submit a brand-new game: title, summary, theme, sound, monetization, the playtest and game.js (the whole file, or its first part with more: true). Use this only for the first version of a brand-new game.",
  input_schema: Object.assign({}, open.schema, { required: open.schema.required.concat(["more"]), properties: Object.assign({}, open.schema.properties, { more: MORE }) }) };
// Writing a big game across many answers: each answer appends to the files, so a game has no size ceiling.
const ADD_TOOL = { name: "add_code", description: "Continue writing the new game: code appended exactly where the previous part ended. Set more: false on the last part.",
  input_schema: { type: "object", required: ["js", "more"], properties: { js: { type: "string", description: "The next part of game.js, continuing exactly where the last part ended. Never repeat earlier code." }, css: { type: "string", description: "Optional extra CSS appended to style.css." }, html: { type: "string", description: "Optional extra markup appended to body.html." }, more: MORE } } };
const MAX_PARTS = 14, FINAL_AT = 420000; // past ~420k characters the conversation nears Claude's reading limit
const playtestSchema = open.schema.properties.game.properties.playtest;
const EDIT_TOOL = {
  name: "edit_game",
  description: "Change the current game with exact find-and-replace edits. Each find must be copied exactly from the current code and match exactly one place. Only send what changes.",
  input_schema: {
    type: "object", required: ["edits"],
    properties: {
      edits: { type: "array", maxItems: 60, items: { type: "object", required: ["file", "find", "replace"], properties: {
        file: { type: "string", enum: ["js", "css", "html"] },
        find: { type: "string", description: "Exact existing text (a few full lines, enough to be unique)." },
        replace: { type: "string", description: "The new text that replaces it." } } } },
      replace_files: { type: "object", description: "Rare: the full new content of a file you are rewriting almost entirely. Prefer edits.", properties: { js: { type: "string" }, css: { type: "string" }, html: { type: "string" } } },
      playtest: Object.assign({}, playtestSchema, { description: "Optional: the complete new playtest, only if it needs to change." }),
      title: open.schema.properties.title, summary: open.schema.properties.summary,
      theme: open.schema.properties.theme, sound: open.schema.properties.sound, monetization: open.schema.properties.monetization
    }
  }
};
const TOOLS = [SUBMIT_TOOL, ADD_TOOL, EDIT_TOOL];
const PASS = 7, FLOOR = 6;

class OpenBuildError extends Error { constructor(m) { super(m); this.userFacing = true; } }

const clean = s => { const r = JSON.parse(JSON.stringify(s)); delete r.id; delete r.genre; delete r.fit; return r; };
const opening = (prompt, request, prev) => prev
  ? "Here is the current game.\n\nOriginal idea: " + prompt + "\n\nTitle: " + prev.title + "\n--- game.js ---\n" + prev.game.files.js + "\n--- style.css ---\n" + (prev.game.files.css || "") + "\n--- body.html ---\n" + (prev.game.files.html || "") +
    "\n--- playtest ---\n" + JSON.stringify(prev.game.playtest) + "\n\nThe person now asks: " + request + "\n\nApply this fully and visibly with edit_game, keep everything that works, and update the playtest if it needs to cover the change."
  : "The person's idea:\n\n" + prompt + (request ? "\n\nThey also said: " + request : "") + "\n\nBuild this game. Plan the mechanics and the feel first, then write the complete game and its playtest with submit_game. Make it a finished, polished game, not a demo.";

const stripMore = input => { const r = JSON.parse(JSON.stringify(input)); delete r.more; return r; };
function appendPart(cur, input) {
  const next = JSON.parse(JSON.stringify(cur)), f = next.game.files;
  f.js = (f.js || "") + (f.js && !f.js.endsWith("\n") ? "\n" : "") + (input.js || "");
  if (input.css) f.css = (f.css || "") + "\n" + input.css;
  if (input.html) f.html = (f.html || "") + "\n" + input.html;
  return next;
}
const lineCount = s => (String(s || "").match(/\n/g) || []).length + 1;
const count = (hay, needle) => { let n = 0, i = 0; while ((i = hay.indexOf(needle, i)) >= 0) { n++; i += needle.length; } return n; };
// Applies an edit_game answer to the current game. Returns the new raw submission, or the exact reasons it could not be applied.
function applyEdits(cur, input) {
  const next = JSON.parse(JSON.stringify(cur)), files = next.game.files, errors = [];
  const rf = input.replace_files || {};
  ["js", "css", "html"].forEach(k => { if (typeof rf[k] === "string") files[k] = rf[k]; });
  (input.edits || []).forEach((e, i) => {
    const label = "Edit " + (i + 1) + " (" + e.file + ")", text = files[e.file] || "";
    if (!e.find) { errors.push(label + ": find is empty. Copy a few exact lines from the current code."); return; }
    const n = count(text, e.find);
    if (n === 0) errors.push(label + ": the find text was not found. Copy it exactly from the current code, including spaces. It started with: " + JSON.stringify(e.find.slice(0, 80)));
    else if (n > 1) errors.push(label + ": the find text matches " + n + " places. Include more surrounding lines so it matches exactly one.");
    else files[e.file] = text.replace(e.find, () => e.replace);
  });
  if (Array.isArray(input.playtest) && input.playtest.length) next.game.playtest = input.playtest;
  ["title", "summary", "theme", "sound", "monetization"].forEach(k => { if (input[k] !== undefined) next[k] = input[k]; });
  return { raw: next, errors };
}
const snapshot = raw => "CURRENT CODE (after your edits; copy find text from here)\n--- game.js ---\n" + raw.game.files.js + "\n--- style.css ---\n" + (raw.game.files.css || "") + "\n--- body.html ---\n" + (raw.game.files.html || "") + "\n--- playtest ---\n" + JSON.stringify(raw.game.playtest);

function qaReport(qa, round) {
  const n = qa.checks.length, good = qa.checks.filter(c => c.ok).length, L = [];
  L.push("ROUND " + round + " RESULT: " + (qa.passed ? "all automated checks passed" : qa.failures.length + " problem" + (qa.failures.length === 1 ? "" : "s") + " found") + " (" + good + " of " + n + " checks passed).");
  if (qa.failures.length) { L.push("PROBLEMS TO FIX:"); qa.failures.slice(0, 14).forEach((f, i) => L.push((i + 1) + ". " + f)); }
  if (qa.warnings && qa.warnings.length) { L.push("WARNINGS:"); qa.warnings.slice(0, 6).forEach(w => L.push("- " + w)); }
  if (qa.perf) L.push("PERFORMANCE on the test machine (software rendering, phones are faster): " + qa.perf.fps + " fps" + (qa.perf.tris ? ", " + qa.perf.tris + " triangles, " + qa.perf.draws + " draw calls" : "") + ".");
  if (qa.finalState) L.push("GAME STATE at the end of the playtest: " + JSON.stringify(qa.finalState));
  L.push("Screenshots from the run are attached (" + qa.screenshots.map(s => s.name).join(", ") + ").");
  L.push("Fix these with edit_game: change only what is needed and keep everything that works.");
  return L.join("\n");
}
function reviewReport(rev, round) {
  const L = ["ROUND " + round + " ART DIRECTOR REVIEW: scores " + JSON.stringify(rev.scores) + " (every score must be at least " + PASS + ")."];
  if (rev.blocking_issues.length) { L.push("ISSUES TO FIX:"); rev.blocking_issues.forEach((i, k) => L.push((k + 1) + ". " + i.problem + " Fix: " + i.fix)); }
  Object.entries(rev.scores).forEach(([k, v]) => { if (v < PASS) L.push("- " + k.replace("_", " ") + " scored " + v + "/10"); });
  L.push("Improve these with edit_game, keep what works.");
  return L.join("\n");
}
const pickShots = qa => { const order = ["first-launch"].concat(qa.screenshots.map(s => s.name).filter(n => !["first-launch", "small-phone", "end-of-playtest"].includes(n))).concat(["small-phone", "end-of-playtest"]); const seen = new Set(), out = []; order.forEach(n => { const s = qa.screenshots.find(x => x.name === n); if (s && !seen.has(n) && out.length < 6) { seen.add(n); out.push(s); } }); return out; };
const imageBlocks = shots => shots.flatMap(s => [{ type: "text", text: "Screenshot: " + s.name }, { type: "image", source: { type: "base64", media_type: "image/png", data: s.png } }]);

// Keep the conversation small: only the newest full game, the newest code snapshot and the newest screenshots stay in full.
function compact(messages) {
  messages.forEach((m, i) => {
    if (i === 0) return;
    if (m.role === "assistant" && i < messages.length - 1) m.content = m.content.map(b => b.type === "tool_use" && b.name !== "edit_game" ? { type: "tool_use", id: b.id, name: b.name, input: { title: b.input.title, summary: b.input.summary, game: { files: { js: "(an earlier version, omitted to save space)" }, playtest: [] } } } : b);
    if (m.role === "user" && i < messages.length - 1) m.content = m.content.map(b => b.type === "tool_result" ? { type: "tool_result", tool_use_id: b.tool_use_id, content: (Array.isArray(b.content) ? b.content.filter(c => c.type === "text" && !/^Screenshot:/.test(c.text)).map(c => /^CURRENT CODE/.test(c.text) ? { type: "text", text: "(an earlier code snapshot, omitted to save space)" } : c) : b.content) } : b);
  });
}
const failKey = list => JSON.stringify((list || []).slice(0, 14));

async function buildOpenGame({ prompt, request, prevSpec, gameId, claude, browser, log = console, step = async () => {}, say = () => {}, track = r => r.input, rounds, resume, save = async () => {} }) {
  const maxRounds = rounds || Number(process.env.SAILOR_OPEN_ROUNDS || 5);
  // A resumed build continues with Claude's exact conversation, round, current code and best game so far, as if never interrupted.
  const messages = resume ? resume.messages : [{ role: "user", content: [{ type: "text", text: opening(prompt, request, prevSpec) }] }];
  let best = resume ? resume.best : null, lastIssue = resume ? resume.lastIssue : "";
  let pending = resume ? resume.pending : null;
  let cur = resume ? (resume.cur || null) : (prevSpec ? clean(prevSpec) : null);
  let lastFails = resume ? (resume.lastFails || "") : "", retried = false;
  let draft = resume ? !!resume.draft : false, parts = resume ? (resume.parts || 0) : 0, lastIssues = resume ? (resume.lastIssues || []) : [];
  for (let r = resume ? resume.round : 1; r <= maxRounds; r++) {
    const curBefore = cur, failsBefore = lastFails, draftBefore = draft, partsBefore = parts;
    const state = done => ({ messages: done ? messages.slice(0, -1) : messages, round: r, best, lastIssue, lastIssues, cur: done ? curBefore : cur, lastFails: done ? failsBefore : lastFails, draft: done ? draftBefore : draft, parts: done ? partsBefore : parts, pending: done || pending || null });
    // Saved before every Claude call: a crash, redeploy or outage never costs a round that was already paid for.
    await save(state());
    if (draft) await step(2, "Writing part " + (parts + 1) + " of your game (" + lineCount(cur.game.files.js).toLocaleString("en-US") + " lines written)");
    else await step(2, r === 1 ? (cur ? "Applying your changes: " + String(request || "").slice(0, 120) : "Planning your game from scratch") : N.fixLine(r, lastIssues));
    let turn;
    const pause = (e, done) => { e.checkpoint = state(done); return e; };
    const tool = draft ? ADD_TOOL : cur ? EDIT_TOOL : SUBMIT_TOOL;
    const base = draft ? lineCount(cur.game.files.js) : 0, partNo = draft ? parts + 1 : 1;
    const onDelta = (json, name) => say(name === "edit_game" ? N.editLine(json) : N.codeLine(json, partNo, base));
    if (pending) { turn = pending; pending = null; }
    else try { turn = await claude.converse({ system: OPEN_BUILDER, messages, tool, tools: TOOLS, onDelta }); track({ input: null, usage: turn.usage }); }
    catch (e) {
      if (e.usage) track({ input: null, usage: e.usage });
      if (e.code === "CREDITS" || e.code === "PROVIDER" || e.code === "STOPPED") throw pause(e);
      if (/Claude error 4\d\d/.test(e.message) && !/too long|max_tokens/i.test(e.message)) throw e;
      log.warn("open round", r, "claude failed:", e.message);
      // One retry of the round at most per build; repeating the same request again just repeats the same bill.
      if (retried || r === maxRounds) break;
      retried = true; r--; continue;
    }
    messages.push({ role: "assistant", content: [turn.use] });
    // Persist the paid answer BEFORE lint/browser QA, including its replayable pending tool.
    await save(state(turn));
    let text, images = [], isEdit = turn.use.name === "edit_game", name = turn.use.name;
    let candidate = null, editErrors = [];
    if (name === "submit_game") { cur = stripMore(turn.use.input); parts = 1; draft = turn.use.input.more === true; candidate = cur; }
    else if (name === "add_code") {
      if (!cur) editErrors = ["There is no game yet. Start it with submit_game."];
      else { cur = appendPart(cur, turn.use.input); parts++; draft = turn.use.input.more === true; candidate = cur; }
    }
    else if (isEdit) {
      if (!cur) { editErrors = ["There is no game yet to edit. Submit the complete game with submit_game."]; }
      else { const a = applyEdits(cur, turn.use.input); candidate = a.raw; editErrors = a.errors; }
    }
    // A part of a bigger game: acknowledge it and ask for the next one. Parts never use up a test round.
    if (draft && !editErrors.length) {
      const js = cur.game.files.js, lines = lineCount(js), last = parts >= MAX_PARTS - 1 || js.length > FINAL_AT;
      log.info("open round", r, "part", parts, "received,", lines, "lines");
      say("Part " + parts + " written: " + lines.toLocaleString("en-US") + " lines of game code so far");
      messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, content: [{ type: "text", text: "Part " + parts + " received. game.js is now " + lines + " lines and ends with:\n" + js.slice(-600) + "\n\nContinue with add_code: the next part, starting exactly where this ends (never repeat code)." + (last ? " This must be the LAST part: finish the game completely and set more: false." : " Set more: false on the last part.") }] }] });
      if (parts < MAX_PARTS) { r--; continue; }
      draft = false; messages.pop(); // forced finish: the acknowledgement is replaced by the test results below
    }
    const prep = editErrors.length || !candidate ? { ok: false, errors: editErrors.length ? editErrors : ["Nothing was submitted."] } : open.prepare(candidate, gameId);
    if (!prep.ok) {
      lastIssue = prep.errors[0]; lastIssues = prep.errors;
      text = "ROUND " + r + ": your " + (isEdit ? "edits were" : "submission was") + " rejected before it ran" + (isEdit && !editErrors.length ? " (the edits applied, but the result breaks the rules)" : "") + ". Fix these:\n" + prep.errors.slice(0, 14).map((e, i) => (i + 1) + ". " + e).join("\n");
      if (isEdit && !editErrors.length) cur = candidate; // edits applied; keep them so the next edit builds on them
      if (!isEdit && candidate && parts > 1) cur = candidate; // a multi-part game is fixed with edits, never re-written
      log.info("open round", r, "rejected:", prep.errors[0]);
    } else {
      cur = candidate;
      await step(3, "Round " + r + ": assembling");
      const { html } = assemble(prep.spec, { qa: true });
      await step(4, "Round " + r + ": playing it on 3 screen sizes");
      let qa;
      try { qa = await open.qa(browser, html, prep.spec, say); }
      catch (e) { throw pause(e, turn); }
      log.info("open round", r, qa.passed ? "qa passed" : qa.failures.length + " failures", JSON.stringify(qa.perf || {}));
      if (!qa.passed) {
        lastIssue = qa.failures[0]; lastIssues = qa.failures; text = qaReport(qa, r); images = pickShots(qa);
        const k = failKey(qa.failures);
        if (k === lastFails) text = "THE SAME PROBLEMS ARE STILL THERE: your last change did not fix them. Look at the cause again and take a different approach.\n" + text;
        lastFails = k;
      } else {
        lastFails = "";
        await step(5, "Round " + r + ": art director review");
        let rev;
        try { rev = track(await claude.review(prompt, prep.spec, qa.screenshots)); }
        catch (e) { if (e.code === "CREDITS" || e.code === "PROVIDER" || e.code === "STOPPED") throw pause(e, turn); throw e; }
        const min = Math.min.apply(null, Object.values(rev.scores));
        log.info("open round", r, "review", JSON.stringify(rev.scores), rev.blocking_issues.length + " issues");
        if (!best || min > best.min) best = { spec: prep.spec, notes: prep.notes, qa, rev, min, rounds: r };
        if (min >= PASS && !rev.blocking_issues.length) return { spec: prep.spec, notes: prep.notes, qa, rev, rounds: r };
        lastIssue = rev.blocking_issues[0] ? rev.blocking_issues[0].problem : "the review scores were below the bar";
        lastIssues = rev.blocking_issues.map(i => i.problem);
        text = qaReport(qa, r) + "\n\n" + reviewReport(rev, r); images = pickShots(qa);
      }
    }
    compact(messages);
    const blocks = [{ type: "text", text }];
    if (cur && (isEdit || parts > 1)) blocks.push({ type: "text", text: snapshot(cur) });
    messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, content: blocks.concat(imageBlocks(images)) }] });
    await save({ ...state(), round: Math.min(r + 1, maxRounds) });
    if (r === maxRounds) break;
  }
  if (best && best.min >= FLOOR) return { spec: best.spec, notes: best.notes, qa: best.qa, rev: best.rev, rounds: best.rounds, note: "accepted at the quality floor" };
  throw new OpenBuildError("I couldn't get this game up to Sailor's quality bar after " + maxRounds + " rounds (" + String(lastIssue).slice(0, 120) + "). Tap rebuild, or describe it a little differently.");
}

module.exports = { buildOpenGame, SUBMIT_TOOL, ADD_TOOL, EDIT_TOOL, appendPart, OpenBuildError, qaReport, compact, applyEdits };
