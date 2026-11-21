"use strict";
// Big games are written across many answers (no size ceiling), parts never use up a test round,
// and live status sentences come from the streamed code and playtest steps (no AI calls).
const assert = require("assert");
const fs = require("fs"), path = require("path");
const open = require("../src/genres/open.js");
const { buildOpenGame, appendPart } = require("../src/open/agent.js");
const N = require("../src/open/narrate.js");

const EX = path.join(__dirname, "..", "library", "examples", "pocket-breaker");
const js = fs.readFileSync(EX + "/game.js", "utf8"), playtest = JSON.parse(fs.readFileSync(EX + "/playtest.json", "utf8"));
const PAL = { bg: "#F6E7C8", surface: "#FFF8EC", ink: "#2A1B14", accent: "#D9482B", art1: "#B5693B", art2: "#33211A", art3: "#F2E4CC", scene: "#8BCB5E" };
const cut1 = Math.floor(js.length / 3), cut2 = Math.floor(js.length * 2 / 3);
const a = js.slice(0, js.lastIndexOf("\n", cut1) + 1), b = js.slice(a.length, js.lastIndexOf("\n", cut2) + 1), c = js.slice(a.length + b.length);

// appendPart joins parts exactly.
const cur = { title: "T", summary: "s", game: { files: { js: "let a=1;", css: "", html: "" }, playtest: [] } };
assert.strictEqual(appendPart(cur, { js: "let b=2;" }).game.files.js, "let a=1;\nlet b=2;");
assert.strictEqual(cur.game.files.js, "let a=1;", "original untouched");

// Narration reads the section headers Claude writes.
const partial = '{"title":"Spider","game":{"files":{"js":"// == Web-swing physics: ropes anchored to rooftops ==\\nfunction swingRope(dt){\\n';
assert.strictEqual(N.codeLine(partial, 1, 0), "Writing Web-swing physics: ropes anchored to rooftops: now on swing rope (2 lines so far)");
assert.strictEqual(N.codeLine('{"js":"x\\ny', 3, 1200), "Planning the code structure (part 3, 1,201 lines so far)");
assert.strictEqual(N.editLine('{"edits":[{"file":"js","find":"a","replace":"b"},{"file":"js","find":"function spawnRobbery('), "Writing fix 2: spawn robbery");
assert.strictEqual(N.playtestLine(6, 24, { do: "swipe", x: 0.5, y: 0.8, x2: 0.5, y2: 0.2 }, "on a 390×844 phone"), "Playtest step 7 of 24 on a 390×844 phone: swiping up");
assert.strictEqual(N.playtestLine(0, 5, { do: "tap", x: 0.5, y: 0.9, msg: "start the first mission" }), "Playtest step 1 of 5: start the first mission");
assert.strictEqual(N.fixLine(2, ["player falls through rooftops", "x", "y"]), 'Round 2: fixing "player falls through rooftops" and 2 more');

(async () => {
  const answers = [
    { name: "submit_game", input: { title: "Pocket Parts", summary: "A breaker written in three parts.", theme: { setting: "x", font: "Baloo 2", palette: PAL }, sound: { enabled: true, style: "soft" }, monetization: { iap: [] }, game: { files: { css: "" }, playtest }, files: [{ path: "core.js", code: a }], more: true } },
    { name: "write_files", input: { files: [{ path: "play.js", code: b }], more: true } },
    { name: "write_files", input: { files: [{ path: "main.js", code: c }], more: false } }
  ];
  const tools = [], said = [], steps = [];
  let calls = 0;
  const claude = {
    converse: async ({ tool, messages, onDelta }) => { tools.push(tool.name); const t = answers[calls++]; onDelta('{"js":"// == Paddle and ball ==\\n', t.name); assert.strictEqual(messages[messages.length - 1].role, "user"); return { use: { type: "tool_use", id: "t" + calls, name: t.name, input: t.input }, usage: { input_tokens: 1, output_tokens: 1 } }; },
    review: async () => ({ input: { scores: { fun: 9, visuals: 9, clarity: 9, polish: 9 }, blocking_issues: [] }, usage: {} })
  };
  const realQa = open.qa;
  open.qa = async (browser, html, spec, say) => { say("Playtest step 1 of 2: tapping"); return { passed: true, failures: [], warnings: [], checks: [{ ok: true }], screenshots: [], perf: { fps: 60 }, finalState: {} }; };
  const saves = [];
  const out = await buildOpenGame({ prompt: "breaker", gameId: "g1", claude, browser: null, log: { info() {}, warn() {} }, step: async (p, n) => steps.push(n), say: s => said.push(s), track: r => r.input, rounds: 1, save: async st => saves.push(JSON.parse(JSON.stringify({ draft: st.draft, parts: st.parts }))) });
  open.qa = realQa;
  assert.deepStrictEqual(tools, ["submit_project", "write_files", "write_files"], "a legacy draft still finishes file by file; new games are offered only submit_project");
  assert.strictEqual(out.spec.game.files.js.split("\n").filter(l => !/^\/\/ @file /.test(l)).join("").replace(/\n/g, ""), js.replace(/\n/g, ""), "the three files join into the full game");
  assert.ok(/\/\/ @file core\.js[\s\S]*\/\/ @file play\.js[\s\S]*\/\/ @file main\.js/.test(out.spec.game.files.js), "files load in order");
  assert.strictEqual(out.rounds, 1, "parts never use up a test round, even with a 1-round limit");
  assert.ok(said.includes("Writing Paddle and ball (1 line so far)"), said.join(" | "));
  assert.ok(said.some(s => /^Part 2 written: [\d,]+ lines of game code so far in 2 files$/.test(s)), said.join(" | "));
  assert.ok(said.includes("Playtest step 1 of 2: tapping"));
  assert.ok(steps.some(s => /^Writing file 3 of your game/.test(s)), steps.join(" | "));
  assert.deepStrictEqual(saves.map(s => s.parts), [0, 0, 1, 1, 2, 2], "checkpoint before each call and immediately after each paid answer");
  assert.ok(saves[4].draft, "a paused build resumes mid-game with add_code");
  console.log("open parts: all checks passed");
})().catch(e => { console.error(e); process.exit(1); });
