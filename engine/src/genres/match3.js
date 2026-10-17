"use strict";
const { envelope, prepareEnvelope, icon, S } = require("./common.js");
const { mix, contrast, ICON_IDS } = S;
const M3 = require("../../library/genres/match3/logic.js");
const qa = require("./match3-qa.js");

const GRANTS = ["moves"];
const gameSchema = {
  type: "object", required: ["cols", "rows", "tiles", "levels", "messages", "tutorial"],
  properties: {
    cols: { type: "integer", minimum: 6, maximum: 8 }, rows: { type: "integer", minimum: 6, maximum: 8 },
    tiles: { type: "array", minItems: 5, maxItems: 6, items: { type: "object", required: ["icon", "color"], properties: { icon, color: S.schemaParts.color } },
      description: "Each tile needs its own icon and its own clearly different hue. Colors must be easy to tell apart at a glance." },
    levels: { type: "array", minItems: 8, maxItems: 12, items: { type: "object", required: ["moves", "goal"], properties: {
      moves: { type: "integer", minimum: 8, maximum: 45 },
      goal: { type: "object", required: ["type"], properties: { type: { type: "string", enum: ["score", "collect"] }, target: { type: "integer", minimum: 100, maximum: 20000, description: "for score goals" }, tile: { type: "integer", minimum: 0, maximum: 5, description: "for collect goals: index into tiles" }, count: { type: "integer", minimum: 6, maximum: 120, description: "for collect goals" } } } } } },
    messages: { type: "object", required: ["win", "lose"], properties: { win: { type: "string", maxLength: 32 }, lose: { type: "string", maxLength: 32 } } },
    tutorial: { type: "array", minItems: 2, maxItems: 2, items: { type: "string", maxLength: 70 } }
  }
};
const schema = envelope(gameSchema, GRANTS);
const dist = (a, b) => { const x = S.rgb(a), y = S.rgb(b); return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]); };

function prepare(raw, gameId) {
  const base = prepareEnvelope(raw, gameId, "match3", schema);
  if (!base.spec) return { ok: false, errors: base.errors };
  const spec = base.spec, g = spec.game, errs = base.errors;
  const icons = g.tiles.map(t => t.icon);
  if (new Set(icons).size !== icons.length) errs.push("every tile needs a different icon");
  for (let i = 0; i < g.tiles.length; i++) for (let j = i + 1; j < g.tiles.length; j++)
    if (dist(g.tiles[i].color, g.tiles[j].color) < 80) errs.push("tile colors " + g.tiles[i].color + " and " + g.tiles[j].color + " are too similar to tell apart; pick clearly different hues");
  g.levels.forEach((L, i) => {
    if (L.goal.type === "score" && !L.goal.target) errs.push("level " + (i + 1) + ": score goal needs a target");
    if (L.goal.type === "collect") { if (L.goal.tile == null || L.goal.count == null) errs.push("level " + (i + 1) + ": collect goal needs tile and count"); else if (L.goal.tile >= g.tiles.length) errs.push("level " + (i + 1) + ": goal tile index is out of range"); }
  });
  if (errs.length) return { ok: false, errors: errs };
  // derive tile colors that always read well on their own background
  g.tiles.forEach(t => {
    const bg = mix(t.color, "#ffffff", 0.74); let c1 = t.color;
    for (let k = 0; k < 6 && contrast(c1, bg) < 2.4; k++) c1 = mix(c1, "#000000", 0.18);
    t.style = { bg, c1, c2: mix(c1, "#000000", 0.38), c3: mix(c1, "#ffffff", 0.5) };
  });
  // balance: the test bot is stronger than a casual human, so early levels must be near-certain for it.
  // Required bot win rate: levels 1-2 >= 92%, 3-4 >= 85%, later >= 72%. Only ever make a level easier
  // (more moves, then a lower goal), except late levels that are trivially easy, which get a higher goal.
  const notes = { tuned: [] }, types = g.tiles.length, N = 36;
  g.levels.forEach((L, i) => {
    const before = JSON.stringify([L.moves, L.goal]);
    const min = i < 2 ? 0.92 : i < 4 ? 0.85 : 0.72;
    let guard = 0;
    while (guard++ < 16) {
      const r = M3.winRate(L, g.cols, g.rows, types, N, 5000 + i * 100);
      if (r < min) { if (L.moves < 45) L.moves = Math.min(45, L.moves + Math.max(2, Math.ceil(L.moves * 0.15))); else scale(L, 0.88); }
      else if (r > 0.97 && i >= 4) scale(L, 1.15);
      else break;
    }
    if (JSON.stringify([L.moves, L.goal]) !== before) notes.tuned.push(i + 1);
  });
  // difficulty should not fall off a cliff: later levels may not be easier than level 1 by a wide margin
  const rates = g.levels.map((L, i) => M3.winRate(L, g.cols, g.rows, types, N, 9000 + i));
  const bad = rates.map((r, i) => (r < 0.5) ? "level " + (i + 1) + " win rate " + Math.round(r * 100) + "%" : null).filter(Boolean);
  if (bad.length) return { ok: false, errors: ["balance: " + bad.join(", ")] };
  notes.winRates = rates.map(r => Math.round(r * 100));
  return { ok: true, spec, notes: Object.assign({ paletteFixes: base.fixes }, notes) };
}
function scale(L, f) {
  if (L.goal.type === "score") L.goal.target = Math.max(100, Math.round(L.goal.target * f / 10) * 10);
  else L.goal.count = Math.max(6, Math.round(L.goal.count * f));
}

const designerNotes = `GAME TYPE: match-3 puzzle (swap neighbors to line up 3+, cascades, 4-match line blast, 5-match color bomb).
- Pick 5 or 6 tiles. Each tile has an icon and a color. Colors must be clearly different hues (red, blue, green, yellow, purple, orange...), strong enough to read on a light tile; icons must differ too. Pick icons that belong to the theme (a bakery: cake, cookie, heart, star, bell).
- 8 to 12 levels that ramp gently. Level 1 should be a very easy score goal (about 400 to 600 points in 20 to 25 moves). Mix in collect goals ("collect 18 hearts") from level 3 on. Sailor re-balances the numbers by simulation, so aim for a sensible curve rather than precision.
- Grid 7x7 is the default; use 6x6 for a cozy feel or 8x8 for a bigger challenge.
- messages.win and messages.lose are short, in the game's voice. tutorial has exactly two short lines: how to swap, and what a 4-match or 5-match does.
- theme.hero is shown on the level map. Palette bg is the page, surface the panels, accent the buttons and progress.
- In-app purchases (optional, at most 2): grant type "moves" adds bonus moves the player can use after running out. Never sell anything that blocks progress.`;
module.exports = { id: "match3", label: "Match-3 puzzle", blurb: "swap tiles to match 3 or more in a row, levels with move limits and goals", schema, designerNotes, grantTypes: GRANTS,
  modules: ["genre/match3@1.0.0", "puzzle/board-logic@1.0.0", "puzzle/cascades-specials@1.0.0", "puzzle/level-map@1.0.0", "puzzle/hint-system@1.0.0", "fx/juice@1.0.0"],
  prepare, qa: qa.runQA };
