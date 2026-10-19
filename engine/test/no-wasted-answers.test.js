"use strict";
// Regression for the Spider-Man 3D revision: Claude's paid answers were discarded because the tool it chose
// (edit_game / read_files / submit_game) was not "accepted" in that step. Every answer must now be used or explained.
const assert = require("assert");
const fs = require("fs");
const { buildOpenGame } = require("../src/open/agent.js");
const { salvageEdits } = require("../src/salvage.js");
const open = require("../src/genres/open.js");

const playtest = JSON.parse(fs.readFileSync(__dirname + "/../library/examples/pocket-breaker/playtest.json", "utf8"));
const prev = { title: "Test", summary: "Saved", theme: { setting: "city", font: "Baloo 2", palette: { bg: "#F6E7C8", surface: "#FFF8EC", ink: "#2A1B14", accent: "#D9482B", art1: "#B5693B", art2: "#33211A", art3: "#F2E4CC", scene: "#8BCB5E" } }, sound: { enabled: true, style: "soft" },
  game: { files: { js: "// @file main.js\n// == Main loop ==\nconst saved = 1;\nKit.hooks({ state: () => ({ mode: 'play' }), act: () => {} });", css: "", html: "" }, playtest } };
const use = (name, input) => ({ use: { type: "tool_use", id: "t" + Math.random(), name, input }, usage: {} });

(async () => {
  // 1. While writing a conversion (draft), an edit_game answer is applied, not thrown away.
  {
    const script = [
      use("write_files", { files: [{ path: "world/city.js", code: "const city = 1;" }], more: true }),
      use("edit_game", { edits: [{ file: "main.js", find: "const saved = 1;", replace: "const saved = 3;" }] }),
    ];
    let checkpoint, calls = 0;
    await assert.rejects(buildOpenGame({ prompt: "Spider-Man", request: "fully 3d", prevSpec: prev, claude: { converse: async () => { calls++; const t = script.shift(); if (t) return t; const e = new Error("stop"); e.code = "STOPPED"; throw e; } } }), e => { checkpoint = e.checkpoint; return e.code === "STOPPED"; });
    assert.strictEqual(calls, 3);
    assert.ok(checkpoint.cur.game.files.js.includes("const saved = 3;"), "edit during writing is applied");
    assert.ok(checkpoint.cur.game.files.js.includes("const city = 1;"), "written file kept");
    assert.strictEqual(checkpoint.draft, true, "writing continues after the edit");
  }
  // 2. submit_game for an existing game is applied as a write, keeping the existing files.
  {
    let checkpoint, calls = 0;
    await assert.rejects(buildOpenGame({ prompt: "Spider-Man", request: "fully 3d", prevSpec: prev, claude: { converse: async () => {
      if (++calls === 1) return use("submit_game", { title: "Web Slinger 3D", files: [{ path: "world/city3d.js", code: "const c3 = 1;" }], game: { playtest }, more: true });
      const e = new Error("stop"); e.code = "STOPPED"; throw e;
    } } }), e => { checkpoint = e.checkpoint; return true; });
    assert.ok(checkpoint.cur.game.files.js.includes("const c3 = 1;"));
    assert.ok(checkpoint.cur.game.files.js.includes("const saved = 1;"), "existing files are not replaced by a fresh submission");
    assert.strictEqual(checkpoint.cur.title, "Web Slinger 3D");
  }
  // 3. Too many reads get an explanation (no paid answer discarded), and a run of them pauses instead of looping forever.
  {
    let calls = 0, lastResult = "";
    await assert.rejects(buildOpenGame({ prompt: "Spider-Man", request: "fully 3d", prevSpec: prev, claude: { converse: async ({ messages }) => {
      calls++;
      const last = messages.at(-1); const tr = last && last.content.find && last.content.find(b => b.type === "tool_result"); if (tr) lastResult = tr.content[0].text;
      return use("read_files", { paths: ["main.js"] });
    } } }), e => e.code === "STUCK" && !!e.checkpoint);
    assert.strictEqual(calls, 6 + 3, "six free reads, then explanations, then a pause");
    assert.ok(/act on them now/.test(lastResult));
  }
  // 4. A cut-off edit_game answer keeps its finished edits.
  {
    const json = '{"edits": [{"file": "main.js", "find": "a", "replace": "b"}, {"file": "hero/swing.js", "find": "x", "repl';
    const s = salvageEdits({ id: "e1", name: "edit_game", json });
    assert.deepStrictEqual(s.use.input.edits, [{ file: "main.js", find: "a", replace: "b" }]);
    assert.strictEqual(s.cut, "hero/swing.js");
  }
  // 5. Continuing a paused build clears stacked old guidance and resets the run of chances.
  {
    const messages = [{ role: "user", content: [{ type: "text", text: "start" }, { type: "text", text: "Your last answer exceeded its budget or did not submit a usable tool." }, { type: "text", text: "Your last answer exceeded its budget or did not submit a usable tool." }] }];
    let seen;
    await assert.rejects(buildOpenGame({ prompt: "x", request: "y", prevSpec: prev, resume: { messages, round: 1, cur: prev, cuts: 3, draft: false }, claude: { converse: async ({ messages }) => { seen = JSON.parse(JSON.stringify(messages)); const e = new Error("stop"); e.code = "STOPPED"; throw e; } } }), () => true);
    assert.strictEqual(seen[0].content.filter(b => /exceeded its budget/.test(b.text || "")).length, 0, "old contradictory guidance removed");
  }
  console.log("No wasted answers: draft edits, re-submissions, read limits, cut edits and resume guidance passed");
})().catch(e => { console.error(e); process.exit(1); });
