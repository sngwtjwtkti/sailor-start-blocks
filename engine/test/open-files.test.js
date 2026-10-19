"use strict";
// Games are many files: older single-file games split by section, Claude opens only the files it needs, edits target one
// file, errors point at the right file, and a very large game never puts its whole code into the conversation.
const assert = require("assert");
const F = require("../src/open/files.js");
const open = require("../src/genres/open.js");
const { buildOpenGame, applyEdits, writeFiles, readFiles, asFiles } = require("../src/open/agent.js");

// Splitting an older single-file game keeps the exact code.
const legacy = "// == City streets ==\nconst city = 1;\n" + "x();\n".repeat(200) + "// == Web swing ==\nfunction swing(){}\n" + "y();\n".repeat(200);
const mods = F.split(legacy);
assert.ok(mods.length >= 2, "split at section headers");
assert.deepStrictEqual(mods.map(m => m.path).slice(0, 2), ["city-streets.js", "web-swing.js"]);
assert.strictEqual(mods.map(m => m.code).join("\n"), legacy, "code unchanged");
const joined = F.join(mods);
assert.deepStrictEqual(F.split(joined).map(m => m.code.trimEnd()), mods.map(m => m.code.trimEnd()), "join/split round-trips");

// Edits target one file; the same text in another file is not ambiguous.
const g = { title: "T", summary: "s", game: { files: { js: F.join([{ path: "a.js", code: "let v = 1;" }, { path: "b.js", code: "let v = 1;\nlet w = 2;" }]), css: "", html: "" }, playtest: [] } };
let r = applyEdits(g, { edits: [{ file: "b.js", find: "let v = 1;", replace: "let v = 5;" }] });
assert.deepStrictEqual(r.errors, []);
assert.strictEqual(F.get(r.raw.game.files.js, "a.js"), "let v = 1;"); assert.strictEqual(F.get(r.raw.game.files.js, "b.js"), "let v = 5;\nlet w = 2;");
r = applyEdits(g, { edits: [{ file: "nope.js", find: "x", replace: "y" }] }); assert.ok(/no file/.test(r.errors[0]) && /a\.js/.test(r.errors[0]));

// write_files adds, replaces, orders and deletes files.
let w = writeFiles(g, { files: [{ path: "core", code: "const K=1;", before: "a.js" }, { path: "b.js", code: "let v=9;" }], delete: ["a.js"] });
assert.deepStrictEqual(F.split(w.raw.game.files.js).map(m => m.path), ["core.js", "b.js"]);
assert.strictEqual(F.get(w.raw.game.files.js, "b.js"), "let v=9;");

// read_files shows exact code; errors are mapped from the joined script to the right file.
assert.ok(readFiles(g, { paths: ["b.js"] }).includes("let w = 2;"));
const line = g.game.files.js.split("\n").indexOf("let w = 2;") + 1;
assert.strictEqual(F.locate(g.game.files.js, "game.js line " + line + ": bad"), "b.js line 2: bad");

// A huge game (2.5 million characters, ~120k lines): a fix round only sends the index and the files that matter.
(async () => {
  const files = Array.from({ length: 300 }, (_, i) => ({ path: "sys/s" + i + ".js", code: "// == System " + i + " ==\n" + ("var s" + i + "x = " + i + ";\n").repeat(600) }));
  files.push({ path: "main.js", code: "// == Start ==\nKit.hooks({ state: () => ({ mode: 'play' }), act: () => {} });\nvar BUG = 1;" });
  const PAL = { bg: "#F6E7C8", surface: "#FFF8EC", ink: "#2A1B14", accent: "#D9482B", art1: "#B5693B", art2: "#33211A", art3: "#F2E4CC", scene: "#8BCB5E" };
  const prev = { title: "Huge", summary: "A huge game.", theme: { setting: "x", font: "Baloo 2", palette: PAL }, sound: { enabled: true, style: "soft" }, monetization: { iap: [] }, game: { files: { js: F.join(files), css: "", html: "" }, playtest: JSON.parse(require("fs").readFileSync(__dirname + "/../library/examples/pocket-breaker/playtest.json", "utf8")) } };
  assert.ok(prev.game.files.js.length > 2000000, "the game is really big");
  const answers = [
    { name: "read_files", input: { paths: ["main.js"] } },
    { name: "edit_game", input: { edits: [{ file: "main.js", find: "var BUG = 1;", replace: "var BUG = 0;" }] } }
  ];
  const sizes = [], accepts = []; let calls = 0;
  const claude = {
    converse: async ({ messages, accept }) => { sizes.push(JSON.stringify(messages).length); accepts.push(accept); const t = answers[calls++]; return { use: { type: "tool_use", id: "t" + calls, name: t.name, input: t.input }, usage: {} }; },
    review: async () => ({ input: { scores: { fun: 9, visuals: 9, clarity: 9, polish: 9 }, blocking_issues: [] }, usage: {} })
  };
  const realQa = open.qa; open.qa = async () => ({ passed: true, failures: [], warnings: [], checks: [{ ok: true }], screenshots: [], perf: { fps: 60 }, finalState: {} });
  const out = await buildOpenGame({ prompt: "huge", request: "fix the bug", prevSpec: prev, gameId: "g", claude, browser: null, log: { info() {}, warn() {} }, rounds: 1 });
  open.qa = realQa;
  assert.ok(accepts[0].includes("read_files") && accepts[0].includes("edit_game") && accepts[0].includes("write_files"));
  assert.ok(Math.max.apply(null, sizes) < 60000, "Claude never receives the whole 2.5M-character game: " + sizes.join(","));
  assert.ok(out.spec.game.files.js.includes("var BUG = 0;") && out.spec.game.files.js.length > 2000000, "the fix lands in the full game");
  assert.strictEqual(out.rounds, 1, "reading files does not use a test round");
  assert.ok(asFiles({ game: { files: { js: legacy } } }).game.files.js.startsWith("// @file city-streets.js"));
  console.log("open files: all checks passed");
})().catch(e => { console.error(e); process.exit(1); });
