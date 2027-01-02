# Sailor Project Contract v1

A Sailor game is **one JSON file**. Claude writes it from the player's description; the Rust engine runs it.
Rules, spawners, win/lose conditions and state machines are data, so a game can be generated, validated, played
by a bot and changed without touching engine code.

```
cargo run --release -- --validate-game game.json     # every problem as JSON; exit 1 on errors
cargo run --release -- --playtest-game game.json     # built-in bot plays; exit 0 only if it WINS
cargo run --release -- --game game.json              # play it (WASD move, Space jump, F action, G action2, R restart)
cargo run --release -- --game game.json --screenshot out.png
```

**Authoring loop for Claude:** write the file → `--validate-game` → fix every `error` using its `path` and message →
`--playtest-game` → if the bot cannot win, the game is too hard or a rule is wrong; read `rules_never_fired` →
repeat. Do not hand a game to a player that has not been won by the bot.

Unknown fields are rejected (typos are errors, not silently ignored). Coordinates are metres, +Y up, the floor is
`y = 0`, the arena is centred on the origin, and the player starts facing -Z. Positions given for things are their
**centre**, so a 0.35 m coin sits at `y ≈ 0.8` to float above the floor. Game time is fixed 1/60 s steps, fully deterministic.

## Top level

| field | type | notes |
|---|---|---|
| `sailor` | 1 | contract version (required) |
| `name`, `description` | string | |
| `seed` | int | seeds the game's dice; same seed ⇒ same game |
| `world` | `{half:[x,z], walls, gravity, obstacles[]}` | arena half-size 4..60 m, solid `obstacles: [{at, half, color}]` |
| `player` | `{start, speed, jump, health, show_vitals}` | `start` is a floor point; health 1..100 |
| `vars` | `{name: number}` | your counters. Built in: `score`, `health`, `time` |
| `templates` | `{name: Template}` | kinds of thing |
| `objects` | `[{template, at, count, spacing, turn}]` | initial placement (`count` copies spaced along +x, `turn` in degrees) |
| `spawners` | `[Spawner]` | things that appear over time |
| `rules` | `[Rule]` | trigger → condition → actions |
| `machines` | `{name: Machine}` | state machines |
| `win_when`, `lose_when` | Cond | game ends the moment it holds |
| `time_limit` | seconds | lose when it runs out |
| `hud`, `objective` | `[{text, if}]` | top-left lines / bottom line (first match). Text: `{var}`, `{#tag}` (live count), `{time}` |
| `bot` | `{seek, avoid, fight, goal, give_up}` | how the autoplayer plays (tags). `fight` = walk up and press the action key |

Health reaching 0 always loses. After win/lose nothing else runs.

## Template

`shape` ("sphere"/"box"), `size` (half-extents; sphere = first number), `color` [r,g,b,a], `tags` [names],
`behavior`, `physics` (omit = ghost you walk through; `"static"` = solid wall; `"dynamic"` = pushable prop),
`reach` (extra touch distance), `spin`, `bob`, `health`, `lifetime` (seconds),
`on_touch` / `on_spawn` / `on_expire` / `on_death` (action lists; `self` is this thing).

Behaviors (`{"kind": ...}`; only for ghosts): `static`, `patrol {points[], speed}`, `chase {speed, sight, patrol[]}`,
`wander {speed, radius}`, `flee {speed, sight}`, `projectile {velocity}` (removed at the wall, fires `on_expire`),
`orbit {center, radius, speed}`, `fall {speed}` (removed on landing, fires `on_expire`).
Things that have `health` die at 0 (`on_death` runs). Things without `health` cannot be damaged.

## Rules

```json
{ "id": "swing", "when": {"on": "event", "name": "action"}, "if": {...}, "do": [ {...} ],
  "once": false, "cooldown": 0.3, "state": "machine.state" }
```

Triggers (`when`): `start` · `every {seconds}` · `touch {a, b}` (selectors: `"player"`, `"tag:x"`, `"template:x"`;
fires when contact **begins**; `self`=a, `other`=b) · `timer {name}` · `becomes {cond}` (false→true edge) ·
`event {name}` (built in: `jump`, `action` = F key, `action2` = G key) · `enter {machine, state}` · `removed {tag}`
(`self` position = where it was).

