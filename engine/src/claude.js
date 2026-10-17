"use strict";
// Sailor's brain: Claude routes the idea to a game type, designs the game (spec), reviews screenshots like a
// picky art director, repairs problems, and (for quizzes) fact-checks every question blind.
const { FONT_IDS, ICON_IDS } = require("./spec.js");
const { GENRES, IDS } = require("./genres");
const { SVG_ARTIST, MODEL_ARTIST, ASSET_REVIEWER, VIEWS_LIST } = require("./assets/prompts.js");

const API = "https://api.anthropic.com/v1/messages";
const MODEL = process.env.SAILOR_MODEL || "claude-sonnet-5-5";
const REVIEW_MODEL = process.env.SAILOR_REVIEW_MODEL || MODEL;
const FACT_MODEL = process.env.SAILOR_FACTCHECK_MODEL || MODEL;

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

async function rawCall(body) {
  const key = process.env.ANTHROPIC_API_KEY;
  if (!key) throw new Error("ANTHROPIC_API_KEY is not set");
  let lastErr;
  for (let attempt = 0; attempt < 4; attempt++) {
    const ctrl = new AbortController(); const timer = setTimeout(() => ctrl.abort(), 300000);
    try {
      const res = await fetch(API, { method: "POST", signal: ctrl.signal, headers: { "content-type": "application/json", "x-api-key": key, "anthropic-version": "2023-06-01" }, body: JSON.stringify(body) });
      const out = await res.json().catch(() => ({}));
      if (res.status === 429 || res.status === 529 || res.status >= 500) { lastErr = new Error("Claude busy (" + res.status + ")"); await sleep(2000 * Math.pow(2, attempt)); continue; }
      if (!res.ok) throw new Error("Claude error " + res.status + ": " + (out.error && out.error.message || "unknown"));
      return out;
    } catch (e) {
      lastErr = e;
      if (e.name === "AbortError") { await sleep(1000); continue; }
      if (/Claude error 4\d\d/.test(e.message)) throw e;
      await sleep(1500 * (attempt + 1));
    } finally { clearTimeout(timer); }
  }
  throw lastErr || new Error("Claude request failed");
}
// Newer Claude models reject a forced tool_choice ("tool"/"any"). Try forcing first; if the model refuses,
// remember that and fall back to tool_choice "auto" with a firm instruction, nudging once more if needed.
const noForced = new Set();
async function toolCall({ model, system, messages, tool, maxTokens }) {
  const find = b => (b.content || []).find(c => c.type === "tool_use" && c.name === tool.name);
  if (!noForced.has(model)) {
    try { return await rawCall({ model, max_tokens: maxTokens, system, tools: [tool], tool_choice: { type: "tool", name: tool.name }, messages }); }
    catch (e) { if (!/tool_choice/i.test(e.message)) throw e; noForced.add(model); }
  }
  const sys = system + "\n\nYou must answer by calling the " + tool.name + " tool exactly once. Do not reply with plain text.";
  let body = await rawCall({ model, max_tokens: maxTokens, system: sys, tools: [tool], tool_choice: { type: "auto" }, messages });
  if (!find(body) && body.stop_reason !== "max_tokens") {
    const said = (body.content || []).filter(c => c.type === "text" && c.text);
    const nudged = messages.concat([{ role: "assistant", content: said.length ? said : [{ type: "text", text: "(no tool call)" }] }, { role: "user", content: "Call the " + tool.name + " tool now with your complete answer." }]);
    const again = await rawCall({ model, max_tokens: maxTokens, system: sys, tools: [tool], tool_choice: { type: "auto" }, messages: nudged });
    again.usage = { input_tokens: ((body.usage || {}).input_tokens || 0) + ((again.usage || {}).input_tokens || 0), output_tokens: ((body.usage || {}).output_tokens || 0) + ((again.usage || {}).output_tokens || 0) };
    body = again;
  }
  return body;
}
async function call({ model, system, messages, tool, maxTokens = 8000 }) {
  const body = await toolCall({ model, system, messages, tool, maxTokens });
  const use = (body.content || []).find(c => c.type === "tool_use" && c.name === tool.name);
  if (!use) throw new Error("Claude returned no " + tool.name + " result");
  return { input: use.input, usage: body.usage || {} };
}
// One turn of a multi-turn conversation where Claude must answer with the given tool. Returns the tool_use block so it can be replayed.
async function converse({ system, messages, tool, maxTokens = 32000 }) {
  const body = await toolCall({ model: process.env.SAILOR_OPEN_MODEL || MODEL, system, messages, tool, maxTokens });
  const use = (body.content || []).find(c => c.type === "tool_use" && c.name === tool.name);
  if (!use) throw new Error("Claude returned no " + tool.name + " result" + (body.stop_reason === "max_tokens" ? " (the game was too long to finish; make it smaller)" : ""));
  if (body.stop_reason === "max_tokens") throw new Error("the game code was cut off because it was too long; write a more compact game");
  return { use: { type: "tool_use", id: use.id, name: use.name, input: use.input }, usage: body.usage || {} };
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
const stripInternal = spec => { const s = JSON.parse(JSON.stringify(spec)); delete s.id; delete s.genre; return s; };

function route(prompt, request) {
  return call({ model: MODEL, system: ROUTER, tool: ROUTE_TOOL, maxTokens: 600,
    messages: [{ role: "user", content: "The person's idea:\n\n" + prompt + (request ? "\n\nThey also said: " + request : "") }] });
}
function designNew(genre, prompt) {
  return call({ model: MODEL, system: designerFor(genre), tool: specTool(genre),
    messages: [{ role: "user", content: "The person's idea:\n\n" + prompt + "\n\nDesign the game." }] });
}
function designEdit(genre, prompt, spec, request) {
  return call({ model: MODEL, system: designerFor(genre), tool: specTool(genre),
    messages: [{ role: "user", content: "Original idea:\n" + prompt + "\n\nCurrent game spec:\n" + JSON.stringify(stripInternal(spec)) + "\n\nThe person now asks:\n" + request + "\n\nReturn the full updated spec." }] });
}
function repair(genre, prompt, spec, problems) {
  return call({ model: MODEL, system: designerFor(genre), tool: specTool(genre),
    messages: [{ role: "user", content: "Original idea:\n" + prompt + "\n\nCurrent game spec:\n" + JSON.stringify(stripInternal(spec)) + "\n\nSailor's checks found these problems. Fix every one of them, change nothing else, and return the full spec:\n- " + problems.join("\n- ") }] });
}
function review(prompt, spec, screenshots) {
  const content = [{ type: "text", text: "The person asked for:\n" + prompt + "\n\nGame: " + spec.title + " (" + (spec.theme && spec.theme.setting || "") + "), a " + GENRES[spec.genre || "idle"].label + ". Screens follow: " + screenshots.map(s => s.name).join(", ") + "." }];
  screenshots.forEach(s => { content.push({ type: "text", text: "Screen: " + s.name }); content.push({ type: "image", source: { type: "base64", media_type: "image/png", data: s.png } }); });
  return call({ model: REVIEW_MODEL, system: REVIEWER, tool: REVIEW_TOOL, maxTokens: 2000, messages: [{ role: "user", content }] });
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

module.exports = { route, designNew, designEdit, repair, review, factCheck, drawSvg, drawModel, reviewAsset, converse, DESIGNER_BASE, REVIEWER, ROUTER };
