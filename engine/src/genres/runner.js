"use strict";
const { envelope, prepareEnvelope, icon, id, S } = require("./common.js");
const RUN = require("../../library/genres/runner/logic.js");
const qa = require("./runner-qa.js");
const GRANTS = ["coins"];
const gameSchema = {
  type: "object", required: ["mode", "difficulty", "obstacleStyle", "coin", "skins", "messages"],
  properties: {
    mode: { type: "string", enum: ["flap", "jump"], description: "flap: tap to flap through gaps between pillars. jump: tap to jump over obstacles on the ground." },
    difficulty: { type: "string", enum: ["relaxed", "normal", "hard"] },
    obstacleStyle: { type: "string", enum: ["solid", "striped", "spiky"] },
    coin: { type: "object", required: ["name", "icon"], properties: { name: { type: "string", minLength: 2, maxLength: 12 }, icon } },
    skins: { type: "array", minItems: 4, maxItems: 6, items: { type: "object", required: ["id", "name", "icon", "cost"], properties: { id, name: { type: "string", minLength: 2, maxLength: 16 }, icon, cost: { type: "integer", minimum: 0, maximum: 2000 } } } },
    messages: { type: "object", required: ["tapHint", "gameOver"], properties: { tapHint: { type: "string", maxLength: 28 }, gameOver: { type: "string", maxLength: 28 } } },
    milestones: { type: "array", maxItems: 4, items: { type: "object", required: ["score", "message"], properties: { score: { type: "integer", minimum: 5, maximum: 200 }, message: { type: "string", maxLength: 32 } } } }
  }
};
const schema = envelope(gameSchema, GRANTS);
function prepare(raw, gameId) {
  const base = prepareEnvelope(raw, gameId, "runner", schema);
  if (!base.spec) return { ok: false, errors: base.errors };
  const spec = base.spec, g = spec.game, errs = base.errors;
  if (g.skins[0].cost !== 0) errs.push("the first skin must cost 0 so players always have one");
  const ids = g.skins.map(s => s.id); if (new Set(ids).size !== ids.length) errs.push("skin ids must be unique");
  const icons = g.skins.map(s => s.icon); if (new Set(icons).size !== icons.length) errs.push("every skin needs a different icon");
  for (let i = 2; i < g.skins.length; i++) if (g.skins[i].cost <= g.skins[i - 1].cost) errs.push("skin costs must go up: " + g.skins[i - 1].name + " then " + g.skins[i].name);
  g.milestones = (g.milestones || []).sort((a, b) => a.score - b.score);
  if (errs.length) return { ok: false, errors: errs };
  // the engine owns the physics, so every game is beatable. Prove it for this exact configuration.
  let alive = 0; const N = 8;
  for (let s = 1; s <= N; s++) if (RUN.runBot(g.mode, g.difficulty, s * 977, 120).alive) alive++;
  if (alive < N) return { ok: false, errors: ["balance: the playtest bot could not survive " + g.mode + "/" + g.difficulty + " (" + alive + "/" + N + ")"] };
  return { ok: true, spec, notes: { paletteFixes: base.fixes, botSurvived: alive + "/" + N } };
}
const designerNotes = `GAME TYPE: one-tap endless runner. Two modes: "flap" (tap to flap a hero up through gaps between pillars, like Flappy Bird) and "jump" (the hero runs along the ground and you tap to jump obstacles). The engine owns all physics and guarantees every game is beatable, so you never write numbers; you choose the mode, difficulty and the look.
- Choose mode from the idea: flying things (birds, rockets, bees, fish swimming past reefs, balloons) fit "flap"; running things (dogs, runners, robots, cars hopping) fit "jump". Difficulty "normal" unless the person asks for easy or hard.
- theme.hero is the starting character (a skin). skins are 4 to 6 characters the player unlocks with coins; the first costs 0 and costs rise (0, 25, 60, 120, 250...). Skins are art-kit icons that fit the world (a space runner: rocket, planet, star, moon...). All skins need different icons.
- coin is the collectible (name 2 to 12 characters, icon). messages.tapHint is what ready screen says ("Tap to flap"). messages.gameOver is a short line in the game's voice. milestones are optional toasts at scores like 10, 25, 50.
- obstacleStyle: solid (plain), striped (hazard stripes) or spiky (spikes). Pick what suits the world.
- Palette: bg is the sky, scene is the ground and hills, art1 the obstacles, art2 their caps, art3 highlights. The hero must read clearly against bg.
- In-app purchases (optional, at most 2): grant type "coins" gives coins to spend on skins.`;
module.exports = { id: "runner", label: "Endless runner", blurb: "one-tap flapping or jumping through obstacles, score, coins, skins", schema, designerNotes, grantTypes: GRANTS,
  modules: ["genre/runner@1.0.0", "arcade/fixed-step-physics@1.0.0", "arcade/obstacle-spawner@1.0.0", "arcade/coins-skins@1.0.0", "arcade/revive@1.0.0", "fx/canvas-parallax@1.0.0"],
  prepare, qa: qa.runQA };
