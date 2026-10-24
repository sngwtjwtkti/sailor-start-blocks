"use strict";
// Open builder genre: Claude writes the whole game as code. Everything else (checks, review, storage) is shared.
const S = require("../spec.js");
const { check, SCHEMA, fixPalette } = S;
const { lint } = require("../open/lint.js");
const { assemblyLint } = require("../open/assembly.js");
const { runOpenQA, checkPlaytest } = require("../open/qa.js");
const T = SCHEMA.properties.theme.properties, str = (max, min) => ({ type: "string", maxLength: max, minLength: min || 0 }), num = { type: "number" };
const step = { type: "object", required: ["do"], properties: { do: { type: "string", enum: ["wait", "tap", "swipe", "key", "hold", "click", "act", "shot", "assert"] }, x: num, y: num, x2: num, y2: num, ms: num, key: str(30), text: str(60), name: str(40), expr: str(300), msg: str(140), within: num, arg: {} } };
const schema = {
  type: "object", required: ["title", "summary", "theme", "sound", "game"],
  properties: {
    title: { type: "string", minLength: 2, maxLength: 26 },
    summary: str(320, 8),
    theme: { type: "object", required: ["setting", "font", "palette"], properties: { setting: T.setting, font: T.font, palette: T.palette } },
    sound: { type: "object", required: ["enabled", "style"], properties: { enabled: { type: "boolean" }, style: { type: "string", enum: ["soft", "retro"] } } },
    monetization: { type: "object", properties: { rewardedAd: { type: "object", properties: { enabled: { type: "boolean" } } },
      iap: { type: "array", maxItems: 3, items: { type: "object", required: ["id", "name", "description", "price", "grant"], properties: { id: S.schemaParts.id, name: str(20, 2), description: str(40), price: str(8), icon: S.schemaParts.icon, grant: { type: "object", required: ["type", "amount"], properties: { type: str(20, 2), amount: { type: "integer", minimum: 1, maximum: 100000 } } } } } } } },
    game: { type: "object", required: ["files", "playtest"], properties: {
      files: { type: "object", required: ["js"], properties: { js: { type: "string", minLength: 80 }, css: { type: "string" }, html: { type: "string" } } },
      playtest: { type: "array", minItems: 6, items: step },
      controls: str(200) } }
  }
};
function prepare(raw, gameId, opts = {}) {
  const spec = Object.assign({ fit: "direct" }, JSON.parse(JSON.stringify(raw))); spec.id = gameId; spec.genre = "open";
  const errors = []; check(schema, spec, "spec", errors);
  if (errors.length) return { ok: false, errors };
  spec.game.files.css = spec.game.files.css || ""; spec.game.files.html = spec.game.files.html || "";
  lint(spec.game.files).forEach(e => errors.push(e));
  if (!errors.length) assemblyLint(spec.game.files.js, opts.baseline || "").forEach(e => errors.push(e));
  if (spec.game.playtest.length > 80) spec.game.playtest = spec.game.playtest.slice(0, 80); // too many steps is trimmed, never a rejected round
  checkPlaytest(spec.game.playtest).forEach(e => errors.push(e));
  const m = spec.monetization = spec.monetization || {}; m.iap = m.iap || [];
  const fixes = fixPalette(spec.theme.palette);
  if (errors.length) return { ok: false, errors };
  return { ok: true, spec, notes: { paletteFixes: fixes, jsChars: spec.game.files.js.length, playtestSteps: spec.game.playtest.length } };
}
module.exports = {
  id: "open", open: true, label: "Custom game", schema, grantTypes: [], needsFactCheck: false,
  blurb: "ANY other game: all 3D games, shooters, platformers, racers, physics games, card and board games, rhythm, simulation, strategy, word games, arcade classics, original mechanics, anything that does not clearly fit the four templates above. Claude writes the whole game as code",
  designerNotes: "Open builder: see src/open/prompts.js.",
  modules: ["genre/open-builder@1.0.0", "engine/sailor3d-live@1.0.0", "qa/playtest-harness@1.0.0", "security/csp-sandbox@1.0.0"],
  prepare, qa: runOpenQA
};