Conditions (`test`): `var {name, op, value}` · `count {tag, op, value}` · `health` · `score` · `time` ·
`state {machine, is}` · `near {tag, within}` · `all {of}` · `any {of}` · `not {of}` · `chance {p}`.
`op` is one of `== != > >= < <=`; `value` may be a number or the name of a var.

Actions (`act`): `set` / `add {var, value}` · `random {var,min,max}` · `spawn {template, pos, count, aim}` ·
`despawn {target}` · `damage_player` / `heal_player {amount}` · `damage {target, amount}` ·
`hit {tag, range, amount}` (melee around the player) · `win` / `lose {message}` · `goto {machine, state}` ·
`timer {name, seconds}` / `cancel_timer` · `message {text, seconds}` · `emit {name}` · `teleport {to}` ·
`push_player {velocity}` · `shake {amount}` · `cue {channel, name}` · `set_color {target, color}` ·
`if {cond, then, else}` · `repeat {times, actions}`.
Targets: `"self"`, `"other"`, `"tag:x"`, `"template:x"`. `pos`: `{at}` | `{area:[min,max]}` | `{ring:[min,max]}` around the player |
`{ahead: metres}` | `{offset}` from `self` (default: on top of `self`). `aim: speed` fires along the player's facing.

## Spawners, machines

`{template, every, min, max, max_alive, total, if, state, avoid_player}` — never more than `max_alive` alive nor `total` ever.
Machine: `{initial, states: {name: {on_enter, on_exit, after:{seconds,to}, transitions:[{event,to,if}]}}}`.
Transitions listen to `emit`ted events. Rules and spawners may be gated to a state with `"state": "machine.state"`.

## Limits (enforced by the validator)

400 things at once (extra spawns are dropped), 300 rules, 100 copies per placement, 50 per `spawn`, nesting depth 4,
events cascade at most 96 per step. Arena 4..60 m.

## What this contract does not do yet

Single-player, one arena, no custom models or imported art, no UI beyond text lines, no networking rules, no saving
progress between runs, no 2D camera modes. The engine renders every game with the same third-person camera.

## Safety, saves and the quality gate (added)

**Sandboxing.** Game logic is data, never code, so it cannot touch files, network or memory. Three walls stop a hostile or
careless game from hurting the player's device: (1) `validate` limits depth, repeats, entities and rules; (2) `safety::audit`
refuses a trigger whose worst case is over 5,000 actions (nested repeats multiply) and any text/number that is oversized; (3) at
run time every tick has an action budget of 20,000 — a runaway chain is cut off and a banner says so. `--vet-game file [--prompt "..."]`
runs the gate: prompt moderation + content audit (links, personal data, hateful or sexual text, text aimed at an AI, invisible/
direction-override characters). Exit 0 allow, 3 needs human review, 1 block. It is a rule-based first layer; a model-based
classifier must sit behind it before public release.

**Saves.** `progress.rs`: named slots + 3 rotating autosaves, `.bak` of the previous good file, checksum + version (`save.rs`),
atomic writes, "Continue" skips damaged files. A save made for an older version of a game still loads (what no longer exists is
dropped). Account ids are hashed before they become folder names; saves hold game state only. Cloud sync (`sync`) is two-way with
revision checks: one side changed -> copy it; both changed -> the longer run stays and the other is kept as `<slot>.conflict`.
`CloudStore` is the interface a server implements; a folder-backed one is included and tested.

**Quality gate.** `--judge-game file [--prompt "..."] [--json]` (3D or 2D). Hard checks: valid, safe, does not crash or overrun under
random play, can be finished, deterministic, needs the player (standing still must not win), saves resume correctly. Warnings: pacing,
things keep happening, dead rules, something at stake, feedback to the player, luck vs skill. "Fun" is measured by proxies only; it
finds broken, trivial and dead games, not a human's taste.

## Movement and camera (additive, all optional)
`player.air_jumps` (0..3 extra mid-air jumps), `player.dash` `{speed 8..40, secs 0.05..0.6, cooldown 0..5}` (key X; emits event `dash` for rules), `player.camera` `{mode: follow|top_down|side|isometric|first_person, distance 3..30}`. Fixed camera modes lock the view so controls are world-aligned. The built-in test bot does not use air jumps or dashes, so make the game winnable without them and use them for bonuses/shortcuts, or add a rule path the bot can take. Example: `breadth/visible/ledge_hopper.json`.

## Monetization (optional `monetization` block)

Sell things and show ads inside a game. The engine never talks to a payment or ad network: it raises messages and the host (the web page, or `SimHost` in tests) answers.

