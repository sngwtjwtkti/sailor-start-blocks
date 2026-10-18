"use strict";
// The open builder loop. Claude writes a complete game; Sailor lints it, runs it in a real browser, plays the playtest
// Claude wrote, measures it, and an art director reviews it. Claude receives the exact results (with screenshots) and
// fixes the game, round after round, until it passes.
const { OPEN_BUILDER } = require("./prompts.js");
const { assemble } = require("../assemble.js");
const open = require("../genres/open.js");

const SUBMIT_TOOL = { name: "submit_game", description: "Submit the complete game: title, summary, theme, sound, monetization and the files plus playtest.", input_schema: open.schema };
const PASS = 7, FLOOR = 6;

class OpenBuildError extends Error { constructor(m) { super(m); this.userFacing = true; } }

const opening = (prompt, request, prev) => prev
  ? "Here is the current game.\n\nOriginal idea: " + prompt + "\n\nTitle: " + prev.title + "\n--- game.js ---\n" + prev.game.files.js + "\n--- style.css ---\n" + (prev.game.files.css || "") + "\n--- body.html ---\n" + (prev.game.files.html || "") +
    "\n--- playtest ---\n" + JSON.stringify(prev.game.playtest) + "\n\nThe person now asks: " + request + "\n\nApply this fully and visibly, keep everything that works, update the playtest to cover the change, and submit the complete game."
  : "The person's idea:\n\n" + prompt + (request ? "\n\nThey also said: " + request : "") + "\n\nBuild this game. Plan the mechanics and the feel first, then write the complete game and its playtest. Make it a finished, polished game, not a demo.";

function qaReport(qa, round) {
  const n = qa.checks.length, good = qa.checks.filter(c => c.ok).length, L = [];
  L.push("ROUND " + round + " RESULT: " + (qa.passed ? "all automated checks passed" : qa.failures.length + " problem" + (qa.failures.length === 1 ? "" : "s") + " found") + " (" + good + " of " + n + " checks passed).");
  if (qa.failures.length) { L.push("PROBLEMS TO FIX:"); qa.failures.slice(0, 14).forEach((f, i) => L.push((i + 1) + ". " + f)); }
  if (qa.warnings && qa.warnings.length) { L.push("WARNINGS:"); qa.warnings.slice(0, 6).forEach(w => L.push("- " + w)); }
  if (qa.perf) L.push("PERFORMANCE on the test machine (software rendering, phones are faster): " + qa.perf.fps + " fps" + (qa.perf.tris ? ", " + qa.perf.tris + " triangles, " + qa.perf.draws + " draw calls" : "") + ".");
  if (qa.finalState) L.push("GAME STATE at the end of the playtest: " + JSON.stringify(qa.finalState));
  L.push("Screenshots from the run are attached (" + qa.screenshots.map(s => s.name).join(", ") + ").");
  return L.join("\n");
}
function reviewReport(rev, round) {
  const L = ["ROUND " + round + " ART DIRECTOR REVIEW: scores " + JSON.stringify(rev.scores) + " (every score must be at least " + PASS + ")."];
  if (rev.blocking_issues.length) { L.push("ISSUES TO FIX:"); rev.blocking_issues.forEach((i, k) => L.push((k + 1) + ". " + i.problem + " Fix: " + i.fix)); }
  Object.entries(rev.scores).forEach(([k, v]) => { if (v < PASS) L.push("- " + k.replace("_", " ") + " scored " + v + "/10"); });
  L.push("Improve these, keep what works, and resubmit the complete game.");
  return L.join("\n");
}
const pickShots = qa => { const order = ["first-launch"].concat(qa.screenshots.map(s => s.name).filter(n => !["first-launch", "small-phone", "end-of-playtest"].includes(n))).concat(["small-phone", "end-of-playtest"]); const seen = new Set(), out = []; order.forEach(n => { const s = qa.screenshots.find(x => x.name === n); if (s && !seen.has(n) && out.length < 6) { seen.add(n); out.push(s); } }); return out; };
const imageBlocks = shots => shots.flatMap(s => [{ type: "text", text: "Screenshot: " + s.name }, { type: "image", source: { type: "base64", media_type: "image/png", data: s.png } }]);

