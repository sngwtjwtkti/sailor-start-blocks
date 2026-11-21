"use strict";
// Sailor's brain: Claude routes the idea to a game type, designs the game (spec), reviews screenshots like a
// picky art director, repairs problems, and (for quizzes) fact-checks every question blind.
const { FONT_IDS, ICON_IDS } = require("./spec.js");
const { GENRES, IDS } = require("./genres");
const { SVG_ARTIST, MODEL_ARTIST, ASSET_REVIEWER, VIEWS_LIST } = require("./assets/prompts.js");

const API = "https://api.anthropic.com/v1/messages";
// Credit metering: every Claude response is charged exactly. Before a call starts we reserve its worst-case price,
// so a call is never started that the wallet can't pay and is never cut off midway.
const { AsyncLocalStorage } = require("async_hooks");
const { referenceBody } = require("./reference-images.js");
const meterCtx = new AsyncLocalStorage();
class CreditsError extends Error { constructor(info) { super("OUT_OF_CREDITS"); this.code = "CREDITS"; this.info = info; } }
// Claude itself is unavailable (Sailor's Anthropic balance is empty, the key is rejected, or it stays overloaded).
// Builds pause with their state saved instead of failing, so nothing already paid for is thrown away.
class ProviderError extends Error { constructor(m) { super(m); this.code = "PROVIDER"; } }
class OutputLimitError extends Error { constructor(m) { super(m); this.code = "OUTPUT_LIMIT"; } }
class StopError extends Error { constructor() { super("STOPPED_BY_USER"); this.code = "STOPPED"; } }
const isStopped = () => { const m = meterCtx.getStore(); return !!(m && m.stopped); };
const isProviderDown = (status, text) => status === 401 || status === 403 || (status === 400 && /credit balance|billing|purchase credits/i.test(text || ""));
function withMeter(meter, fn) { return meterCtx.run(meter, fn); }
function estimateInput(body) {
  let images = 0;
  const txt = JSON.stringify([body.system, body.messages, body.tools], (k, v) => {
    if(v && v.type==='image' && v.source){images++;return {...v,source:{...v.source,data:''}};}
    return v;
  });
  // Conservative ceiling covers high-resolution Anthropic image inputs; actual usage settles normally.
  return Math.ceil(txt.length / 3) + images * 20000;
}
const MODEL = process.env.SAILOR_MODEL || "claude-sonnet-5-5";
const { salvage } = require("./salvage.js");
// Reviewers only grade (art screenshots, quiz facts) and never write game code, so they run on Haiku.
const REVIEW_MODEL = process.env.SAILOR_REVIEW_MODEL || "claude-haiku-4-5";
const FACT_MODEL = process.env.SAILOR_FACTCHECK_MODEL || "claude-haiku-4-5";

