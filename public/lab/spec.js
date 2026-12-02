/* Sailor Lab: prompt -> spec compiler + validator (JS port of sailor-web/compiler). Deterministic, no AI call. */
(function (root) {
  "use strict";
  var VEHICLES = ["sportscar", "pickup", "taxi"], ENEMIES = ["monkey", "penguin", "alien"], PROJECTILES = ["banana", "snowball", "tomato", "rock"], THEMES = ["meadow", "snow", "desert"], KITS = ["drive-arena", "runner"], OBSTACLES = ["low", "tall", "bar"];
  var VEH = [["taxi", ["taxi", "cab"]], ["pickup", ["truck", "pickup", "snowplow", "plow", "jeep", "suv", "monster truck"]], ["sportscar", ["car", "sports", "racer", "race", "drive", "vehicle", "ferrari"]]];
  var ENE = [["penguin", ["penguin"]], ["alien", ["alien", "martian", "ufo", "robot"]], ["monkey", ["monkey", "ape", "gorilla", "chimp"]]];
  var PRO = [["snowball", ["snowball", "snow ball", "snow"]], ["tomato", ["tomato", "tomatoes", "veggie"]], ["rock", ["rock", "rocks", "stone", "boulder"]], ["banana", ["banana"]]];
  var THE = [["snow", ["snow", "ice", "arctic", "rink", "winter", "frozen", "penguin"]], ["desert", ["desert", "sand", "dune", "canyon", "mars", "cactus"]], ["meadow", []]];
  var DEF_PRO = { monkey: "banana", penguin: "snowball", alien: "rock" };
  var VERBS = { monkey: ["squashed", "SPLAT!"], penguin: ["flattened", "FLATTENED!"], alien: ["zapped", "ZAPPED!"] };
  var EMOJI = { banana: "🍌", snowball: "❄️", tomato: "🍅", rock: "🪨" }, HITL = { banana: "BANANA!", snowball: "SNOWBALL!", tomato: "SPLAT!", rock: "BONK!" };
  var SPLAT = { monkey: ["#8a5a34", "#ffd21f"], penguin: ["#1d2330", "#f4f7fb"], alien: ["#7be26a", "#ff4fd8"] }, PSPLAT = { banana: "#ffd21f", snowball: "#dff0ff", tomato: "#e8321f", rock: "#9a9da4" };
  var COLORS = { red: "#e8322b", blue: "#2f7fe0", yellow: "#ffc82e", green: "#2fa84f", purple: "#8a45d6", orange: "#ff7a1a", black: "#2a2d33", pink: "#ff6fa8", white: "#f2f4f7" };
  var NUMW = { one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10, twelve: 12, fifteen: 15, twenty: 20 };
  var RUN_WORDS = /\b(run|runs|running|runner|endless|dash|sprint|dodge|jump|jumping|slide|sliding|coins?|collect|escape|chase|flee|parkour|temple)\b/, DRIVE_WORDS = /\b(drive|driving|car|truck|taxi)\b/;
  var CHAR = [["penguin", ["penguin"]], ["alien", ["alien", "martian", "robot"]], ["monkey", ["monkey", "ape", "gorilla", "chimp"]]];
  var COINE = [["🍌", ["banana"]], ["⭐", ["star"]], ["💎", ["gem", "diamond", "crystal"]], ["🐟", ["fish"]], ["🍅", ["tomato"]], ["🪙", []]];
  function esc(s) { return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"); }
  function pick(t, table, def) { var best = def, pos = 1e9; table.forEach(function (row) { row[1].forEach(function (w) { var m = new RegExp("\\b" + esc(w)).exec(t); if (m && m.index < pos) { best = row[0]; pos = m.index; } }); }); return best; }
  function num(t, pats, def) { for (var i = 0; i < pats.length; i++) { var m = pats[i].exec(t); if (m) { var v = m[1]; return /^\d+$/.test(v) ? parseInt(v, 10) : (NUMW[v] || def); } } return def; }
  function clamp(v, a, b) { return Math.max(a, Math.min(b, v)); }
  function title(t, d) { var w = t.replace(/[^a-z0-9 ]/g, " ").split(/\s+/).filter(Boolean).slice(0, 3).map(function (x) { return x[0].toUpperCase() + x.slice(1); }).join(" "); return w || d; }
  function runnerSpec(prompt, t) {
    var ch = pick(t, CHAR, "monkey"), theme = pick(t, THE, "meadow"), dist = clamp(num(t, [/(\d+) ?(?:m|meters|metres)\b/], 600), 200, 2000), lives = clamp(num(t, [/(\d+|\w+) (?:lives|hits|strikes)/], 3), 1, 8);
    var obs = /no slid|without slid/.test(t) ? ["low", "tall"] : ["low", "tall", "bar"];
    return { kit: "runner", title: title(t, "Runner"), prompt: prompt.trim(), arena: { theme: theme }, player: { character: ch, scale: 1.0, speed: 11, maxSpeed: 22 }, track: { obstacles: obs, gap: 16, coinEvery: 5, coinEmoji: pick(t, COINE, "🪙") }, rules: { win: { distance: dist }, lose: { lives: lives } }, hud: { label: "Distance" }, text: { start: "Run " + dist + "m! Swipe to dodge!", win: "YOU MADE IT!", lose: "GAME OVER" } };
  }
  function fromPrompt(prompt) {
    var t = String(prompt).toLowerCase();
    if (RUN_WORDS.test(t) && !DRIVE_WORDS.test(t)) return runnerSpec(prompt, t);
    var enemy = pick(t, ENE, "monkey"), veh = pick(t, VEH, "sportscar"), theme = enemy !== "penguin" ? pick(t, THE, "meadow") : "snow";
    var pro = /throw|toss|fling|hurl|shoot|bomb|chuck/.test(t) ? pick(t, PRO, DEF_PRO[enemy]) : DEF_PRO[enemy];
    var hits = clamp(num(t, [/(\d+|\w+) (?:banana |snowball |tomato |rock )?hits?/, /(\d+|\w+) (?:hits|lives|strikes)/], 4), 1, 10);
    var kills = clamp(num(t, [/(?:squash|run over|flatten|hit|smash|zap|crush|kill|drive on|drive into|get) (\d+|\w+) /, /(\d+) (?:monkeys|penguins|aliens|enemies)/], 12), 3, 40);
    var color = "#e8322b", found = false; Object.keys(COLORS).forEach(function (n) { if (!found && new RegExp("\\b" + n + "\\b").test(t)) { color = COLORS[n]; found = true; } });
    if (!found) color = { taxi: "#ffc82e", pickup: "#2f7fe0" }[veh] || color;
    var vb = VERBS[enemy];
    return { kit: "drive-arena", title: title(t, "Road Rage"), prompt: prompt.trim(), arena: { half: 24, theme: theme }, player: { vehicle: veh, color: color, maxSpeed: veh !== "pickup" ? 17 : 16 },
      enemy: { model: enemy, noun: enemy, nouns: enemy + "s", verb: vb[0], maxAlive: 7, total: Math.max(30, kills * 2 + 6), spawnEvery: 1.5, splat: SPLAT[enemy], throw: { projectile: pro, every: 2.8, range: 34 } },
      projectile: { model: pro, hitRadius: 1.7, emoji: EMOJI[pro], hitLabel: HITL[pro], splat: PSPLAT[pro] }, rules: { win: { kills: kills }, lose: { hits: hits } },
      text: { kill: vb[1], start: vb[0][0].toUpperCase() + vb[0].slice(1) + " " + kills + " " + enemy + "s! Dodge the " + pro + "s!", win: "YOU WIN!", lose: "GAME OVER", brake: "DRIFT" } };
  }
  function validate(spec) {
    var p = [];
    function get(path) { var c = spec; for (var k of path.split(".")) { if (!c || typeof c !== "object" || !(k in c)) { p.push("missing " + path); return undefined; } c = c[k]; } return c; }
    function need(path, typ, lo, hi, choices) { var v = get(path); if (v === undefined) return v;
      if (typ === "num") { if (typeof v !== "number" || !isFinite(v)) p.push(path + " must be a number"); else { if (lo != null && v < lo) p.push(path + " below " + lo); if (hi != null && v > hi) p.push(path + " above " + hi); } }
      else if (typeof v !== "string" || !v.trim()) p.push(path + " must be a non-empty string"); else if (choices && choices.indexOf(v) < 0) p.push(path + " must be one of " + choices.join(",")); else if (v.length > 120) p.push(path + " too long");
      return v; }
    need("kit", "str", 0, 0, KITS); need("title", "str");
    if (spec && spec.kit === "runner") {
      need("arena.theme", "str", 0, 0, THEMES); need("player.character", "str", 0, 0, ENEMIES); need("player.speed", "num", 6, 16); need("player.maxSpeed", "num", 12, 30); need("track.gap", "num", 12, 30); need("track.coinEvery", "num", 0, 12); need("track.coinEmoji", "str");
      var ob = spec.track && spec.track.obstacles; if (!(Array.isArray(ob) && ob.length && ob.every(function (o) { return OBSTACLES.indexOf(o) >= 0; }))) p.push("track.obstacles must be a non-empty list of " + OBSTACLES.join(","));
      need("rules.win.distance", "num", 150, 3000); need("rules.lose.lives", "num", 1, 8); ["start", "win", "lose"].forEach(function (k) { need("text." + k, "str"); }); return p; }
    need("arena.half", "num", 14, 40); need("arena.theme", "str", 0, 0, THEMES); need("player.vehicle", "str", 0, 0, VEHICLES); need("player.color", "str"); need("player.maxSpeed", "num", 8, 28);
    need("enemy.model", "str", 0, 0, ENEMIES); need("enemy.noun", "str"); need("enemy.nouns", "str"); need("enemy.verb", "str"); need("enemy.maxAlive", "num", 2, 14); need("enemy.total", "num", 6, 80); need("enemy.spawnEvery", "num", .5, 5);
    need("enemy.throw.projectile", "str", 0, 0, PROJECTILES); need("enemy.throw.every", "num", 1, 8); need("enemy.throw.range", "num", 10, 60);
    need("projectile.model", "str", 0, 0, PROJECTILES); need("projectile.hitRadius", "num", 1, 3); need("projectile.emoji", "str"); need("projectile.hitLabel", "str"); need("projectile.splat", "str");
    var kills = need("rules.win.kills", "num", 3, 60); need("rules.lose.hits", "num", 1, 12); var total = spec.enemy && spec.enemy.total; if (typeof kills === "number" && typeof total === "number" && kills > total) p.push("rules.win.kills exceeds enemy.total (unwinnable)");
    ["kill", "start", "win", "lose", "brake"].forEach(function (k) { need("text." + k, "str"); }); var sp = spec.enemy && spec.enemy.splat; if (!(Array.isArray(sp) && sp.length === 2)) p.push("enemy.splat must be two colors");
    return p;
  }
  root.SailorSpec = { fromPrompt: fromPrompt, validate: validate };
  if (typeof module !== "undefined") module.exports = root.SailorSpec;
})(typeof window !== "undefined" ? window : globalThis);
