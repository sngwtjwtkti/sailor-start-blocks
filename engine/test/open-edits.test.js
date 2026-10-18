// Fix rounds use small edits instead of rewriting the whole game, and Claude outages pause instead of failing.
const assert = require("assert");
const { applyEdits, compact } = require("../src/open/agent.js");
const { isProviderDown } = require("../src/claude.js");
const base = { title: "T", summary: "s", game: { files: { js: "let a = 1;\nlet b = 2;\nlet a2 = 1;", css: "", html: "" }, playtest: [{ do: "wait", ms: 1 }] } };
let r = applyEdits(base, { edits: [{ file: "js", find: "let b = 2;", replace: "let b = 3;" }] });
assert.deepStrictEqual(r.errors, []); assert.ok(r.raw.game.files.js.includes("let b = 3;")); assert.ok(base.game.files.js.includes("let b = 2;"), "original untouched");
r = applyEdits(base, { edits: [{ file: "js", find: "nope", replace: "x" }] }); assert.ok(/not found/.test(r.errors[0]));
r = applyEdits(base, { edits: [{ file: "js", find: "= 1;", replace: "= 9;" }] }); assert.ok(/matches 2 places/.test(r.errors[0]));
r = applyEdits(base, { edits: [{ file: "js", find: "let a = 1;", replace: "$& $1" }] }); assert.ok(r.raw.game.files.js.startsWith("$& $1"), "replacement text is literal");
r = applyEdits(base, { edits: [], replace_files: { css: "body{}" }, playtest: [{ do: "shot", name: "x" }], title: "New" });
assert.strictEqual(r.raw.game.files.css, "body{}"); assert.strictEqual(r.raw.title, "New"); assert.strictEqual(r.raw.game.playtest[0].do, "shot");
// Anthropic's "credit balance is too low" (400), a rejected key (401) and a forbidden key (403) pause the build.
assert.ok(isProviderDown(400, "Your credit balance is too low to access the Anthropic API. Please go to Plans & Billing to upgrade or purchase credits."));
assert.ok(isProviderDown(401, "invalid x-api-key")); assert.ok(isProviderDown(403, "forbidden"));
assert.ok(!isProviderDown(400, "prompt is too long"));
// Older code snapshots are dropped from the conversation; the newest stays.
const msgs = [{ role: "user", content: [{ type: "text", text: "idea" }] },
  { role: "assistant", content: [{ type: "tool_use", id: "a", name: "edit_game", input: { edits: [] } }] },
  { role: "user", content: [{ type: "tool_result", tool_use_id: "a", content: [{ type: "text", text: "ROUND 1" }, { type: "text", text: "CURRENT CODE big" }] }] },
  { role: "assistant", content: [{ type: "tool_use", id: "b", name: "edit_game", input: { edits: [] } }] }];
compact(msgs); assert.ok(!JSON.stringify(msgs).includes("CURRENT CODE big"));
console.log("open edits: all checks passed");