const DESIGNER_BASE = `You are the lead game designer at Sailor. A person describes a game in plain words and you design a complete, polished mobile game that Sailor's engine assembles from tested modules. You never write code. You fill in the game spec through the create_game_spec tool, and every field you write ships to real players.

What makes a Sailor game great:
- It is unmistakably the person's idea. Names, currency, characters, art and colors all come from their world. If they say "my kid loves dinosaurs and volcanoes", the game is about dinosaurs and volcanoes, never generic.
- Copy is short, warm and specific. Everything must fit on a phone. No filler, no exclamation spam, sentence case.
- Pick icons from this kit only: ${ICON_IDS.join(", ")}. Choose icons that read clearly as the thing; avoid reusing one when something closer exists.
- Fonts: choose one of ${FONT_IDS.join(", ")}. Rounded friendly fonts (Fredoka, Baloo 2, Nunito) for cozy or kids themes; Space Grotesk, Chakra Petch or Lexend for sci-fi, tech or sleek themes.
- Color is where most games go wrong (muddy or generic). Light, airy background from the setting; near-white surface; very dark ink (contrast 7:1 or better); one saturated confident accent that matches the theme; illustration colors that make the art look delicious against the background. Never pure #000000 or #FFFFFF, never neon-on-neon, never grey-on-grey. Every color should feel chosen.

Custom art: the icon kit is a safe fallback, but the most memorable games have bespoke visuals. For the one to four visuals that matter most (the hero, the main characters or objects, the signature thing in their idea), add a customArt entry: icon is the kit icon id it replaces (pick the closest one, it is the fallback), kind is "2d" (a crisp flat illustration, best for small icons, tiles and UI) or "3d" (a modeled object rendered as a sprite, best for hero pieces such as a ship, animal, building or vehicle), and brief says exactly what to draw: subject, key features, pose or view, mood. Example brief: "a three-masted pirate galleon, side view, tall cream sails, red trim, cannons along the hull, friendly and chunky". Do not request art for things the kit already shows well. Never put text or logos in a brief.

Monetization is optional and never gets in the way: a rewarded ad is fine, at most 2 in-app purchases priced $0.99 to $4.99, never pay-to-win and never anything that blocks progress.

Fit: if the idea matches this game type, fit is "direct". If it is another kind of game and was routed here as the closest match, turn it into the most faithful version of their world, set fit "adapted", and write fit_note as one honest sentence telling them what you made. If the request is not a game at all, or is sexual, hateful, harassing, demeaning about real people, or glorifies real-world violence, set fit "decline" and explain in fit_note. If children are mentioned, keep everything gentle and kid-safe.

When editing an existing game: keep every id, keep everything the person did not ask to change, and apply their request fully and visibly.`;

const REVIEWER = `You are Sailor's art director and QA lead. You look at screenshots of a freshly built mobile game and decide whether it is good enough to show the person who asked for it. You are picky in the way a great designer is picky: you care about whether it looks intentional, readable and delightful, and whether it matches the person's idea. You do not nitpick things a player would never notice. Some screenshots are captured mid-animation or with a dimmed background behind a dialog; judge the design, not the transition.

Score 1 to 10:
- idea_match: does it clearly look and read like what they asked for?
- visual_polish: do colors, illustrations and spacing feel intentional and attractive, not muddy, generic or broken?
- readability: is every piece of text easy to read on a phone, nothing cut off or overlapping?
- theme_coherence: do names, art and colors belong to one world?

blocking_issues: only real problems that should be fixed before showing the game (unreadable text, clashing or muddy colors, an illustration that doesn't fit the theme, overlapping elements, names that don't match the idea, copy mistakes). For each, give a concrete fix expressed in spec terms (which palette color to change to what hex, which icon to use instead, which name to rewrite). Empty list if none.

summary_for_user: one or two plain sentences from Sailor to the person describing what was built, in a warm, confident voice. No emojis, no hype words.`;

const ROUTER = `You are Sailor's front desk. A person describes a game they want. Sailor can build these game types:

${IDS.map(id => "- " + id + ": " + GENRES[id].blurb).join("\n")}

Pick the type that matches how the idea would naturally be played:
- trivia, "quiz me on...", knowledge or test-yourself ideas → quiz
- swap, match, candy, gems, puzzle levels → match3
- flappy, endless runner, one-tap dodging, jumping obstacles, "how far can I go" → runner
- tycoon, clicker, idle, building up a business, empire, farm or shop that grows → idle
- Anything else, and every 3D game, goes to open: shooters, racing, platformers, RPGs, card and board games, physics games, rhythm, simulations, strategy, word games, classic arcade games, and any original mechanic. open means Claude writes the whole game from scratch, so it can build anything.
Prefer a template only when the idea clearly IS that template (it is faster, cheaper and proven). If the person describes specific mechanics a template cannot express, or asks for 3D, or names a particular kind of game that is not one of the templates, choose open. When unsure between a template and open, choose open.
Choose "decline" only if the request is not a game at all, or is sexual, hateful, harassing, demeaning about real people, or glorifies real-world violence.
Always write a short reason.`;

