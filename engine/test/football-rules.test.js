'use strict';
const assert = require('assert/strict');
const fs = require('fs');
const path = require('path');
const os = require('os');
const { spawnSync } = require('child_process');
const { compileGodot } = require('../src/project/compile-godot');
const { writeProject, GODOT_BIN } = require('../src/godot');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'football-rules-'));
try {
  const project = { version: 1, id: 'rules', title: 'Rules', engine: 'godot-4', platforms: ['web'], assets: [], scenes: [{ id: 'match', stadium: { match: { players: 11, control: 'human', lobby: false } }, entities: [], rules: [] }] };
  writeProject(tmp, compileGodot(project).files);
  fs.writeFileSync(path.join(tmp, 'probe.gd'), `extends Node
var failed: int = 0
var events: Array = []
func check(ok: bool, name: String) -> void:
	if not ok:
		failed += 1
		print("FAILED ", name)
func _ready():
	Sailor.event_fired.connect(func(ev): events.append(ev))
	call_deferred("run_checks")
func run_checks():
	await get_tree().physics_frame
	await get_tree().physics_frame
	var m = get_tree().get_first_node_in_group("match")
	var home = m.team(0)
	var away = m.team(1)
	for p in home: p.global_position = Vector3(-10, 0, 0)
	for p in away: p.global_position = Vector3(20, 0, 0)
	away[0].global_position.x = 40
	var striker = home[10]
	striker.global_position.x = 25
	var passer = home[5]
	m.ball.place(Vector3(10, 0.11, 0))
	m._kick(passer, Vector3.RIGHT, 12, 0, 0, "ball.pass")
	check(striker in m._offside, "offside uses second-last opponent at kick time")
	check(not events.has("offside"), "position alone is not an offence")
	striker.global_position.x = 15
	check(m._involvement(striker), "moving back onside cannot erase kick-time offence")
	check(m._restart_kind == "indirect" and m._restart_team == 1, "offside awards opponent indirect free kick")
	check(m._flag.visible, "assistant referee raises flag")
	m._begin_restart("corner", 0, Vector3(52, 0, 33))
	m._kick(passer, Vector3.RIGHT, 12, 0, 0.3, "ball.cross")
	check(m._offside.is_empty(), "direct corner is exempt from offside")
	striker.global_position.x = -4
	m.ball.place(Vector3(-10, 0.11, 0))
	m._kick(passer, Vector3.RIGHT, 12, 0, 0, "ball.pass")
	check(striker not in m._offside, "own half is onside")
	striker.global_position.x = 25
	m.ball.place(Vector3(28, 0.11, 0))
	m._kick(passer, Vector3.RIGHT, 12, 0, 0, "ball.pass")
	check(striker not in m._offside, "behind ball is onside")
	m.ball.last_team = 1
	m.handle_boundary(Vector3(54, 0.2, 12))
	check(m._restart_kind == "corner" and m._restart_team == 0, "defender last touch awards attacking corner")
	m._clear_restart()
	m.ball.last_team = 0
	m.handle_boundary(Vector3(54, 0.2, 12))
	check(m._restart_kind == "goal_kick" and m._restart_team == 1, "attacker last touch awards defending goal kick")
	m._begin_restart("free_kick", 0, Vector3(30, 0, 3))
	var wall: int = 0
	for p in away:
		if p.role != "gk" and p.flat_pos().distance_to(m._restart_at) < 9.3: wall += 1
	check(wall >= 3, "free kick builds a three-player wall")
	check(m.ball.freeze, "dead ball stays still before kick")
	m._restart_t = -1.0
	Sailor.press("shoot")
	m._set_play(0.016)
	check(m._restart_kind == "" and not m.ball.freeze and m.ball.linear_velocity.length() > 12, "human free kick returns to live play")
	check(home[0]._anim != null and home[0]._skeleton != null, "actual skinned model has animation player and skeleton")
	check(home[0]._rig.get_child(0).scale.y < 2, "footballer scale is human sized")
	m.half = 2
	check(m.atk(0) == -1, "teams exchange ends at halftime")
	print("RULES checked failures=", failed)
	get_tree().quit(failed)
`);
  const pg = path.join(tmp, 'project.godot');
  fs.writeFileSync(pg, fs.readFileSync(pg, 'utf8').replace('Sailor="*res://sailor/sailor.gd"', 'Sailor="*res://sailor/sailor.gd"\nProbe="*res://probe.gd"'));
  spawnSync(GODOT_BIN, ['--headless', '--path', tmp, '--import'], { timeout: 120000 });
  const run = spawnSync(GODOT_BIN, ['--headless', '--path', tmp], { encoding: 'utf8', timeout: 30000 });
  const log = run.stdout + run.stderr;
  console.log(log);
  assert.equal(run.status, 0);
  assert.match(log, /RULES checked failures=0/);
  assert.doesNotMatch(log, /SCRIPT ERROR|Parse Error/);
} finally { fs.rmSync(tmp, { recursive: true, force: true }); }