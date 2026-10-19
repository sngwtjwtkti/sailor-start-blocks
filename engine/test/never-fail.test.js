"use strict";
// Paid work is never thrown away: playable games ship, unfinished ones pause with more rounds, redeploys hand off.
const assert = require("assert");
const fs = require("fs");
const claude = require("../src/claude.js");
const { buildOpenGame } = require("../src/open/agent.js");
const open = require("../src/genres/open.js");
const { runBuild } = require("../src/pipeline.js");

const quiet = { info() {}, warn() {}, error() {} };
const prev = { title: "Web City", summary: "Swing through a 3D city", theme: { setting: "city", font: "Baloo 2", palette: { bg: "#F6E7C8", surface: "#FFF8EC", ink: "#2A1B14", accent: "#D9482B", art1: "#B5693B", art2: "#33211A", art3: "#F2E4CC", scene: "#8BCB5E" } }, sound: { enabled: true, style: "soft" }, game: { files: { js: "// @file main.js\n// == World ==\nconst W = new Sailor3D.World(canvas, {});\nlet n = 1;\nKit.hooks({ state: () => ({ mode: 'play' }), act: () => {} });", css: "", html: "" }, playtest: JSON.parse(fs.readFileSync(__dirname + "/../library/examples/pocket-breaker/playtest.json", "utf8")) } };
const edit = (a = "// == World ==", b = "// == World ==") => ({ use: { type: "tool_use", id: "e" + Math.random(), name: "edit_game", input: { edits: [{ file: "main.js", find: a, replace: b }] } }, usage: {} });

