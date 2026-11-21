'use strict';
// Football Step 2: stadium.match -> two engine-owned teams with formation AI, keepers, controls and a clock.
// Structural checks always run; with a Godot binary a full AI-vs-AI match is simulated headless.
const assert = require('assert/strict');
const { mkdtempSync, rmSync, writeFileSync, readFileSync } = require('fs');
const os = require('os');
const path = require('path');
const { spawnSync } = require('child_process');
const { compileGodot } = require('../src/project/compile-godot');
const { validateGameProject } = require('../src/project/schema');
const { godotVersion, writeProject, GODOT_BIN } = require('../src/godot');

const proj = (match) => ({
  version: 1, id: 'derby', title: 'Derby', engine: 'godot-4', platforms: ['web'], styleDna: { preset: 'realistic' }, assets: [],
  scenes: [{ id: 'match', stadium: { sport: 'football', time: 'day', home: { name: 'Sailors', color: '#d91e2a' }, away: { name: 'Pirates', color: '#1d4fd8' }, match }, entities: [], rules: [] }],
});
let count = 0; const t = (name, fn) => { fn(); count++; };
const errs = (p) => { const r = validateGameProject(p); return r.ok ? [] : r.errors.map((e) => e.path || String(e)); };

t('a valid match passes and compiles to a Match node with runtime files', () => {
  const p = proj({ formation: '4-3-3', players: 11, minutes: 3, difficulty: 0.7 });
  assert.deepEqual(errs(p), []);
  const o = compileGodot(p);
  const f = o.files['scenes/match.tscn'];
  assert.match(f, /name="Match" type="Node3D"/); assert.match(f, /per_side = 11/); assert.match(f, /home_name = "SAI"/); assert.match(f, /human_team = true/);
  assert.ok(o.files['sailor/match.gd'] && o.files['sailor/footballer.gd']);
});
t('bad match data is rejected with exact paths', () => {
  const e = errs(proj({ formation: '4-x', players: 30, minutes: 0, control: 'bot', extra: 1 })).join(' ');
  for (const k of ['formation', 'players', 'minutes', 'control', 'extra']) assert.ok(e.includes('match.' + k), k + ' in ' + e);
});
t('a stadium without match spawns no teams', () => {
  assert.ok(!/name="Match"/.test(compileGodot(proj(undefined)).files['scenes/match.tscn']));
});
console.log(count + ' match checks passed');