const FACTCHECK = `You are a meticulous fact-checker for a trivia game. You will see questions with four options each, in order. For every question, pick the option that is correct. Mark confidence "sure" only if the question has exactly one well-established correct answer that does not depend on today's date. Mark "unsure" and describe the issue if the question is ambiguous, has two defensible answers, has a wrong or missing correct answer, depends on recent events or records that change, or you are not certain. Never guess. Answer every question.`;

const REVIEW_TOOL = {
  name: "review_game", description: "Submit the review of the built game.",
  input_schema: {
    type: "object", required: ["scores", "blocking_issues", "summary_for_user"],
    properties: {
      scores: { type: "object", required: ["idea_match", "visual_polish", "readability", "theme_coherence"], properties: {
        idea_match: { type: "integer", minimum: 1, maximum: 10 }, visual_polish: { type: "integer", minimum: 1, maximum: 10 },
        readability: { type: "integer", minimum: 1, maximum: 10 }, theme_coherence: { type: "integer", minimum: 1, maximum: 10 } } },
      blocking_issues: { type: "array", maxItems: 8, items: { type: "object", required: ["problem", "fix"], properties: { problem: { type: "string" }, fix: { type: "string" } } } },
      summary_for_user: { type: "string", maxLength: 300 }
    }
  }
};
const ROUTE_TOOL = {
  name: "route_idea", description: "Choose the Sailor game type for this idea.",
  input_schema: { type: "object", required: ["genre", "reason"], properties: {
    genre: { type: "string", enum: IDS.concat(["decline"]) },
    reason: { type: "string", maxLength: 200 },
    note_for_user: { type: "string", maxLength: 220, description: "Only when declining: one kind sentence to the person." } } }
};
const FACT_TOOL = {
  name: "answer_quiz", description: "Submit your answer and confidence for every question.",
  input_schema: { type: "object", required: ["answers"], properties: { answers: { type: "array", items: { type: "object", required: ["i", "answer", "confidence"], properties: {
    i: { type: "integer", minimum: 0 }, answer: { type: "integer", minimum: 0, maximum: 3 }, confidence: { type: "string", enum: ["sure", "unsure"] }, issue: { type: "string", maxLength: 160 } } } } } }
};
const specTool = genre => ({ name: "create_game_spec", description: "Submit the complete game spec Sailor will assemble.", input_schema: GENRES[genre].schema });
const designerFor = genre => DESIGNER_BASE + "\n\n" + GENRES[genre].designerNotes;

