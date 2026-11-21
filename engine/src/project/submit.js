'use strict';
// submit_project: Claude starts a game as GameProject data; Sailor compiles it (no AI) into a normal submit_game answer.
const { validateGameProject, DNA_PRESETS } = require('./schema');
const { compileStudio } = require('./compile-studio');
const open = require('../genres/open.js');

function projectTool() {
  const s = JSON.parse(JSON.stringify(open.schema));
  const game = s.properties.game;
  s.properties.game = { type: 'object', required: ['playtest'], properties: { playtest: game.properties.playtest, controls: game.properties.controls } };
  s.properties.project = { type: 'object', description: 'GameProject v1 data: { version: 1, id, title, engine: "godot-4", platforms: ["web"], styleDna: { preset }, assets: [{ id, kind: "model", source: { type: "library", ref } } or { id, kind: "model", source: { type: "foundry", kind: character|prop|vehicle|building, prompt: "what the model looks like", fallback: "<library model id>" } }], startScene, scenes: [{ id, entities: [{ id, components: { transform, mesh, prop: { kind: tree|house|barn|fence|rock|... }, player, attack: { damage, range }, health, ball: { kick }, pickup, npc, trigger: { event, by: player|ball }, light, ... } }], world: { trees, rocks, bushes, flowers, mountains: true, water: [{ at: [x,z], w, d }], seed, size }, rules: [{ when: "<entity>.collect|<event>|start", do: [{ action, ... }] }] }] }. Data only, never code.' };
  s.required = s.required.filter((k) => k !== 'game').concat(['project', 'game']);
  return { name: 'submit_project', description: 'Preferred way to start a brand-new game: describe it as GameProject data (scenes, entities with typed components, rules, Style DNA, library assets). Sailor compiles it into a complete playable game with no extra cost. It is the only way to build or change a game: Sailor ships every game on its Godot engine.', input_schema: s };
}

// Returns { ok, input } with a submit_game-shaped input, or { ok:false, errors } to send back to Claude.
function projectToSubmit(input) {
  const p = input && input.project;
  if (p && typeof p === 'object') { p.engine = 'godot-4'; p.platforms = p.platforms || ['web']; } // Godot is the only engine Sailor ships
  const v = validateGameProject(p);
  if (!v.ok) return { ok: false, errors: v.errors };
  let code;
  try { code = compileStudio(p); } catch (e) { return { ok: false, errors: e.errors || [e.message] }; }
  code = require('../godot-build').withProject(p, code);
  const { project, ...rest } = input;
  return { ok: true, input: { ...rest, files: [{ path: 'main.js', code }], more: false, game: { ...(input.game || {}), files: {} } } };
}

const STADIUM_GUIDE = ' FOOTBALL: a scene with stadium: { sport: "football", length (40-120 m, default 105), width (25-90, default 68), time: day|dusk|night, stripes: straight|checker|radial, crowd 0..1, tiers 1-3, home: { name, color, accent }, away: {...} } gets Sailor\'s broadcast pitch with real markings, goals with woodwork and billowing nets, full stands with an animated crowd, LED boards, corner flags, floodlights, a broadcast camera and a real match ball (drag, curl, dribble touches) — never build these from props. The player dribbles by running into the ball; ui buttons bound to "shoot" and "pass" kick it. Rules hear goal, home.goal (east goal), away.goal, kickoff, ball.shot, ball.pass, ball.woodwork, ball.out, ball.goal_kick; asset ids kick, clang, net, goal, whistle play automatically. FULL MATCH: add stadium.match: { formation "4-3-3", awayFormation, players 3-11 per side, minutes 1-20, difficulty 0..1, control human|ai } and Sailor fields both teams with formation AI, goalkeepers (angles, dives, catches, parries), possession, dribbling and sprint knock-ons, assisted and through passes, finesse/chip/power shots via swipe, skill moves, tackles, slides, fouls, cards, penalties, half/full time, scoreboard and contextual SHOOT/PASS/THRU/SPRINT vs SLIDE/TACKLE/SWITCH/PRESS pads with player switching — never add player, npc, ball, button or joystick entities for a match. Rules hear pass.complete, tackle.won, foul, card.yellow, penalty, keeper.save, keeper.catch, skill, halftime, fulltime, match.win, match.lose, match.draw; vars home_score and away_score.';
const PROJECT_GUIDE = 'Every game is built and changed ONLY with submit_project, engine: "godot-4" (Sailor ships it on its Godot engine): write the game as GameProject v1 data and Sailor compiles it, so nothing about the renderer, camera, lights, input or loop is written by you. Style DNA presets: ' + DNA_PRESETS.join(', ') + '. Scene world dresses terrain (trees, rocks, flowers, water, mountains) for free. Player attack adds an action button; enemies with health emit <id>.hit, <id>.defeated and enemy.defeated. A ball entity is kicked by walking into it; a trigger with by:"ball" fires on the ball (goals). Custom 3D models: when the idea has a specific hero, boss, creature, vehicle or landmark the library lacks, declare an asset with source { type: "foundry", kind, prompt, fallback } and point an entity mesh at it. Sailor generates it once (characters come rigged with idle/walk/run/jump), reuses it forever, and uses the fallback if generation is unavailable. Use at most a few per game for the pieces that define it; dress everything else from the library. Money: when the idea mentions a shop, gems, skins, boosts or purchases, add rules with { action: "openShop" } or { action: "buy", item: "<id>" } (item ids come from the creator\'s saved shop; the HUD Shop button appears by itself) and react to "shop.<id>.owned" to grant the item. For a free reward (extra life, double coins) use { action: "rewardAd", event: "<name>", failEvent: "<name>" } and grant it on that event; at natural breaks only (level complete, game over) you may add { action: "interstitial", event: "<next>" }; never force ads. Touch input is built in: rules can react to "tap" and "swipe.left|right|up|down" (swipe games disable camera drag automatically). If validation fails you get the exact errors; fix only those.';

module.exports = { projectTool, projectToSubmit, PROJECT_GUIDE: PROJECT_GUIDE + STADIUM_GUIDE };
