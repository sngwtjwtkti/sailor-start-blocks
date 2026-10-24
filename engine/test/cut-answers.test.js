"use strict";
// Regression for the climbing-game build: four 24,000-token submit_game answers were cut off and thrown away whole,
// and browsing the asset library before the first file was refused. A cut answer must keep every line already written.
const assert = require("assert");
const fs = require("fs");
const { parsePartial, salvageSubmit, salvageWrite } = require("../src/salvage.js");
const { buildOpenGame } = require("../src/open/agent.js");
const F = require("../src/open/files.js");
const playtest = JSON.parse(fs.readFileSync(__dirname + "/../library/examples/pocket-breaker/playtest.json", "utf8"));

// 1. Truncated JSON keeps everything written so far, including the string that was cut.
{
  const p = parsePartial('{"a":1,"b":[true,{"c":"x\\ny"}],"d":"hel');
  assert.deepStrictEqual(p.value, { a: 1, b: [true, { c: "x\ny" }], d: "hel" });
  assert.strictEqual(p.cutKey, "d");
  assert.deepStrictEqual(parsePartial('{"a":"ok","b').value, { a: "ok" });
  assert.deepStrictEqual(parsePartial('{"n":12').value, {}, "a number that may still be growing is dropped");
}
// 2. A cut submit_game keeps its details, finished files and the cut file up to its last full line.
const full = JSON.stringify({ title: "Summit Cup", summary: "Climb", theme: { setting: "snow" }, sound: { enabled: true, style: "soft" }, game: { playtest },
  files: [{ path: "core/state.js", code: "const state = { gear: [] };" }, { path: "world/mountain.js", code: "function peak() {\n  return 1;\n}\nfunction ridge() {\n  return 2;\n}" }], more: true });
const cutJson = full.slice(0, full.indexOf("function ridge") + 18);
{
  const s = salvageSubmit({ id: "s1", name: "submit_game", json: cutJson });
  assert.strictEqual(s.use.input.title, "Summit Cup");
  assert.strictEqual(s.use.input.game.playtest.length, playtest.length);
  assert.deepStrictEqual(s.use.input.files.map(f => f.path), ["core/state.js", "world/mountain.js"]);
  assert.strictEqual(s.use.input.files[1].code, "function peak() {\n  return 1;\n}", "kept up to the last complete line");
  assert.deepStrictEqual({ path: s.partial.path, lines: s.partial.lines }, { path: "world/mountain.js", lines: 3 });
  assert.strictEqual(s.use.input.more, true);
}
// 3. A cut write_files keeps the cut file's finished lines too; append continues it exactly where it ended.
{
  const w = salvageWrite({ id: "w1", name: "write_files", json: '{"files":[{"path":"a.js","code":"const a = 1;\\nconst b = 2;\\nconst c' });
  assert.deepStrictEqual(w.use.input.files, [{ path: "a.js", code: "const a = 1;\nconst b = 2;" }]);
  const js = F.write(F.join([{ path: "a.js", code: "const a = 1;" }]), { files: [{ path: "a.js", append: true, code: "const b = 2;" }] }).js;
  assert.strictEqual(F.get(js, "a.js"), "const a = 1;\nconst b = 2;");
}
(async () => {
  // 4. The builder: asset browsing before the game exists is answered, and a cut first answer becomes the draft.
  const use = (name, input, extra) => ({ use: { type: "tool_use", id: "t" + Math.random(), name, input }, usage: {}, ...(extra || {}) });
  const cut = salvageSubmit({ id: "s1", name: "submit_game", json: cutJson });
  const seen = [];
  const script = [
    use("read_files", { paths: ["assets/does-not-exist"] }),
    { use: cut.use, usage: {}, salvaged: { files: cut.use.input.files.map(f => f.path), cut: cut.cut, kind: "submit_game", partial: { path: cut.partial.path, lines: cut.partial.lines, tail: cut.partial.tail } } },
    use("write_files", { files: [{ path: "world/mountain.js", append: true, code: "function ridge() {\n  return 2;\n}" }], more: true }),
  ];
  let checkpoint;
  await assert.rejects(buildOpenGame({ prompt: "Climbing world cup", claude: { converse: async ({ messages }) => {
    const last = messages.at(-1), tr = last.content.find && last.content.find(b => b.type === "tool_result");
    if (tr) seen.push(tr.content.map(c => c.text || "").join(" "));
    const t = script.shift(); if (t) return t;
    const e = new Error("stop"); e.code = "STOPPED"; throw e;
  } } }), e => { checkpoint = e.checkpoint; return e.code === "STOPPED"; });
  assert.ok(/FILE CONTENTS/.test(seen[0]), "asset browsing is allowed before the game exists");
  assert.ok(/world\/mountain\.js was cut off mid-way/.test(seen[1]) && /append: true/.test(seen[1]), "Claude is told to continue the cut file, not rewrite it");
  assert.strictEqual(checkpoint.draft, true);
  assert.strictEqual(checkpoint.cur.title, "Summit Cup");
  assert.strictEqual(F.get(checkpoint.cur.game.files.js, "world/mountain.js"), "function peak() {\n  return 1;\n}\nfunction ridge() {\n  return 2;\n}");
  // 5. Through the real Claude stream reader: a submit_game cut at the output limit is salvaged, not thrown away.
  const claude = require("../src/claude.js"), fetchBefore = global.fetch, keyBefore = process.env.ANTHROPIC_API_KEY;
  global.fetch = async () => new Response([{ type: "message_start", message: { usage: {} } }, { type: "content_block_start", index: 0, content_block: { type: "tool_use", id: "c1", name: "submit_game" } }, { type: "content_block_delta", index: 0, delta: { type: "input_json_delta", partial_json: cutJson } }, { type: "message_delta", delta: { stop_reason: "max_tokens" }, usage: { output_tokens: 24000 } }].map(e => "data: " + JSON.stringify(e) + "\n\n").join(""));
  process.env.ANTHROPIC_API_KEY = "test-key";
  try {
    const tool = { name: "submit_game", input_schema: { type: "object" } };
    const t = await claude.converse({ system: "test", messages: [{ role: "user", content: "go" }], tool, tools: [tool], accept: ["submit_game", "read_files"] });
    assert.strictEqual(t.use.name, "submit_game");
    assert.strictEqual(t.salvaged.partial.path, "world/mountain.js");
    assert.strictEqual(t.use.input.files.length, 2);
  } finally { global.fetch = fetchBefore; if (keyBefore === undefined) delete process.env.ANTHROPIC_API_KEY; else process.env.ANTHROPIC_API_KEY = keyBefore; }
  console.log("cut answers: all checks passed");
})().catch(e => { console.error(e); process.exit(1); });
