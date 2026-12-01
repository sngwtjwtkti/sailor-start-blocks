"use strict";
// Claude drives the native engine through its tools until a playtest passes (or rounds run out).
const { TOOLS, FINISH } = require("./tools.js");

const SYSTEM = `You are Sailor's game builder on the native engine. Read list_kits and the kit docs first and only use kits marked working. Build the person's game by patching the project, run check until it is clean, then playtest with their prompt. Fix every failed check. Call finish only after a playtest passed. Never claim features the kit list marks missing; say what you built instead.`;

async function buildWithTools({ host, claude, prompt, request, rounds = 24, log = console, onStep }) {
  const messages = [{ role: "user", content: "The person's idea:\n\n" + prompt + (request ? "\n\nThey also said: " + request : "") + "\n\nBuild it." }];
  const tools = TOOLS.concat([FINISH]), accept = tools.map(t => t.name);
  let passed = false, last = null, summary = "";
  for (let round = 1; round <= rounds; round++) {
    const { use } = await claude.converse({ system: SYSTEM, messages, tool: FINISH, tools, accept });
    messages.push({ role: "assistant", content: [use] });
    if (use.name === "finish") {
      if (!passed) { messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: use.id, is_error: true, content: "A playtest has not passed yet. Run playtest and fix what fails." }] }); continue; }
      summary = String(use.input.summary || "").slice(0, 400); return { passed, summary, rounds: round, verdict: last };
    }
    if (use.name === "playtest" && !use.input.prompt) use.input.prompt = prompt;
    let res;
    try { res = await host.call(use.name, use.input || {}); } catch (e) { res = { ok: false, error: e.message }; }
    if (use.name === "playtest") { passed = res.ok === true; last = res.verdict || null; }
    if (use.name === "patch_project" || use.name === "write_file" || use.name === "edit_file") { if (res.ok) passed = false; } // any change invalidates the last playtest
    if (onStep) onStep(use.name, res);
    messages.push({ role: "user", content: [{ type: "tool_result", tool_use_id: use.id, content: JSON.stringify(res).slice(0, 30000) }] });
  }
  return { passed: false, summary: "", rounds, verdict: last, outOfRounds: true };
}
module.exports = { buildWithTools, SYSTEM };
