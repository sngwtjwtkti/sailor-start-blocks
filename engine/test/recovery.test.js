"use strict";
const assert = require("assert");
const { isStale, loadCheckpoint, codeSize } = require("../src/recovery.js");
const { buildOpenGame } = require("../src/open/agent.js");
const claude = require("../src/claude.js");
const now = Date.parse("2026-10-19T13:00:00Z");
assert.strictEqual(isStale({ started_at: "2026-10-19T10:00:00Z", heartbeat_at: "2026-10-19T12:59:58Z" }, now), false, "hours of active work must not time out");
assert.strictEqual(isStale({ heartbeat_at: "2026-10-19T12:56:59Z" }, now), true, "three minutes without a heartbeat is stale");
assert.strictEqual(isStale({ started_at: "2026-10-19T12:56:00Z" }, now), false, "five minute grace without a heartbeat");
(async () => {
  const full = { genre: "open", open: { round: 3, parts: 3, cur: { game: { files: { js: "x".repeat(80634), css: "" } } } } };
  const empty = { genre: "open", open: { round: 1, cur: null } };
  const db = { q: encodeURIComponent, download: async (_, p) => JSON.stringify(p === "old" ? full : empty), list: async () => [{ id: "prior", request: null, checkpoint_path: "old" }] };
  const build = { id: "new", game_id: "g", owner_id: "u", request: null, checkpoint_path: "empty" };
  assert.strictEqual(codeSize(await loadCheckpoint(db, build)), 80634, "recover 80634 saved characters instead of empty retry");
  assert.strictEqual(codeSize(await loadCheckpoint(db, { ...build, request: "a different edit" })), 0, "never adopt unrelated edits");
  await assert.rejects(loadCheckpoint({ ...db, download: async () => { throw Error("offline"); } }, build), /offline/, "unreadable checkpoint must not trigger generation");
  let calls = 0;
  await assert.rejects(buildOpenGame({ prompt: "x", claude: { converse: async () => { calls++; } }, save: async () => { throw Error("storage unavailable"); } }), /storage unavailable/);
  assert.strictEqual(calls, 0, "no paid call if checkpoint cannot be saved");
  let saved;
  const turn = { type: "tool_use", id: "paid", name: "submit_game", input: { more: true, game: { files: { js: "paid code" } } } };
  await assert.rejects(buildOpenGame({ prompt: "x", rounds: 1, claude: { converse: async () => ({ use: turn, usage: {} }) }, save: async st => { if (st.pending) { saved = JSON.parse(JSON.stringify(st)); throw Error("simulate crash after persisted answer"); } } }), /simulate crash/);
  assert.strictEqual(saved.pending.use.input.game.files.js, "paid code", "paid tool survives crash before lint and QA");
  let replayCalls = 0;
  let resumedState;
  await assert.rejects(buildOpenGame({ prompt: "x", rounds: 1, resume: saved, log: { info() {}, warn() {} }, claude: { converse: async () => { replayCalls++; throw new claude.ProviderError("pause after replay"); } }, save: async st => { resumedState = JSON.parse(JSON.stringify(st)); } }), /pause after replay/);
  assert.strictEqual(replayCalls, 1, "pending paid answer replays without another generation call; only next part is requested");
  assert.strictEqual(resumedState.cur.game.files.js.replace("// @file main.js\n", "").trim(), "paid code", "replayed paid code is saved exactly once");
  const fs = require("fs"), path = require("path");
  const prev = { title: "Test", summary: "s", game: { files: { js: "let saved = 1;", css: "" }, playtest: [] } };
  let tool;
  await assert.rejects(buildOpenGame({ prompt: "x", prevSpec: prev, rounds: 1, claude: { converse: async a => { tool = a.tool.name; throw new claude.ProviderError("offline"); } } }), /offline/);
  assert.strictEqual(tool, "edit_game", "saved code always uses edits");
  const originalFetch = global.fetch, originalKey = process.env.ANTHROPIC_API_KEY;
  process.env.ANTHROPIC_API_KEY = "test-not-a-real-key";
  const budgets = [];
  global.fetch = async (_, opts) => {
    const body = JSON.parse(opts.body); budgets.push(body.max_tokens);
    const name = body.tool_choice.name;
    const events = [{ type: "message_start", message: { usage: {} } }, { type: "content_block_start", index: 0, content_block: { type: "tool_use", id: "t", name } }, { type: "content_block_delta", index: 0, delta: { type: "input_json_delta", partial_json: "{}" } }, { type: "content_block_stop", index: 0 }, { type: "message_delta", delta: { stop_reason: "tool_use" }, usage: {} }];
    return new Response(events.map(e => "data: " + JSON.stringify(e) + "\n\n").join(""));
  };
  try {
    for (const name of ["submit_game", "add_code", "edit_game"]) await claude.converse({ system: "test", messages: [], tool: { name, input_schema: { type: "object" } } });
    assert.deepStrictEqual(budgets, [24000,24000,10000], "bounded file-writing answers and smaller targeted edits");
  } finally { global.fetch = originalFetch; if (originalKey === undefined) delete process.env.ANTHROPIC_API_KEY; else process.env.ANTHROPIC_API_KEY = originalKey; }
  console.log("Recovery: heartbeat, checkpoint adoption, persistence and token budgets passed");
})().catch(e => { console.error(e); process.exit(1); });