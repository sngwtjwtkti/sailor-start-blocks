"use strict";
const assert = require("assert");
const claude = require("../src/claude.js");
const { buildOpenGame } = require("../src/open/agent.js");
const open = require("../src/genres/open.js");
const fs = require("fs");

(async () => {
  const fetchBefore = global.fetch, keyBefore = process.env.ANTHROPIC_API_KEY;
  process.env.ANTHROPIC_API_KEY = "test-key";
  let paidCalls = 0;
  global.fetch = async () => {
    paidCalls++;
    const events = [{ type: "message_start", message: { usage: {} } }, { type: "message_delta", delta: { stop_reason: "max_tokens" }, usage: { output_tokens: 10000 } }];
    return new Response(events.map(e => "data: " + JSON.stringify(e) + "\n\n").join(""));
  };
  try {
    await assert.rejects(claude.converse({ system: "test", messages: [], tool: { name: "edit_game", input_schema: { type: "object" } } }), e => e.code === "OUTPUT_LIMIT");
    assert.strictEqual(paidCalls, 1, "oversized paid output is not automatically regenerated");
  } finally {
    global.fetch = fetchBefore;
    if (keyBefore === undefined) delete process.env.ANTHROPIC_API_KEY; else process.env.ANTHROPIC_API_KEY = keyBefore;
  }
  const prev = { title: "Test", summary: "Saved game", theme: { setting: "city", font: "Baloo 2", palette: { bg: "#F6E7C8", surface: "#FFF8EC", ink: "#2A1B14", accent: "#D9482B", art1: "#B5693B", art2: "#33211A", art3: "#F2E4CC", scene: "#8BCB5E" } }, sound: { enabled: true, style: "soft" }, game: { files: { js: "// @file main.js\n// == Saved world and progression for revision preservation ==\nconst saved = 1;\nKit.hooks({ state: () => ({ mode: 'play' }), act: () => {} });", css: "", html: "" }, playtest: JSON.parse(fs.readFileSync(__dirname + "/../library/examples/pocket-breaker/playtest.json", "utf8")) } };
  let checkpoint;
  await assert.rejects(buildOpenGame({ prompt: "Spider-Man", request: "actual 3d open world and fully 3d", prevSpec: prev, claude: { converse: async () => { throw new claude.OutputLimitError("too large"); } } }), e => {
    checkpoint = e.checkpoint;
    return e.code === "OUTPUT_LIMIT";
  });
  assert.strictEqual(checkpoint.cur.game.files.js, prev.game.files.js, "oversized output preserves the existing game exactly");
  assert.ok(checkpoint.messages.at(-1).content.some(b => b.text?.includes("ONE small file")), "continuation receives smaller-file instructions rather than repeating failed output");
  const qaBefore = open.qa;
  open.qa = async () => ({ passed: true, failures: [], warnings: [], checks: [], screenshots: [] });
  let reviewedPrompt;
  try {
    await buildOpenGame({ prompt: "Spider-Man", request: "actual 3d open world and fully 3d", prevSpec: prev, gameId: "g", claude: {
      converse: async () => ({ use: { type: "tool_use", id: "edit", name: "edit_game", input: { edits: [{ file: "main.js", find: "const saved = 1;", replace: "const saved = 2;" }] } }, usage: {} }),
      review: async prompt => { reviewedPrompt = prompt; return { input: { scores: { idea_match: 9, visual_polish: 9, readability: 9, theme_coherence: 9 }, blocking_issues: [] }, usage: {} }; }
    } });
    assert.ok(reviewedPrompt.includes("actual 3d open world and fully 3d"), "final reviewer must judge the user's revision, not only the original prompt");
  } finally { open.qa = qaBefore; }
  console.log("Revision continuation: no automatic paid replay, saved code and revision review passed");
})().catch(e => { console.error(e); process.exit(1); });