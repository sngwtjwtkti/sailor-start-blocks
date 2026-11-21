// Phone menus: with mouse emulation off, a real finger tap on a lobby button must open the next screen.
const assert = require('assert');
const os = require('os'), path = require('path');
const { mkdtempSync, writeFileSync, readFileSync, rmSync } = require('fs');
const { spawnSync } = require('child_process');
const { compileGodot } = require('../src/project/compile-godot');
const { godotVersion, writeProject, GODOT_BIN } = require('../src/godot');
const proj = { version: 1, id: 'lt', title: 'LT', engine: 'godot-4', platforms: ['web'], styleDna: { preset: 'realistic' }, assets: [],
  scenes: [{ id: 'main', camera: { mode: 'broadcast' }, stadium: { sport: 'football', home: { name: 'A', color: '#d91e2a' }, away: { name: 'B', color: '#1d4fd8' }, match: { players: 5, minutes: 1, control: 'human' } }, entities: [], rules: [] }] };
(async () => {
  if (!(await godotVersion())) return console.log('lobby-touch: real-engine run skipped');
  const tmp = mkdtempSync(path.join(os.tmpdir(), 'lt-'));
  try {
    const dir = path.join(tmp, 'p'); writeProject(dir, compileGodot(proj).files);
    writeFileSync(path.join(dir, 'probe.gd'), `extends Node
var step := 0
func texts() -> String:
	var t := []
	for b in get_tree().get_nodes_in_group("sailor_menu_btn"):
		if is_instance_valid(b) and not b.is_queued_for_deletion(): t.append(b.text)
	return ",".join(t)
func tap(label: String) -> void:
	for b in get_tree().get_nodes_in_group("sailor_menu_btn"):
		if is_instance_valid(b) and not b.is_queued_for_deletion() and b.text.begins_with(label):
			var e := InputEventScreenTouch.new(); e.index = 0; e.position = get_viewport().get_final_transform() * b.get_global_rect().get_center(); e.pressed = true
			Input.parse_input_event(e)
			var u := InputEventScreenTouch.new(); u.index = 0; u.position = e.position; u.pressed = false
			Input.parse_input_event(u)
			return
	print("PROBE missing ", label)
func _physics_process(_dt: float) -> void:
	step += 1
	if step == 10: print("PROBE menu=", texts()); tap("KICK OFF")
	elif step == 20: print("PROBE after=", texts()); get_tree().quit()
`);
    const pg = path.join(dir, 'project.godot');
    writeFileSync(pg, readFileSync(pg, 'utf8').replace('Sailor="*res://sailor/sailor.gd"', 'Sailor="*res://sailor/sailor.gd"\nProbe="*res://probe.gd"'));
    spawnSync(GODOT_BIN, ['--headless', '--path', dir, '--import'], { encoding: 'utf8', timeout: 180000 });
    const run = spawnSync(GODOT_BIN, ['--headless', '--fixed-fps', '60', '--path', dir], { encoding: 'utf8', timeout: 120000 });
    const log = (run.stdout || '') + (run.stderr || '');
    console.log((log.match(/PROBE .*|SCRIPT ERROR.*|Parse Error.*/g) || []).join('\n'));
    const menu = (log.match(/PROBE menu=(.*)/) || [])[1], after = (log.match(/PROBE after=(.*)/) || [])[1];
    assert.ok(menu && /KICK OFF/.test(menu), 'main menu shown');
    assert.ok(after && after !== menu, 'a finger tap opens the next screen');
    console.log('lobby-touch: passed');
  } finally { rmSync(tmp, { recursive: true, force: true }); }
})().catch((e) => { console.error(e); process.exit(1); });
