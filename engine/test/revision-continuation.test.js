"use strict";
const assert = require("assert");
const claude = require("../src/claude.js");
const { buildOpenGame } = require("../src/open/agent.js");
const open = require("../src/genres/open.js");
const fs = require("fs");
const A = require("../src/asset-library.js");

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
  let checkpoint, cutCalls = 0;
  await assert.rejects(buildOpenGame({ prompt: "Spider-Man", request: "actual 3d open world and fully 3d", prevSpec: prev, claude: { converse: async () => { cutCalls++; throw new claude.OutputLimitError("too large"); } } }), e => {
    checkpoint = e.checkpoint;
    return e.code === "OUTPUT_LIMIT";
  });
  assert.strictEqual(cutCalls, 3, "two cut-off answers continue automatically; the third in a row pauses");
  assert.strictEqual(checkpoint.cur.game.files.js, prev.game.files.js, "oversized output preserves the existing game exactly");
  assert.ok(checkpoint.messages.at(-1).content.some(b => b.text?.includes("ONE or TWO small files")), "continuation receives smaller-file instructions rather than repeating failed output");
  // A cut-off write_files answer keeps its finished files (already paid for) and the build carries on without a pause.
  const partialJson = JSON.stringify({ files: [{ path: "world/city.js", code: "const city = 1;" }, { path: "hero/swing.js", code: "const swing = 2;" }] }).replace(/\]\}$/, "").slice(0, -4) ;
  const cutJson = '{"files": [{"path": "world/city.js", "code": "const city = \\"{1}\\";"}, {"path": "hero/swing.js", "code": "const sw';
  const salv = require("../src/salvage.js").salvageWrite({ id: "t1", name: "write_files", json: cutJson });
  assert.deepStrictEqual(salv.use.input.files.map(f => f.path), ["world/city.js"], "only complete files are salvaged");
  assert.strictEqual(salv.use.input.files[0].code, 'const city = "{1}";', "braces and quotes inside code do not confuse salvage");
  assert.strictEqual(salv.cut, "hero/swing.js", "the cut-off file is named so Claude resends only that file");
  assert.ok(partialJson.length > 0);
  global.fetch = async () => {
    const ev = [{ type: "message_start", message: { usage: {} } }, { type: "content_block_start", index: 0, content_block: { type: "tool_use", id: "t1", name: "write_files" } }, { type: "content_block_delta", index: 0, delta: { type: "input_json_delta", partial_json: cutJson } }, { type: "message_delta", delta: { stop_reason: "max_tokens" }, usage: { output_tokens: 24000 } }];
    return new Response(ev.map(e => "data: " + JSON.stringify(e) + "\n\n").join(""));
  };
  process.env.ANTHROPIC_API_KEY = "test-key";
  try {
    const t = await claude.converse({ system: "test", messages: [], tool: { name: "edit_game", input_schema: { type: "object" } }, tools: [{ name: "edit_game", input_schema: { type: "object" } }, { name: "write_files", input_schema: { type: "object" } }], accept: ["edit_game", "write_files"] });
    assert.strictEqual(t.use.name, "write_files"); assert.deepStrictEqual(t.salvaged, { files: ["world/city.js"], cut: "hero/swing.js", kind: "write_files" });
  } finally { global.fetch = fetchBefore; if (keyBefore === undefined) delete process.env.ANTHROPIC_API_KEY; else process.env.ANTHROPIC_API_KEY = keyBefore; }
  let calls = 0, ack;
  await assert.rejects(buildOpenGame({ prompt: "Spider-Man", request: "actual 3d open world and fully 3d", prevSpec: prev, rounds: 1, claude: { converse: async ({ messages }) => {
    calls++;
    if (calls === 1) return { use: salv.use, usage: {}, salvaged: { files: ["world/city.js"], cut: "hero/swing.js" } };
    ack = messages.at(-1).content[0].content[0].text;
    throw new claude.OutputLimitError("stop test here");
  } } }), () => true);
  assert.ok(ack.includes("hero/swing.js was cut off"), "Claude is told exactly which file to resend, automatically");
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
  const inlineBefore = A.inline;
  let qaCalls = 0, repairPrompt = "", assetCalls = 0;
  open.qa = async () => { qaCalls++; return { passed: true, failures: [], warnings: [], checks: [], screenshots: [] }; };
  A.inline = () => ({count:0, data:{}, missing:[{id:"test-pack/hero",reason:"package budget exceeded"}]});
  try {
    await assert.rejects(buildOpenGame({prompt:"Saved game", prevSpec:prev, gameId:"g", rounds:2, claude:{converse:async ({messages})=>{
      assetCalls++;
      if (assetCalls === 1) return {use:{type:"tool_use",id:"asset-edit",name:"edit_game",input:{edits:[{file:"main.js",find:"const saved = 1;",replace:"const saved = 2; const art = Studio.model('test-pack/hero');"}]}},usage:{}};
      repairPrompt=messages.at(-1).content[0].content[0].text;
      const e=new Error("end mock after exact repair feedback"); e.code="STOPPED"; throw e;
    }}}), e=>e.code==="STOPPED");
    assert.equal(qaCalls,0,"Asset assembly failures must not run a broken game in QA");
    assert.match(repairPrompt,/test-pack\/hero.*package budget exceeded/,"Repair feedback must identify the exact omitted asset");
    assert.match(repairPrompt,/do not rebuild unrelated game files/,"Asset errors must preserve paid code rather than request a rewrite");
  } finally { A.inline=inlineBefore; open.qa=qaBefore; }
  console.log("Revision continuation: no automatic paid replay, saved code, revision review and targeted asset repair passed");
})().catch(e => { console.error(e); process.exit(1); });