// Streams every request so long game files (up to 64k tokens) never hit the non-streaming time limit.
async function readStream(res, onDelta) {
  let lastTick = 0;
  const msg = { content: [], usage: {}, stop_reason: null };
  const dec = new TextDecoder(); let buf = "";
  const handle = ev => {
    if (ev.type === "message_start") { msg.usage = Object.assign({}, ev.message.usage); }
    else if (ev.type === "content_block_start") { const b = Object.assign({}, ev.content_block); if (b.type === "tool_use") { b._json = ""; b.input = {}; } if (b.type === "text") b.text = b.text || ""; msg.content[ev.index] = b; }
    else if (ev.type === "content_block_delta") { const b = msg.content[ev.index]; if (!b) return; if (ev.delta.type === "text_delta") b.text += ev.delta.text; else if (ev.delta.type === "input_json_delta") { b._json += ev.delta.partial_json; if (onDelta && Date.now() - lastTick > 1500) { lastTick = Date.now(); try { onDelta(b._json, b.name); } catch (e) {} } } }
    else if (ev.type === "content_block_stop") { const b = msg.content[ev.index]; if (b && b.type === "tool_use") { try { b.input = b._json ? JSON.parse(b._json) : {}; delete b._json; } catch (e) { b._broken = true; } } }
    else if (ev.type === "message_delta") { if (ev.delta && ev.delta.stop_reason) msg.stop_reason = ev.delta.stop_reason; if (ev.usage) Object.assign(msg.usage, ev.usage); }
    else if (ev.type === "error") { throw new Error("Claude busy (stream " + (ev.error && ev.error.type) + ")"); }
  };
  try { for await (const chunk of res.body) {
    buf += dec.decode(chunk, { stream: true });
    let i;
    while ((i = buf.indexOf("\n\n")) >= 0) {
      const block = buf.slice(0, i); buf = buf.slice(i + 2);
      const data = block.split("\n").filter(l => l.startsWith("data:")).map(l => l.slice(5).trim()).join("");
      if (data) handle(JSON.parse(data));
    }
  } } catch (e) { e.usage = msg.usage; throw e; }
  // A tool call whose JSON was cut off is not submitted, but its raw text is kept so completed files can be salvaged.
  const cut = msg.content.find(b => b && b.type === "tool_use" && (b._broken || typeof b._json === "string"));
  if (cut) msg.partial = { id: cut.id, name: cut.name, json: cut._json || "" };
  msg.content = msg.content.filter(b => b && !b._broken && typeof b._json !== "string");
  return msg;
}
// Prompt caching: identical prefixes (instructions, tool schema, conversation so far) are billed at ~10% on reuse.
// Same model, same prompt, same output — only the bill changes.
const EPH = { type: "ephemeral" };
function withCache(body) {
  const b = Object.assign({}, body);
  if (typeof b.system === "string" && b.system) b.system = [{ type: "text", text: b.system, cache_control: EPH }];
  if (Array.isArray(b.tools) && b.tools.length) b.tools = b.tools.map((t, i) => i === b.tools.length - 1 ? Object.assign({}, t, { cache_control: EPH }) : t);
  if (Array.isArray(b.messages) && b.messages.length) {
    b.messages = b.messages.slice();
    const i = b.messages.length - 1, m = b.messages[i];
    const content = typeof m.content === "string" ? [{ type: "text", text: m.content }] : (m.content || []).slice();
    if (content.length) { content[content.length - 1] = Object.assign({}, content[content.length - 1], { cache_control: EPH }); b.messages[i] = Object.assign({}, m, { content }); }
  }
  return b;
}
// Anthropic rejects empty image blocks; strip them everywhere (incl. saved checkpoints) so a failed screenshot can never wedge a build.
function dropEmptyImages(body) {
  const bad = b => b && b.type === "image" && (!b.source || (b.source.type === "base64" && !(typeof b.source.data === "string" && b.source.data.length > 100)));
  const clean = arr => { const out = []; for (let i = 0; i < arr.length; i++) { const b = arr[i];
      if (bad(b)) { const prev = out[out.length - 1]; if (prev && prev.type === "text" && /^(Screenshot|Screen):/.test(prev.text || "")) out.pop(); continue; }
      if (b && b.type === "tool_result" && Array.isArray(b.content)) { const c = clean(b.content); out.push({ ...b, content: c.length ? c : [{ type: "text", text: "(no screenshot)" }] }); continue; }
      out.push(b); } return out; };
  if (!body || !Array.isArray(body.messages)) return body;
  return { ...body, messages: body.messages.map(m => Array.isArray(m.content) ? { ...m, content: (c => c.length ? c : [{ type: "text", text: "(empty)" }])(clean(m.content)) } : m) };
}