```json
"monetization": {
  "shop": [{ "id": "repair_kit", "name": "Repair kit", "description": "...", "price_usd": 0.99, "kind": "repeat", "icon": "build",
             "grants": [{ "act": "heal_player", "amount": 100 }] }],
  "rewarded": [{ "id": "free_repair", "label": "Watch an ad: repair", "reward": [{ "act": "heal_player", "amount": 60 }], "cooldown": 90, "max_per_run": 3 }],
  "interstitial": { "on": ["lose"], "min_gap": 90 }
}
```

- Prices $0.50 to $99.99, up to 30 items; `kind` is `once` (permanent unlock) or `repeat`. Every item needs at least one grant.
- Each item sets the variable `owned_<id>` (usable in HUD text and conditions without declaring it).
- Actions: `open_shop`, `show_rewarded {ad}`, `show_interstitial`. Players open the shop with Tab (the game freezes while it is open). Interstitials respect `min_gap` (30 s or more).
- A grant or reward runs only after the host confirms a purchase or a fully watched ad; a refused payment or skipped ad changes nothing.
- Host protocol (JSON): engine to host `{"op":"buy","item"}` / `{"op":"ad","kind":"rewarded|interstitial","id"}`; host to engine `{"op":"purchased","item"}`, `{"op":"purchase_failed","item"}`, `{"op":"ad_done","id","ok"}`, `{"op":"restore","item","times"}` (a verified earlier purchase). Browser: `Player.host_take()` / `Player.host_apply(json)`.
- `engine-core --shop-test game.json` buys everything and watches every ad against a simulated host; `--shop-catalog game.json` prints the catalog JSON the Sailor shop API stores (`shop/<game>.json`) so the site can charge for the same items.

## Environment (additive, optional)
`environment` `{biome: forest|meadow|rocky|grove, mood: dawn|morning|noon|golden_hour|dusk|night, hour: 0..24 (wins over mood), density 0.2..2, seed, focal: [x, z]}`. Without it a game keeps the default landscape. With it the engine composes the land around the arena in three depth bands, keeps the view to `focal` open (default: straight ahead, down -Z), lays a line of rocks and bushes toward it and places a landmark there; it tries six variants and keeps the best by the art director's score. The judge fails games whose landscape fails clearance, open vista or scores under 45/100, and warns under 80. Only trees, bushes and rocks exist so far. Third-party assets must be listed in an asset manifest (`assetkit`): CC0, MIT, Apache-2.0 or Sailor-generated, or CC-BY with an attribution line; share-alike, non-commercial and unknown licences are rejected.

## Realistic games: people, scanned things, physics, sea, weather, fighting, scripts

Everything here is optional and plain games do not need it. **For anything meant to look real, use these instead of `shape`/`color` boxes**: a red box is never an enemy and a grey box is never a house.

### People
`character` on the player or on a template draws a dressed person who walks, runs, jumps, blinks, looks at whoever is near and falls for real when killed.
Actors: AVA, MEI, NIA (women), LEO, VICTOR, KOFI, WALT (men; Walt is older) in modern clothes; BJORN, ULF, HAKON, STEN (bearded men in chain mail; Sten is older), FREYA (a woman in chain mail), MONK (hooded robe, grey beard). Names are written in lower case. Give a template person `"shape":"box","size":[0.35,0.9,0.35]` and place it at y = 0.9. `turn` on a placement says which way they face (0 = away, to -z; 180 = to +z). Comfortable speeds: walk 1.2, jog 2.7, run 4.2.
`player.cape`: `{"kind":"cape","size":[0.62,1.0],"color":[r,g,b],"weight":1.2}`. `player.camera`: `distance`, `pitch` (degrees looking down; 24 default, 10 is cinematic).