// Keep the conversation small: only the newest game version and the newest screenshots stay in full.
function compact(messages) {
  messages.forEach((m, i) => {
    if (i === 0) return;
    if (m.role === "assistant" && i < messages.length - 1) m.content = m.content.map(b => b.type === "tool_use" ? { type: "tool_use", id: b.id, name: b.name, input: { title: b.input.title, summary: b.input.summary, game: { files: { js: "(an earlier version, omitted to save space)" }, playtest: [] } } } : b);
    if (m.role === "user" && i < messages.length - 1) m.content = m.content.map(b => b.type === "tool_result" ? { type: "tool_result", tool_use_id: b.tool_use_id, content: (Array.isArray(b.content) ? b.content.filter(c => c.type === "text" && !/^Screenshot:/.test(c.text)) : b.content) } : b);
  });
}

async function buildOpenGame({ prompt, request, prevSpec, gameId, claude, browser, log = console, step = async () => {}, track = r => r.input, rounds, resume }) {
  const maxRounds = rounds || Number(process.env.SAILOR_OPEN_ROUNDS || 5);
  // A resumed build continues with Claude's exact conversation, round and best game so far, as if never interrupted.
  const messages = resume ? resume.messages : [{ role: "user", content: [{ type: "text", text: opening(prompt, request, prevSpec) }] }];
  let best = resume ? resume.best : null, lastIssue = resume ? resume.lastIssue : "";
  let pending = resume ? resume.pending : null;
  for (let r = resume ? resume.round : 1; r <= maxRounds; r++) {
    await step(2, r === 1 ? "Writing your game from scratch" : "Round " + r + ": improving the game");
    let turn;
    const pause = (e, done) => { e.checkpoint = { messages: done ? messages.slice(0, -1) : messages, round: r, best, lastIssue, pending: done || null }; return e; };
    if (pending) { turn = pending; pending = null; }
    else try { turn = await claude.converse({ system: OPEN_BUILDER, messages, tool: SUBMIT_TOOL }); track({ input: null, usage: turn.usage }); }
    catch (e) { if (e.code === "CREDITS") throw pause(e); if (/Claude error 4\d\d/.test(e.message) && !/too long|max_tokens/i.test(e.message)) throw e; log.warn("open round", r, "claude failed, retrying round:", e.message); if (r === maxRounds) break; continue; }
    messages.push({ role: "assistant", content: [turn.use] });
    let text, images = [];
    const prep = open.prepare(turn.use.input, gameId);
    if (!prep.ok) { lastIssue = prep.errors[0]; text = "ROUND " + r + ": your submission was rejected before it ran. Fix these and resubmit the complete game:\n" + prep.errors.slice(0, 14).map((e, i) => (i + 1) + ". " + e).join("\n"); log.info("open round", r, "rejected:", prep.errors[0]); }
    else {
      await step(3, "Round " + r + ": assembling");
      const { html } = assemble(prep.spec, { qa: true });
      await step(4, "Round " + r + ": playing it on 3 screen sizes");
      const qa = await open.qa(browser, html, prep.spec);
      log.info("open round", r, qa.passed ? "qa passed" : qa.failures.length + " failures", JSON.stringify(qa.perf || {}));
      if (!qa.passed) { lastIssue = qa.failures[0]; text = qaReport(qa, r); images = pickShots(qa); }
      else {
        await step(5, "Round " + r + ": art director review");
        let rev;
        try { rev = track(await claude.review(prompt, prep.spec, qa.screenshots)); }
        catch (e) { if (e.code === "CREDITS") throw pause(e, turn); throw e; }
        const min = Math.min.apply(null, Object.values(rev.scores));
        log.info("open round", r, "review", JSON.stringify(rev.scores), rev.blocking_issues.length + " issues");
        if (!best || min > best.min) best = { spec: prep.spec, notes: prep.notes, qa, rev, min, rounds: r };
        if (min >= PASS && !rev.blocking_issues.length) return { spec: prep.spec, notes: prep.notes, qa, rev, rounds: r };
        lastIssue = rev.blocking_issues[0] ? rev.blocking_issues[0].problem : "the review scores were below the bar";
        text = qaReport(qa, r) + "\n\n" + reviewReport(rev, r); images = pickShots(qa);
      }
    }
    if (r === maxRounds) break;
    compact(messages);
    messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: turn.use.id, content: [{ type: "text", text }].concat(imageBlocks(images)) }] });
  }
  if (best && best.min >= FLOOR) return { spec: best.spec, notes: best.notes, qa: best.qa, rev: best.rev, rounds: best.rounds, note: "accepted at the quality floor" };
  throw new OpenBuildError("I couldn't get this game up to Sailor's quality bar after " + maxRounds + " rounds (" + String(lastIssue).slice(0, 120) + "). Tap rebuild, or describe it a little differently.");
}

module.exports = { buildOpenGame, SUBMIT_TOOL, OpenBuildError, qaReport, compact };