(async () => {
  const v = await godotVersion();
  if (!v) { if (process.env.GODOT_REQUIRED) throw new Error('Godot binary missing'); return console.log('match: real-engine run skipped (no godot binary)'); }
  const tmp = mkdtempSync(path.join(os.tmpdir(), 'mt-'));
  try {
    const dir = path.join(tmp, 'p'); writeProject(dir, compileGodot(proj({ players: 11, minutes: 3, difficulty: 0.7, control: 'ai' })).files);
    writeFileSync(path.join(dir, 'probe.gd'), `extends Node
var c := {}
var mx := 0.0
func _ready() -> void:
	Sailor.event_fired.connect(func(ev): c[ev] = c.get(ev, 0) + 1)
func _physics_process(_dt: float) -> void:
	var b = get_tree().get_first_node_in_group("ball")
	if b: mx = max(mx, abs(b.global_position.x))
	if c.get("fulltime", 0) > 0 or Engine.get_physics_frames() > 13000:
		var m = get_tree().get_first_node_in_group("match")
		print("PROBE players=", m.players.size(), " ", JSON.stringify(c), " score=", m.score, " stats=", JSON.stringify(m.stats), " maxx=", mx)
		get_tree().quit()
`);
    const pg = path.join(dir, 'project.godot');
    writeFileSync(pg, readFileSync(pg, 'utf8').replace('Sailor="*res://sailor/sailor.gd"', 'Sailor="*res://sailor/sailor.gd"\nProbe="*res://probe.gd"'));
    spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--import'], { encoding: 'utf8', timeout: 180000 });
    const run = spawnSync(GODOT_BIN, ['--headless', '--fixed-fps', '60', '--path', dir], { encoding: 'utf8', timeout: 300000 });
    const log = (run.stdout || '') + (run.stderr || '');
    const bad = log.split('\n').filter((l) => /SCRIPT ERROR|Parse Error|ERROR:|Failed to load/.test(l) && !/Parameter "m" is null/.test(l)); // headless dummy renderer noise in Godot 4.3
    const line = (log.match(/PROBE .*/) || [''])[0];
    if (bad.length || !line) console.log(log.slice(-5000));
    assert.deepEqual(bad, [], 'headless match has no errors');
    console.log('match:', line);
    const ev = JSON.parse(line.match(/players=\d+ (\{.*?\}) score/)[1]);
    assert.equal(+line.match(/players=(\d+)/)[1], 22, '22 players on the pitch');
    assert.ok((ev['pass.complete'] || 0) >= 5, 'teams pass the ball');
    assert.ok((ev['ball.shot'] || 0) >= 1, 'someone shoots');
    assert.ok((ev.halftime || 0) === 1 && (ev.fulltime || 0) === 1, 'clock reaches half and full time');
    // Human control: contextual pads, player switching and every action path run without script errors.
    const dir2 = path.join(tmp, 'h'); writeProject(dir2, compileGodot(proj({ players: 7, minutes: 1, control: 'human', lobby: false })).files);
    writeFileSync(path.join(dir2, 'probe.gd'), `extends Node
var c := {}
var acts := ["shoot", "pass", "through", "tackle", "slide", "switch", "swipe.left", "swipe.up", "swipe.down"]
func _ready() -> void:
	Sailor.event_fired.connect(func(ev): c[ev] = c.get(ev, 0) + 1)
func _physics_process(_dt: float) -> void:
	var f := Engine.get_physics_frames()
	var m = get_tree().get_first_node_in_group("match")
	if m and m.human:
		var b = get_tree().get_first_node_in_group("ball")
		var d: Vector3 = b.global_position - m.human.global_position
		Sailor.joy = Vector2(d.x, d.z).normalized() if f % 200 < 150 else Vector2(1, 0)
		if f % 45 == 0:
			Sailor.press(acts[(f / 45) % acts.size()])
	if c.get("fulltime", 0) > 0 or f > 4200:
		print("PROBE human=", m.human != null, " ", JSON.stringify(c))
		get_tree().quit()
`);
    const pg2 = path.join(dir2, 'project.godot');
    writeFileSync(pg2, readFileSync(pg2, 'utf8').replace('Sailor="*res://sailor/sailor.gd"', 'Sailor="*res://sailor/sailor.gd"\nProbe="*res://probe.gd"'));
    spawnSync(GODOT_BIN, ['--headless', '--path', dir2, '--import'], { encoding: 'utf8', timeout: 180000 });
    const run2 = spawnSync(GODOT_BIN, ['--headless', '--fixed-fps', '60', '--path', dir2], { encoding: 'utf8', timeout: 300000 });
    const log2 = (run2.stdout || '') + (run2.stderr || '');
    const bad2 = log2.split('\n').filter((l) => /SCRIPT ERROR|Parse Error|ERROR:|Failed to load/.test(l) && !/Parameter "m" is null/.test(l));
    const line2 = (log2.match(/PROBE .*/) || [''])[0];
    if (bad2.length || !line2) console.log(log2.slice(-5000));
    assert.deepEqual(bad2, [], 'human-controlled match has no errors');
    console.log('match (human):', line2);
    assert.match(line2, /human=true/); assert.match(line2, /"fulltime":1/);
  } finally { rmSync(tmp, { recursive: true, force: true }); }
})().catch((e) => { console.error(e); process.exit(1); });