(async () => {
  const qaBefore = open.qa;
  try {
    // 1. A game that plays but never reaches the review bar ships its best version with what's left, never "failed".
    open.qa = async () => ({ passed: true, failures: [], warnings: [], checks: [], screenshots: [] });
    let k = 0, reviews = 0;
    const out = await buildOpenGame({ prompt: "Spider-Man", request: "fully 3d", prevSpec: prev, gameId: "g", rounds: 3, log: quiet, claude: {
      converse: async () => (++k, edit()),
      review: async () => { reviews++; return { input: { scores: { idea_match: 5, visual_polish: 6, readability: 8, theme_coherence: 8 }, blocking_issues: [{ problem: "Needs more missions.", fix: "add" }] }, usage: {} }; }
    } });
    assert.strictEqual(reviews, 3, "every round was reviewed");
    assert.ok(out.spec && out.spec.game.files.js.includes("Sailor3D"), "the best playable version is shipped");
    assert.deepStrictEqual(out.remaining, ["Needs more missions."], "what is still open is reported honestly");

    // 2. Nothing playable yet: continues automatically once (2x rounds), then pauses with more rounds granted.
    open.qa = async () => ({ passed: false, failures: ["The game froze"], warnings: [], checks: [], screenshots: [] });
    let calls = 0, err;
    try { await buildOpenGame({ prompt: "x", prevSpec: prev, gameId: "g", rounds: 2, log: quiet, claude: { converse: async () => (++calls, edit()) } }); } catch (e) { err = e; }
    assert.strictEqual(calls, 4, "rounds were extended automatically once before pausing");
    assert.strictEqual(err && err.code, "ROUNDS", "an unfinished game pauses, it is never marked failed");
    assert.strictEqual(err.checkpoint.round, 5); assert.strictEqual(err.checkpoint.limit, 6);
    let more = 0;
    try { await buildOpenGame({ prompt: "x", prevSpec: prev, gameId: "g", rounds: 2, resume: JSON.parse(JSON.stringify(err.checkpoint)), log: quiet, claude: { converse: async () => (more++, edit()) } }); } catch (e) { err = e; }
    assert.strictEqual(more, 2, "Continue really grants more rounds from the checkpoint");

    // 3. A checkpoint whose rounds are used up but holds a playable game ships it with zero new Claude calls.
    const best = { spec: open.prepare(JSON.parse(JSON.stringify(prev)), "g").spec, qa: { checks: [], warnings: [] }, rev: { scores: { idea_match: 4 }, blocking_issues: [] }, min: 4, rounds: 5 };
    const shipped = await buildOpenGame({ prompt: "x", prevSpec: prev, gameId: "g", rounds: 5, resume: { messages: [], round: 6, best, cur: prev, draft: false, parts: 1 }, log: quiet, claude: { converse: async () => { throw new Error("must not call Claude"); } } });
    assert.strictEqual(shipped.spec, best.spec);
  } finally { open.qa = qaBefore; }

  // 4. Open games are judged by the main model and told the code's real technology.
  const fetchBefore = global.fetch, keyBefore = process.env.ANTHROPIC_API_KEY; let sent;
  process.env.ANTHROPIC_API_KEY = "test-key";
  global.fetch = async (url, o) => { sent = JSON.parse(o.body); const ev = [{ type: "message_start", message: { usage: {} } }, { type: "content_block_start", index: 0, content_block: { type: "tool_use", id: "r", name: "review_game" } }, { type: "content_block_delta", index: 0, delta: { type: "input_json_delta", partial_json: JSON.stringify({ scores: { idea_match: 9, visual_polish: 9, readability: 9, theme_coherence: 9 }, blocking_issues: [], summary_for_user: "ok" }) } }, { type: "content_block_stop", index: 0 }, { type: "message_delta", delta: { stop_reason: "tool_use" }, usage: { output_tokens: 10 } }]; return new Response(ev.map(e => "data: " + JSON.stringify(e) + "\n\n").join("")); };
  try {
    await claude.review("Spider-Man", { title: "Web City", genre: "open", theme: {}, game: prev.game }, []);
    assert.ok(!/haiku/.test(sent.model), "open games are not reviewed by the cheap model");
    assert.ok(JSON.stringify(sent.messages).includes("real-time 3D world with Sailor3D Live"), "the reviewer is told the game is real 3D");
  } finally { global.fetch = fetchBefore; if (keyBefore === undefined) delete process.env.ANTHROPIC_API_KEY; else process.env.ANTHROPIC_API_KEY = keyBefore; }

  // 5. A worker shutting down puts the build back in line (still running for the person) instead of pausing it.
  const T = { builds: [{ id: "b1", game_id: "g1", owner_id: "u", message_id: "m1", status: "queued", request: "fully 3d", worker: null }], messages: [{ id: "m1" }], games: [{ id: "g1", owner_id: "u", prompt: "Spider-Man" }], game_versions: [{ game_id: "g1", version: 1, manifest: { spec: Object.assign({ genre: "open" }, prev) } }] };
  const match = (row, q) => q.split("&").every(p => { const [k, v] = p.split("="); if (!v || k === "select" || k === "order" || k === "limit") return true; if (v.startsWith("eq.")) return String(row[k]) === v.slice(3); if (v === "not.is.null") return row[k] != null; if (v.startsWith("in.")) return v.slice(4, -1).split(",").includes(String(row[k])); return true; });
  const db = { q: s => s, claim: async (id, w) => { const b = T.builds.find(x => x.id === id && x.status === "queued"); if (!b) return null; Object.assign(b, { status: "running", worker: w }); return { ...b }; },
    one: async (t, q) => (T[t] || []).find(r => match(r, q)) || null, list: async (t, q) => (T[t] || []).filter(r => match(r, q)),
    update: async (t, q, v) => { const rows = (T[t] || []).filter(r => match(r, q)); rows.forEach(r => Object.assign(r, v)); return rows; },
    upload: async () => {}, insert: async () => {}, rpc: async () => ({ ok: true, hold: "h" }), download: async () => "{}" };
  let draining = false;
  const cl = { withMeter: claude.withMeter, converse: async () => { draining = true; await new Promise(r => setTimeout(r, 3500)); return edit(); }, review: async () => { throw new Error("unreachable"); } };
  open.qa = async () => ({ passed: false, failures: ["x"], warnings: [], checks: [], screenshots: [] });
  // The in-flight answer finishes; the next paid call is refused because this worker is draining.
  const realConverse = cl.converse; let n = 0;
  cl.converse = async a => { n++; if (n === 1) return realConverse(a); if (claude.isStopped()) throw new claude.StopError(); throw new Error("a paid call started while draining"); };
  try {
    const r = await runBuild("b1", { db, claude: cl, browser: null, workerId: "w1", log: quiet, draining: () => draining });
    assert.deepStrictEqual(r, { handedOff: true });
    assert.strictEqual(T.builds[0].status, "queued", "the next worker picks it up straight away");
    assert.strictEqual(T.messages[0].state, "running", "the person never sees a pause");
  } finally { open.qa = qaBefore; }
  console.log("Never fail: playable games ship, unfinished ones keep going, reviews know 3D, redeploys hand off");
})().catch(e => { console.error(e); process.exit(1); });
