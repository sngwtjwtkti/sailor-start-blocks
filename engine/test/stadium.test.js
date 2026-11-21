'use strict';
// Football Step 1: stadium data -> pitch shader, goals, nets, stands, crowd, floodlights and the match ball.
// Structural checks always run; with a Godot binary the stadium runs headless and a scripted shot must score.
const assert = require('assert/strict');
const { mkdtempSync, rmSync, writeFileSync } = require('fs');
const os = require('os');
const path = require('path');
const { spawnSync } = require('child_process');
const { compileGodot } = require('../src/project/compile-godot');
const { validateGameProject } = require('../src/project/schema');
const { godotVersion, writeProject, GODOT_BIN } = require('../src/godot');

const proj = (stadium = {}) => ({
  version: 1, id: 'derby', title: 'Derby Night', engine: 'godot-4', platforms: ['web'], styleDna: { preset: 'realistic' }, assets: [],
  scenes: [{ id: 'match', stadium: { sport: 'football', time: 'night', stripes: 'checker', crowd: 0.9, tiers: 2, home: { name: 'Madrid', color: '#ffffff', accent: '#d4af37' }, away: { name: 'Barca', color: '#004d98', accent: '#a50044' }, ...stadium },
    entities: [
      { id: 'striker', components: { transform: { position: [-2, 0, 0] }, player: { controller: 'top-down', speed: 7 } } },
      { id: 'goals', components: { ui: { widget: 'counter', bind: 'home' } } },
      { id: 'shoot', components: { ui: { widget: 'button', bind: 'shoot' } } },
    ],
    rules: [{ when: 'home.goal', do: [{ action: 'add', var: 'home', value: 1 }] }] }],
});
let count = 0; const t = (name, fn) => { fn(); count++; console.log('ok', name); };