### Scanned things: `prop`
`"prop":"oak"` draws and collides as the real object; its `at.y` is the ground under it. `scale` resizes it. `turn` on a placement turns it (0, 90, 180, 270 for walls).
Props: oak, round_tree, jacaranda, quiver_tree, fir, pine, bush, low_bush, wild_bush, fern, grass_clump, weed, daisy, boulder, desert_boulder, mossy_rocks, rock, stump, fallen_trunk, oil_barrel, fuel_barrel, military_crate, crate, crate_slats, cardboard_box, plastic_crate, road_barrier, hydrant, trash_can, covered_car, tyre, bench, street_bench, picnic_table, plastic_chair, wood_table, wood_chair, planter, gas_tank, cement_bag, statue, horse_statue, fire_pit, utility_box, shutter, wood_barrels, street_lamp, treasure_chest, bucket, apartments, townhouse, cottage, warehouse, brick_block, ship, galleon, warship, pinnace, cliff, cliff_tall, sea_rock, reef, cannon, fort_tower, fort_wall, pier, lantern, estoc, saber, katana, mace, war_hammer, axe, kite_shield, bull_head, sofa, armchair, gothic_bed, gothic_cabinet, gothic_table, gothic_commode, chandelier, candles, grandfather_clock, portrait, picture, bookshelf, dining_table, dining_chair, oil_lamp, mirror, books, house_plant, console_table, marble_bust, vase, chess_set, stove, rocking_chair, wall_sconce, lion_head, iron_gate.
Surfaces for built boxes (`surface`): asphalt, paving, brick, plaster, tile, gravel, marble, planks, stone, concrete, wood, metal.

### Physics
`"physics":"dynamic"` things roll, stack and get thrown. `body`: `mass`, `grip`, `bounce`, `hold` (`{"kind":"rope","above":5}`), `breaks` (`{"pieces":22,"at_speed":4}` shatters when hit hard or killed). Actions `explode {pos, radius, push, damage}` and `push {target, velocity, away}`.

### Cloth
`cloth` on a template: `{"kind":"flag"|"curtain","size":[w,h],"color":[..],"stripe":[..],"weight":1}`. `at` is the top of the held edge. `curtain` also makes banners and awnings.

### Worlds
`world.open: true` with `half` up to 2000 gives hills, forests and a far horizon; y in placements is then height above the ground. The first 22 m around the middle are level. `world.flat: [[x, z, radius]]` levels ground anywhere else, for a camp or a yard; houses level their own. `world.paths: [{"points":[[0,20],[4,-10],[30,-60]],"width":2.5}]` wears a path through grass and woods. `world.sea: 1` (with `open`; 0 = glassy, 1 = rough) makes an ocean with islands; `player.vehicle: {"kind":"ship","prop":"galleon","draft":2.6}` sails it and `floats` on a template makes it ride the waves.
`environment`: `biome` (forest, meadow, rocky, grove), `mood` (dawn, morning, noon, golden_hour, dusk, night), `plants`, `air` (haze 0 to 4), `clouds` 0 to 1, `rain` 0 to 1. Rain darkens and wets every surface, makes puddles that mirror the scene, closes the sky and is heard. At night scanned buildings have lit windows.

### Houses you can walk into: `world.houses`
Draw the floor plan in characters; the engine builds walls with thickness, doorways, framed windows, skirting, floor, ceiling and beams, makes it solid, keeps the rain out and the inside dark. `#` wall, `W` window, `D` doorway, space = outside, anything else = floor.
```json
{ "at": [0, 0.05, 0], "cell": 1.25, "height": 3.2, "plan": ["####W####", "#...#...#", "W...D...W", "#...#...#", "##D###W##"], "wall": "plaster", "color": [0.3, 0.4, 0.36], "outside": "brick", "floor": "planks", "trim": [0.26, 0.15, 0.09], "panels": true, "beams": true }
```
Outside it gets a pitched roof of single slates, a chimney, dormers on big houses (some lit at night), corner stones, lintels and a plinth. `"covering"`: `slate` (default), `clay`, `shingle`, `thatch` or `flat`. `"timber": true` with `"outside": "plaster"` makes a half-timbered house: oak posts, rails and braces. Timber with thatch or shingles is a medieval village.

The middle of the plan is at `at`; the character in row r, column c stands at x = at.x + (c - (columns - 1) / 2) * cell, z = at.z + (r - (rows - 1) / 2) * cell. Openings need wall on both sides, and every floor cell must be closed in. Furnish it with props (sofa, bookshelf, gothic_bed, dining_table...) about 0.3 m from the walls with `turn`, hang `portrait` and `mirror` at y 1.5 and `chandelier` by its own height under the ceiling, and keep a metre of free floor in front of every doorway. Light every room with a `lamp` or give the player `"holds": "lantern"`. In a house use `camera.distance` 3 to 3.5.

