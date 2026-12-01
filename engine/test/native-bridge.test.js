"use strict";
// Drives the real native tool server with a scripted "Claude". Skips when the binary is not built.
const assert = require("assert"), fs = require("fs"), path = require("path");
const { buildNative } = require("../src/native");
const bin = process.env.SAILOR_NATIVE_BIN || path.join(__dirname, "../../sailor-engine/engine-core/target/release/engine-core");
const starter = path.join(__dirname, "../../sailor-engine/engine-core/games/coin_dash.json");
if (!fs.existsSync(bin)) { console.log("native-bridge: skipped (binary not built)"); process.exit(0); }
const seq = [["list_kits", {}], ["check", {}], ["finish", { summary: "too early" }], ["playtest", {}], ["finish", { summary: "Collect coins." }]];
let i = 0;
const claude = { converse: async () => { const [name, input] = seq[i++]; return { use: { type: "tool_use", id: "t" + i, name, input } }; } };
(async () => {
  const r = await buildNative({ prompt: "collect coins", claude, starterGame: starter, bin, rounds: 10 });
  assert.strictEqual(r.passed, true, JSON.stringify(r.verdict).slice(0, 300));
  assert.strictEqual(r.summary, "Collect coins.");
  assert.strictEqual(r.rounds, 5, "early finish was refused, then accepted after a passing playtest");
  assert.ok(r.files["sailor.project.json"], "project files returned");
  console.log("native-bridge: ok");
})().catch(e => { console.error(e); process.exit(1); });