t('stadium data validates and rejects nonsense', () => {
  assert.equal(validateGameProject(proj()).ok, true, validateGameProject(proj()).errors.join());
  const bad = validateGameProject(proj({ length: 500, time: 'noon', home: { color: 'red' }, roof: true }));
  assert.equal(bad.ok, false);
  for (const k of ['stadium.length', 'stadium.time', 'stadium.home.color', 'stadium.roof']) assert.ok(bad.errors.some((e) => e.includes(k)), k);
});
const out = compileGodot(proj());
const f = out.files['scenes/match.tscn'];
const fb = (txt) => txt.match(/path="res:\/\/sailor\/football.gd" id="([^"]+)"/)[1];
t('ships the stadium runtime and shaders', () => {
  for (const k of ['stadium.gd', 'football.gd', 'pitch.gdshader', 'net.gdshader', 'crowd.gdshader', 'led.gdshader']) assert.ok(out.files['sailor/' + k], k);
});
t('pitch, stadium, ball and broadcast camera are placed', () => {
  assert.match(f, /path="res:\/\/sailor\/pitch.gdshader"/);
  assert.match(f, /shader_parameter\/pitch = Vector2\(105.0, 68.0\)/);
  assert.match(f, /shader_parameter\/pattern = 1/);
  assert.match(f, /name="Stadium" type="Node3D"[^\n]*\n[^[]*pitch_length = 105.0/);
  assert.match(f, /night = true/);
  assert.ok(f.includes('[node name="MatchBall" type="RigidBody3D" parent="."]\nposition = Vector3(0.0, 0.11, 0.0)\nscript = ExtResource("' + fb(f) + '")'));
  assert.match(f, /mode = "broadcast"/);
  assert.match(f, /fog_enabled = true/);
  assert.ok(!/= undefined/.test(f), 'no undefined values in tscn');
});
t('resources are declared before use', () => {
  const ext = new Set([...f.matchAll(/\[ext_resource [^\]]*id="([^"]+)"/g)].map((m) => m[1]));
  const sub = new Set([...f.matchAll(/\[sub_resource [^\]]*id="([^"]+)"/g)].map((m) => m[1]));
  for (const m of f.matchAll(/ExtResource\("([^"]+)"\)/g)) assert.ok(ext.has(m[1]), m[1]);
  for (const m of f.matchAll(/SubResource\("([^"]+)"\)/g)) assert.ok(sub.has(m[1]), m[1]);
  assert.equal(+f.match(/load_steps=(\d+)/)[1], ext.size + sub.size + 1);
});
t('day matches keep a shadowed sun and small pitches scale', () => {
  const o = compileGodot(proj({ time: 'day', length: 60, width: 40 })).files['scenes/match.tscn'];
  assert.match(o, /night = false/); assert.match(o, /shadow_enabled = true/); assert.match(o, /pitch = Vector2\(60.0, 40.0\)/);
});
t('a project ball entity becomes the match ball', () => {
  const p = proj(); p.scenes[0].entities.push({ id: 'ball', components: { transform: { position: [0, 0.11, 0] }, ball: { kick: 7 } } });
  const o = compileGodot(p).files['scenes/match.tscn'];
  assert.match(o, new RegExp('name="ball" type="RigidBody3D"[^\\n]*\\n[^[]*ExtResource\\("' + fb(o) + '"')); assert.ok(!/MatchBall/.test(o)); assert.match(o, /shot_power = 28.0/);
});
console.log(count + ' stadium checks passed');

(async () => {
  const v = await godotVersion();
  if (!v) { if (process.env.GODOT_REQUIRED) throw new Error('Godot binary missing'); return console.log('stadium: real-engine run skipped (no godot binary)'); }
  const tmp = mkdtempSync(path.join(os.tmpdir(), 'st-'));
  try {
    const dir = path.join(tmp, 'p'); writeProject(dir, out.files);
    // Probe: after a short settle, shoot from 12m straight at the east goal; it must score and billow the net.
    writeFileSync(path.join(dir, 'probe.gd'), `extends Node
var t := 0.0
var shot := false
var goals := 0
var woodwork := 0
func _ready() -> void:
	Sailor.event_fired.connect(func(ev): if ev == "home.goal": goals += 1)
func _physics_process(dt: float) -> void:
	t += dt
	var b = get_tree().get_first_node_in_group("ball")
	if t > 0.5 and not shot and b:
		shot = true
		b.place(Vector3(40.5, 0.11, 0.0))
		b.kick_ball(Vector3(1, 0, 0.05), 26.0, 8.0, 0.12, "ball.shot")
	if t > 4.0:
		var st = get_tree().get_first_node_in_group("stadium")
		var crowd = st.find_child("Crowd", true, false)
		print("PROBE goals=", goals, " fans=", crowd.multimesh.instance_count, " home=", Sailor.vars.get("home", 0))
		get_tree().quit()
`);
    const pg = path.join(dir, 'project.godot');
    writeFileSync(pg, require('fs').readFileSync(pg, 'utf8').replace('[autoload]\n', '[autoload]\n') + '\n');
    require('fs').appendFileSync(pg, '');
    const txt = require('fs').readFileSync(pg, 'utf8').replace('Sailor="*res://sailor/sailor.gd"', 'Sailor="*res://sailor/sailor.gd"\nProbe="*res://probe.gd"');
    writeFileSync(pg, txt);
    spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--import'], { encoding: 'utf8', timeout: 180000 });
    const run = spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--quit-after', '600'], { encoding: 'utf8', timeout: 180000 });
    const log = (run.stdout || '') + (run.stderr || '');
    const bad = log.split('\n').filter((l) => /SCRIPT ERROR|Parse Error|ERROR:|Failed to load/.test(l) && !/Parameter "m" is null/.test(l)); // headless dummy renderer noise in Godot 4.3
    if (bad.length || !/PROBE/.test(log)) console.log(log.slice(-6000));
    assert.deepEqual(bad, [], 'headless stadium run has no errors');
    const m = log.match(/PROBE goals=(\d+) fans=(\d+) home=(\S+)/);
    assert.ok(m, 'probe reported');
    assert.equal(+m[1], 1, 'the shot scores exactly once');
    assert.ok(+m[2] > 2000, 'stands are full of fans: ' + m[2]);
    assert.equal(+m[3], 1, 'the rule counted the goal');
    console.log(`stadium: ran on ${v}, shot scored, ${m[2]} fans`);
  } finally { rmSync(tmp, { recursive: true, force: true }); }
})().catch((e) => { console.error(e); process.exit(1); });