async function rawCall(body, opts = {}) {
  const key = process.env.ANTHROPIC_API_KEY;
  if (!key) throw new Error("ANTHROPIC_API_KEY is not set");
  const meter = meterCtx.getStore();
  body = dropEmptyImages(body);
  body = withCache(opts.references ? referenceBody(body, meter?.referenceImages) : body);
  let lastErr;
  for (let attempt = 0; attempt < 6; attempt++) {
    if (meter && meter.stopped) throw new StopError();
    let hold = null;
    if (meter) { hold = await meter.begin(body.model, estimateInput(body), body.max_tokens || 8000); if (!hold.ok) throw new CreditsError(hold); }
    let charged = false, streamStarted = false;
    const charge = async u => { if (!meter || charged) return; charged = true; await meter.end(hold.hold, body.model, u || {}); };
    const ctrl = new AbortController(); const timer = setTimeout(() => ctrl.abort(), 20 * 60 * 1000);
    // Stop means stop: the moment the owner taps Stop, the Claude stream is cut so no more tokens are generated or billed.
    const stopWatch = meter ? setInterval(() => { if (meter.stopped) ctrl.abort(); }, 500) : null;
    try {
      const res = await fetch(API, { method: "POST", signal: ctrl.signal, headers: { "content-type": "application/json", "x-api-key": key, "anthropic-version": "2023-06-01" }, body: JSON.stringify(Object.assign({}, body, { stream: true })) });
      if (res.status === 429 || res.status === 529 || res.status >= 500) { await charge({}); lastErr = new Error("Claude busy (" + res.status + ")"); await sleep(2000 * Math.pow(2, attempt)); continue; }
      if (!res.ok) { const out = await res.json().catch(() => ({})); const m = out.error && out.error.message || "unknown"; if (isProviderDown(res.status, m)) throw new ProviderError("Claude unavailable " + res.status + ": " + m); throw new Error("Claude error " + res.status + ": " + m); }
      streamStarted = true;
      const msg = await readStream(res, opts.onDelta);
      await charge(msg.usage);
      return msg;
    } catch (e) {
      lastErr = e;
      await charge(e.usage || {}).catch(() => {});
      if (meter && meter.stopped) throw new StopError();
      // A stream may already have incurred cost. Never automatically replay that paid request.
      if (streamStarted) throw new ProviderError("Claude stream interrupted; saved progress needs continuation: " + e.message);
      if (e.code === "PROVIDER" || e.code === "CREDITS" || /Claude error 4\d\d/.test(e.message)) throw e;
      await sleep(2000 * (attempt + 1));
    } finally { clearTimeout(timer); if (stopWatch) clearInterval(stopWatch); }
  }
  throw new ProviderError("Claude stayed unavailable: " + (lastErr ? lastErr.message : "request failed"));
}
// Newer Claude models reject a forced tool_choice ("tool"/"any"). Try forcing first; if the model refuses,
// remember that and fall back to tool_choice "auto" with a firm instruction, nudging once more if needed.
const noForced = new Set();
// `tools` lists every tool offered (kept identical across turns so the cached prefix stays valid); `tool` is the one required,
// or `accept` lists every tool name that is a valid answer (Claude chooses, e.g. reading files before editing them).
async function toolCall({ model, system, messages, tool, tools, accept, maxTokens, onDelta, references }) {
  const o = { onDelta, references };
  const list = tools && tools.length ? tools : [tool];
  const names = accept && accept.length ? accept : [tool.name];
  const find = b => (b.content || []).find(c => c.type === "tool_use" && names.includes(c.name));
  if (!noForced.has(model)) {
    try { return await rawCall({ model, max_tokens: maxTokens, system, tools: list, tool_choice: names.length > 1 ? { type: "any" } : { type: "tool", name: tool.name }, messages }, o); }
    catch (e) { if (!/tool_choice/i.test(e.message)) throw e; noForced.add(model); }
  }
  const which = names.length > 1 ? "one of these tools: " + names.join(", ") + "," : "the " + tool.name + " tool";
  const sys = system + "\n\nYou must answer by calling " + which + " exactly once. Do not reply with plain text.";
  let body = await rawCall({ model, max_tokens: maxTokens, system: sys, tools: list, tool_choice: { type: "auto" }, messages }, o);
  if (!find(body) && body.stop_reason !== "max_tokens") {
    const said = (body.content || []).filter(c => c.type === "text" && c.text);
    const nudged = messages.concat([{ role: "assistant", content: said.length ? said : [{ type: "text", text: "(no tool call)" }] }, { role: "user", content: "Call " + which + " now with your complete answer." }]);
    const again = await rawCall({ model, max_tokens: maxTokens, system: sys, tools: list, tool_choice: { type: "auto" }, messages: nudged }, o);
    again.usage = { input_tokens: ((body.usage || {}).input_tokens || 0) + ((again.usage || {}).input_tokens || 0), output_tokens: ((body.usage || {}).output_tokens || 0) + ((again.usage || {}).output_tokens || 0) };
    body = again;
  }
  return body;
}
async function call({ model, system, messages, tool, maxTokens = 8000, references = false }) {
  const body = await toolCall({ model, system, messages, tool, maxTokens, references });
  const use = (body.content || []).find(c => c.type === "tool_use" && c.name === tool.name);
  if (!use) throw new Error("Claude returned no " + tool.name + " result");
  return { input: use.input, usage: body.usage || {} };
}
// One turn of a multi-turn conversation where Claude must answer with the given tool. Returns the tool_use block so it can be replayed.
// A cut-off answer is never regenerated here; finished files inside it are salvaged (already paid for) and the builder continues.
async function converse({ system, messages, tool, tools, accept, maxTokens, onDelta }) {
  const model = process.env.SAILOR_OPEN_MODEL || MODEL;
  const names = accept && accept.length ? accept : [tool.name];
  // Answers that may write whole files get room for them; edit-only answers stay small.
  if (!maxTokens) maxTokens = names.some(n => n === "write_files" || n === "submit_project" || n === "submit_game" || n === "add_code") ? Number(process.env.SAILOR_FILE_TOKENS || 24000) : 10000;
  const body = await toolCall({ model, system, messages, tool, tools, accept, maxTokens, onDelta, references: true });
  const usage = { input_tokens: (body.usage || {}).input_tokens || 0, output_tokens: (body.usage || {}).output_tokens || 0 };
  const use = (body.content || []).find(c => c.type === "tool_use" && names.includes(c.name));
  if (use && body.stop_reason !== "max_tokens") return { use: { type: "tool_use", id: use.id, name: use.name, input: use.input }, usage };
  const saved = body.partial && names.includes(body.partial.name) ? salvage(body.partial) : null;
  if (saved) {
    const files = saved.use.name === "edit_game" ? Array.from(new Set(saved.use.input.edits.map(e => e.file))) : saved.use.input.files.map(f => f.path);
    const salvaged = { files, cut: saved.cut, kind: saved.use.name };
    if (saved.partial) salvaged.partial = { path: saved.partial.path, lines: saved.partial.lines, tail: saved.partial.tail };
    return { use: saved.use, usage, salvaged };
  }
  const err = new OutputLimitError("Claude's answer did not fit or contain a usable tool; continue with smaller files, not the same oversized answer"); err.usage = usage; throw err;
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
const stripInternal = spec => { const s = JSON.parse(JSON.stringify(spec)); delete s.id; delete s.genre; return s; };

function route(prompt, request) {
  return call({ model: MODEL, system: ROUTER, tool: ROUTE_TOOL, maxTokens: 600,
    messages: [{ role: "user", content: "The person's idea:\n\n" + prompt + (request ? "\n\nThey also said: " + request : "") }] });
}
function designNew(genre, prompt) {
  return call({ model: MODEL, system: designerFor(genre), tool: specTool(genre), references: true,
    messages: [{ role: "user", content: "The person's idea:\n\n" + prompt + "\n\nDesign the game." }] });
}
function designEdit(genre, prompt, spec, request) {
  return call({ model: MODEL, system: designerFor(genre), tool: specTool(genre), references: true,
    messages: [{ role: "user", content: "Original idea:\n" + prompt + "\n\nCurrent game spec:\n" + JSON.stringify(stripInternal(spec)) + "\n\nThe person now asks:\n" + request + "\n\nReturn the full updated spec." }] });
}
function repair(genre, prompt, spec, problems) {
  return call({ model: MODEL, system: designerFor(genre), tool: specTool(genre),
    messages: [{ role: "user", content: "Original idea:\n" + prompt + "\n\nCurrent game spec:\n" + JSON.stringify(stripInternal(spec)) + "\n\nSailor's checks found these problems. Fix every one of them, change nothing else, and return the full spec:\n- " + problems.join("\n- ") }] });
}
// Facts read from the code itself, so the reviewer never guesses a game's technology from small software-rendered screenshots.
function techFacts(spec) {
  const js = spec && spec.game && spec.game.files && spec.game.files.js;
  if (typeof js !== "string" || !js) return "";
  const files = (js.match(/^\/\/ @file (\S+)/gm) || []).map(l => l.slice(9));
  const L = ["TECHNOLOGY (read from the game's code, this is a fact, not a guess): " + js.split("\n").length.toLocaleString("en-US") + " lines in " + Math.max(files.length, 1) + " files" + (files.length ? " (" + files.slice(0, 30).join(", ") + ")" : "") + "."];
  if (/new\s+Studio\.World\s*\(/.test(js)) L.push("It renders a real-time 3D world with Sailor Studio (three.js): filmic lighting, soft shadows, a follow camera, joystick, action pads and a mobile HUD. It is real 3D; judge it against polished store mobile games.");
  if (/new\s+Sailor3D\.World\s*\(/.test(js)) L.push("It renders a real-time 3D world with Sailor3D Live: a perspective camera moving through a 3D scene, with an intentional toon art style (flat shading, outlines, fog). Do NOT call it 2D, isometric or a side-scroller because of that art style; judge how well the 3D world, camera and movement deliver the idea.");
  return L.join(" ");
}
function review(prompt, spec, screenshots) {
  const facts = techFacts(spec);
  const content = [{ type: "text", text: "The person asked for:\n" + prompt + "\n\nGame: " + spec.title + " (" + (spec.theme && spec.theme.setting || "") + "), a " + GENRES[spec.genre || "idle"].label + "." + (facts ? "\n\n" + facts : "") + "\n\nScreens follow (captured by a headless software renderer on small phone screens): " + screenshots.map(s => s.name).join(", ") + "." }];
  screenshots.forEach(s => { content.push({ type: "text", text: "Screen: " + s.name }); content.push({ type: "image", source: { type: "base64", media_type: "image/png", data: s.png } }); });
  // Open-ended games are judged by the main model: a cheap reviewer misreading a real 3D game discards an hour of paid work.
  const model = spec.genre === "open" ? (process.env.SAILOR_OPEN_REVIEW_MODEL || MODEL) : REVIEW_MODEL;
  return call({ model, system: REVIEWER, tool: REVIEW_TOOL, maxTokens: 2000, messages: [{ role: "user", content }] });
}
// Blind check: the model never sees which option the designer marked correct.
function factCheck(topic, questions) {
  const body = questions.map((q, i) => i + ". " + q.q + "\n" + q.options.map((o, k) => "   " + "ABCD"[k] + ") " + o).join("\n")).join("\n\n");
  return call({ model: FACT_MODEL, system: FACTCHECK, tool: FACT_TOOL, maxTokens: 6000,
    messages: [{ role: "user", content: "Quiz topic: " + topic + "\n\n" + body }] });
}


/* ---------- Asset Studio: Claude draws, sees its own render, and fixes it ---------- */
const SVG_TOOL = { name: "submit_svg", description: "Submit the SVG drawing (inner markup only, 64x64 viewBox).",
  input_schema: { type: "object", required: ["svg", "notes"], properties: { svg: { type: "string", maxLength: 14000 }, notes: { type: "string", maxLength: 300, description: "One sentence on what you drew and what you changed." } } } };
const MODEL_TOOL = { name: "submit_model", description: "Submit the 3D model code.",
  input_schema: { type: "object", required: ["code", "view", "notes"], properties: { code: { type: "string", maxLength: 24000 }, view: { type: "string", enum: VIEWS_LIST, description: "The camera view that shows this model best." }, notes: { type: "string", maxLength: 300 } } } };
const ASSET_REVIEW_TOOL = { name: "review_asset", description: "Submit the art director's review.",
  input_schema: { type: "object", required: ["scores", "blocking_issues"], properties: {
    scores: { type: "object", required: ["recognizable", "form", "shading", "color", "brief_match", "small_size"], properties: Object.fromEntries(["recognizable", "form", "shading", "color", "brief_match", "small_size"].map(k => [k, { type: "integer", minimum: 1, maximum: 10 }])) },
    blocking_issues: { type: "array", maxItems: 6, items: { type: "object", required: ["problem", "fix"], properties: { problem: { type: "string" }, fix: { type: "string" } } } } } } };
const b64 = u => u.replace(/^data:image\/png;base64,/, "");
const imageBlocks = imgs => (imgs || []).flatMap(i => [{ type: "text", text: i.label }, { type: "image", source: { type: "base64", media_type: "image/png", data: b64(i.png) } }]);
const palText = p => Object.entries(p).map(([k, v]) => k + " " + v).join(", ");

function drawSvg({ brief, palette, setting, prev, problems }) {
  const content = [{ type: "text", text: "Draw this asset: " + brief + "\nGame world: " + (setting || "a friendly casual mobile game") + "\nCurrent theme colors (they will change per game, so use the variables): " + palText(palette) }];
  if (prev) {
    content.push({ type: "text", text: "Your previous SVG:\n" + prev.svg + "\n\nThis is what it rendered like:" }); content.push(...imageBlocks(prev.images));
    content.push({ type: "text", text: "Problems to fix:\n- " + problems.join("\n- ") + "\n\nResubmit the complete corrected SVG." });
  }
  return call({ model: MODEL, system: SVG_ARTIST, tool: SVG_TOOL, maxTokens: 6000, messages: [{ role: "user", content }] });
}
function drawModel({ brief, palette, setting, prev, problems }) {
  const content = [{ type: "text", text: "Model this asset: " + brief + "\nGame world: " + (setting || "a friendly casual mobile game") + "\nPalette (hex): " + palText(palette) }];
  if (prev) {
    content.push({ type: "text", text: "Your previous code:\n" + prev.code + "\n\nThis is what it rendered like:" }); content.push(...imageBlocks(prev.images));
    content.push({ type: "text", text: "Problems to fix:\n- " + problems.join("\n- ") + "\n\nResubmit the complete corrected code." });
  }
  return call({ model: MODEL, system: MODEL_ARTIST, tool: MODEL_TOOL, maxTokens: 9000, messages: [{ role: "user", content }] });
}
function reviewAsset({ kind, brief, images, metrics }) {
  const content = [{ type: "text", text: "Brief: " + brief + "\nType: " + (kind === "3d" ? "3D model rendered to a sprite" : "2D SVG icon") + "\nMeasured: " + JSON.stringify(metrics) }, ...imageBlocks(images)];
  return call({ model: REVIEW_MODEL, system: ASSET_REVIEWER, tool: ASSET_REVIEW_TOOL, maxTokens: 1500, messages: [{ role: "user", content }] });
}

module.exports = { dropEmptyImages, withMeter, StopError, isStopped, CreditsError, ProviderError, OutputLimitError, isProviderDown, estimateInput, route, designNew, designEdit, repair, review, factCheck, drawSvg, drawModel, reviewAsset, converse, DESIGNER_BASE, REVIEWER, ROUTER };