### Light and fire
`lamp` (1 = street lamp, 0.3 = table lamp) lights the surroundings from near the top of the thing; `burns` (0.3 torch, 1 camp fire, 3 bonfire) adds flames, smoke and flickering light. The nearest twelve lamps and six fires are lit at once. Use them with `dusk` and `night`. The four lights nearest the player cast real shadows. Storms (`rain` above 0.7 at night) bring their own lightning.

### Fighting: `fight`
`{"weapon":"estoc","shield":true,"damage":18,"skill":0.5}` on the player gives captured sword fighting: F cuts (three chain into a combo), C held is the guard (raised at the last moment it parries and the attacker reels), G rolls under a blow.
Opponents need `character`, `health`, `fight` and a `chase` behaviour. They circle, take turns (two at most attack at once), guard, stagger, and drop their weapon when they fall. Weapons: estoc, saber, katana, mace, war_hammer, axe. Put their tag in `bot.fight`.

### Sound
Effects, footsteps and ambience are automatic. `sound: {"music":"none"|"calm"|"adventure","ambience":1}`. Play an effect with the `cue` action or `sound("name")`: cannon, explosion, splash, coin, win, lose, hit, whoosh, alert, chime.

### Scripts: `script`
Rhai code, a string or a list of lines, for what rules cannot say. Hooks: `start()`, `tick(dt)`, `on_event(name)`, `on_touch(tag, thing)`, `on_death(tag, pos)`. Keep state in `this.name`.
Read: `player() player_velocity() facing() health() on_ground() time() get(var) things(tag) nearest(tag, pos) count(tag) pos(h) velocity(h) heading(h) health_of(h) alive(h) has_tag(h, tag) dist(a, b) rand(a, b) lerp(a, b, t) vec(x, y, z)`.
Do: `set(var, n) make(template, pos) remove(h) damage(h, n) push(h, v) set_velocity(h, v) place(h, pos) walk_to(h, pos, speed) stop(h) play(h, clip) say(h, text) mood(h, smile, brow) color(h, r, g, b) tag(h, t) untag(h, t) light(h, power) burn(h, power) thunder(strength) explode(pos, radius, push, damage) puff(pos, dir, size) splash(pos, size) message(text, seconds) sound(name) shake(a) hurt(n) heal(n) teleport(pos) push_player(v) emit(event) goto_state(machine, state) win(text) lose(text)`.
`say` puts a speech bubble over the speaker, moves their lips and frames the two of them over the shoulder.

### A whole game in this style
```json realistic-example
{
  "sailor": 1, "name": "The Last Torch", "seed": 4, "world": { "half": [12, 12], "walls": false },
  "environment": { "biome": "meadow", "mood": "dusk", "plants": false, "rain": 0.4 }, "sound": { "music": "adventure" },
  "player": { "start": [0, 0, 6], "speed": 4.2, "character": "nia", "camera": { "distance": 5, "pitch": 14 }, "fight": { "weapon": "katana", "damage": 24 } },
  "vars": { "fallen": 0 },
  "templates": {
    "yard": { "shape": "box", "size": [12, 0.1, 12], "surface": "paving", "physics": "static" },
    "fire": { "prop": "fire_pit", "physics": "static", "burns": 1.2 },
    "crate": { "prop": "crate", "physics": "dynamic", "scale": 1.5, "body": { "mass": 16 } },
    "raider": { "shape": "box", "size": [0.35, 0.9, 0.35], "character": "victor", "health": 60, "tags": ["enemy"], "behavior": { "kind": "chase", "speed": 2.8, "sight": 40 }, "fight": { "weapon": "axe", "damage": 10, "skill": 0.3 } }
  },
  "objects": [ { "template": "yard", "at": [0, 0.05, 0] }, { "template": "fire", "at": [-5, 0.1, -3] }, { "template": "fire", "at": [5, 0.1, -3] }, { "template": "crate", "at": [7, 0.1, 4], "count": 2, "spacing": 1.4 }, { "template": "raider", "at": [-2, 1, -5] }, { "template": "raider", "at": [3, 1, -7] } ],
  "script": [ "fn start() { message(\"HOLD THE YARD\", 2); }", "fn on_death(tag, pos) { if tag == \"enemy\" { set(\"fallen\", get(\"fallen\") + 1); } }" ],
  "win_when": { "test": "var", "name": "fallen", "op": ">=", "value": 2 },
  "hud": [ { "text": "RAIDERS {fallen}/2" } ], "bot": { "fight": ["enemy"], "give_up": 90 }
}
```
