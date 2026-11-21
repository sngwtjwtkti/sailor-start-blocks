// Football front end: lobby screens, quick match and a Manager Career match run in real Godot without errors,
// and a career result updates the league table, week and budget.
const assert = require('assert');
const os = require('os'), path = require('path');
const { mkdtempSync, writeFileSync, readFileSync, rmSync } = require('fs');
const { spawnSync } = require('child_process');
const { compileGodot } = require('../src/project/compile-godot');
const { validateGameProject } = require('../src/project/schema');
const { godotVersion, writeProject, GODOT_BIN } = require('../src/godot');
const proj = (match) => ({
  version: 1, id: 'lobby', title: 'Lobby', engine: 'godot-4', platforms: ['web'], styleDna: { preset: 'realistic' }, assets: [],
  scenes: [{ id: 'main', camera: { mode: 'broadcast' }, stadium: { sport: 'football', home: { name: 'Sailors', color: '#d91e2a' }, away: { name: 'Pirates', color: '#1d4fd8' }, match } }], entities: [], rules: [],
});
const errsOf = (r) => (Array.isArray(r) ? r : (r && r.errors) || []);
assert.deepEqual(errsOf(validateGameProject(proj({ lobby: true }))), [], 'lobby flag is valid');
assert.ok(errsOf(validateGameProject(proj({ lobby: 'yes' }))).length > 0, 'lobby must be boolean');
assert.match(compileGodot(proj({})).files['main.tscn'] || JSON.stringify(compileGodot(proj({})).files), /lobby = true/);
assert.match(JSON.stringify(compileGodot(proj({ lobby: false })).files), /lobby = false/);
(async () => {
  if (!(await godotVersion())) return console.log('lobby: real-engine run skipped');
  const tmp = mkdtempSync(path.join(os.tmpdir(), 'lb-'));
  try {
    const dir = path.join(tmp, 'p'); writeProject(dir, compileGodot(proj({ players: 7, minutes: 1, control: 'human' })).files);
    writeFileSync(path.join(dir, 'probe.gd'), `extends Node
var step := 0
func _physics_process(_dt: float) -> void:
	var m = get_tree().get_first_node_in_group("match")
	if m == null or m._lobby == null: return
	var L = m._lobby
	step += 1
	if step == 5:
		L._career = L._new_career()
		print("PROBE waiting=", m.players.size())
		L.quick_menu(); L.settings_menu(); L.career_hub(); L.squad_screen(); L.tactics_screen(); L.table_screen(); L.transfers_screen()
		var b0 = float(L._career.budget); L._buy(0)
		print("PROBE bought=", float(L._career.budget) < b0)
		L._play_career()
	elif step == 30:
		print("PROBE started=", m.players.size())
		m.clock = m.minutes * 60.0
		m.half = 2
		m.score = [2, 1]
	elif step == 40:
		print("PROBE week=", int(L._career.week), " pts=", L._career.table[m.home_name][6])
		L._continue()
	elif step == 50:
		print("PROBE reset=", m.players.size(), " mode=", Sailor.mode)
		get_tree().quit()
`);
    const pg = path.join(dir, 'project.godot');
    writeFileSync(pg, readFileSync(pg, 'utf8').replace('Sailor="*res://sailor/sailor.gd"', 'Sailor="*res://sailor/sailor.gd"\nProbe="*res://probe.gd"'));
    spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--import'], { encoding: 'utf8', timeout: 180000 });
    const run = spawnSync(GODOT_BIN, ['--headless', '--fixed-fps', '60', '--path', dir], { encoding: 'utf8', timeout: 120000 });
    const log = (run.stdout || '') + (run.stderr || '');
    const bad = log.split('\n').filter((l) => /SCRIPT ERROR|Parse Error|ERROR:|Failed to load/.test(l) && !/Parameter "m" is null/.test(l));
    if (bad.length) console.log('BAD', bad.slice(0, 12).join('\n'));
    assert.deepEqual(bad, [], 'lobby has no errors');
    const probes = log.match(/PROBE .*/g) || [];
    console.log(probes.join('\n'));
    assert.match(log, /PROBE waiting=0/, 'match waits for the lobby');
    assert.match(log, /PROBE bought=true/, 'transfer spends budget');
    assert.match(log, /PROBE started=14/, 'career match fields both teams');
    assert.match(log, /PROBE week=1 pts=3/, 'a 2-1 career win gives 3 points and advances the week');
    assert.match(log, /PROBE reset=0 mode=play/, 'continue returns to the lobby');
    console.log('lobby checks passed');
  } finally { rmSync(tmp, { recursive: true, force: true }); }
})().catch((e) => { console.error(e); process.exit(1); });
