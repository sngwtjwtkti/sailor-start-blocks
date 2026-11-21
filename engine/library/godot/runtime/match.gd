extends Node3D
# Engine-owned football match: two full teams in formation, contextual mobile controls, possession,
# dribbling, assisted passing, through balls, finesse/chip/power shots, skill moves, tackles, slides,
# fouls and penalties, goalkeeper AI (angle play, dives, catches, distribution), match clock and
# scoreboard. Games never script players; rules react to events: pass.complete, tackle.won, foul,
# card.yellow, penalty, keeper.save, keeper.catch, skill, halftime, fulltime, match.win/lose/draw.

@export var formation: String = "4-3-3"
@export var away_formation: String = "4-4-2"
@export var per_side: int = 11
@export var minutes: float = 4.0
@export var difficulty: float = 0.55
@export var human_team: bool = true
@export var lobby: bool = true
@export var home_name: String = "HOME"
@export var away_name: String = "AWAY"

var home_color: Color = Color(0.85, 0.12, 0.16)
var away_color: Color = Color(0.11, 0.31, 0.85)
var accent: Color = Color(1, 1, 1)
var hl: float = 52.5
var hw: float = 34.0
var ball: RigidBody3D
var players: Array = []
var owner_p: Node = null
var possession: int = -1
var human: Node = null
var receiver: Node = null
var receiver_t: float = 0.0
var passer: Node = null
var score: Array = [0, 0]
var clock: float = 0.0
var half: int = 1
var kickoff_team: int = 0
var stats: Dictionary = {"passes": [0, 0], "shots": [0, 0], "tackles": [0, 0], "saves": [0, 0], "fouls": [0, 0]}
var _shot_live: bool = false
var _shot_clock: float = -99.0
var _save_roll: Dictionary = {}
var _swipe: String = ""
var _swipe_t: float = 0.0
var _ready_ok: bool = false
var _hud: CanvasLayer
var _board: Label
var _info: Label
var _atk: Array = []
var _def: Array = []
var _sprint_btn: Button
var _press_btn: Button
var _flash_t: float = 0.0
var _rng: RandomNumberGenerator = RandomNumberGenerator.new()
var _offside: Array = []
var _offside_team: int = -1
var _restart_kind: String = ""
var _restart_team: int = -1
var _restart_at: Vector3 = Vector3.ZERO
var _restart_t: float = 0.0
var _taker: Node = null
var _indirect_team: int = -1
var _indirect_kicker: Node = null
var _flag: MeshInstance3D
var _flag_t: float = 0.0
var _switch_cd: float = 0.0
var _radar: Control
var _lobby: Node = null
var _clock_l: Label
var _ui: Control
var _score_l: Label
const Rules = preload("res://sailor/football_rules.gd")

func _ready() -> void:
	add_to_group("match")
	_rng.seed = 7
	call_deferred("_setup")

func atk(t: int) -> float:
	return (1.0 if t == 0 else -1.0) * (1.0 if half == 1 else -1.0)

func _setup() -> void:
	var st: Node = get_tree().get_first_node_in_group("stadium")
	if st:
		hl = float(st.pitch_length) * 0.5
		hw = float(st.pitch_width) * 0.5
		home_color = st.home_color
		away_color = st.away_color
		accent = st.accent
	ball = get_tree().get_first_node_in_group("ball") as RigidBody3D
	if ball == null:
		push_warning("match: no ball")
		return
	if lobby and human_team:
		# Engine-owned front end (Kick Off, Manager Career, Settings); the match starts from its choice.
		_lobby = load("res://sailor/lobby.gd").new()
		_lobby.game = self
		add_child(_lobby)
		return
	start_match()

func start_match() -> void:
	_spawn(0, formation, home_color, Color(1, 1, 1))
	_spawn(1, away_formation, away_color, accent)
	Sailor.event_fired.connect(_on_event)
	_build_hud()
	_ready_ok = true
	_kickoff(0)
	Sailor.emit("match.start", self)

func _lines_for(f: String) -> Array:
	var out: Array = []
	for part in f.split("-"):
		if part.is_valid_int() and int(part) > 0:
			out.append(int(part))
	var total: int = 0
	for x in out:
		total += int(x)
	if total == per_side - 1 and out.size() >= 1:
		return out
	var table: Dictionary = {1: [1], 2: [1, 1], 3: [2, 1], 4: [2, 2], 5: [2, 2, 1], 6: [2, 3, 1], 7: [3, 3, 1], 8: [3, 3, 2], 9: [4, 3, 2], 10: [4, 3, 3]}
	return table.get(per_side - 1, [])

func _spawn(t: int, f: String, kit: Color, trim: Color) -> void:
	var s: float = atk(t)
	var gk: Node = _make(t, "gk", Vector2(-hl + 2.0, 0.0), kit, trim, 1)
	var lines: Array = _lines_for(f)
	var num: int = 2
	for i in lines.size():
		var n: int = int(lines[i])
		var fx: float = lerp(-0.62, -0.1, float(i) / max(lines.size() - 1, 1))
		var role: String = "def" if i == 0 else ("fwd" if i == lines.size() - 1 else "mid")
		if lines.size() == 1:
			role = "mid"
		for j in n:
			var fz: float = 0.0 if n == 1 else lerp(-0.72, 0.72, float(j) / float(n - 1))
			_make(t, role, Vector2(fx * hl, fz * hw), kit, trim, num)
			num += 1
	gk.set_meta("captain", false)
	if s < 0.0:
		gk.rotation.y = PI

func _make(t: int, role: String, a: Vector2, kit: Color, trim: Color, num: int) -> Node:
	var p: CharacterBody3D = load("res://sailor/footballer.gd").new()
	p.name = "%s_%d" % ["Home" if t == 0 else "Away", num]
	add_child(p)
	p.setup(t, role, a, kit, trim, num)
	if role == "gk":
		p.speed = 6.0
	players.append(p)
	return p

func team(t: int) -> Array:
	var out: Array = []
	for p in players:
		if p.team == t:
			out.append(p)
	return out

func keeper(t: int) -> Node:
	for p in players:
		if p.team == t and p.role == "gk":
			return p
	return null

func bpos() -> Vector3:
	return Vector3(ball.global_position.x, 0.0, ball.global_position.z)

func _home_pos(p: Node, kickoff: bool) -> Vector3:
	var s: float = atk(p.team)
	var x: float = s * p.anchor.x
	if kickoff:
		x = s * min(p.anchor.x, -1.5)
	return Vector3(x, 0.0, p.anchor.y * (0.85 if kickoff else 1.0))

func _kickoff(t: int) -> void:
	_clear_restart()
	_offside.clear()
	_indirect_team = -1
	ball._dead = 0.0
	kickoff_team = t
	owner_p = null
	receiver = null
	for p in players:
		p.global_position = _home_pos(p, true)
		p.velocity = Vector3.ZERO
		p.stun = 0.0
		p.hold = 0.0
		p.rotation.y = atan2(atk(p.team), 0.0)
	var taker: Node = _nearest(team(t), Vector3.ZERO, "gk")
	if taker:
		taker.global_position = Vector3(-atk(t) * 0.6, 0.0, 0.0)
	ball.place(Vector3(0.0, 0.11, 0.0))
	possession = t
	_set_human(taker if t == 0 else _nearest(team(0), Vector3.ZERO, "gk"))

func _nearest(list: Array, at: Vector3, skip_role: String = "", skip: Node = null) -> Node:
	var best: Node = null
	var bd: float = INF
	for p in list:
		if p == skip or p.role == skip_role:
			continue
		var d: float = p.flat_pos().distance_to(at)
		if d < bd:
			bd = d
			best = p
	return best

func _set_human(p: Node) -> void:
	if not human_team or p == human:
		return
	if human and is_instance_valid(human):
		human.set_human(false)
	human = p
	if human:
		human.set_human(true)
		Sailor.player = human

# ---------------------------------------------------------------- frame
func _physics_process(dt: float) -> void:
	if not _ready_ok or Sailor.mode != "play":
		for p in players:
			p.want = Vector3.ZERO
		return
	clock += dt
	if _flag_t > 0.0:
		_flag_t -= dt
		if _flag and _flag_t <= 0.0:
			_flag.visible = false
	if _restart_kind != "":
		_set_play(dt)
		_clock_tick()
		_refresh_hud(dt)
		return
	if ball._dead > 0.0:
		for p in players:
			p.want = Vector3.ZERO
		_refresh_hud(dt)
		return
	_swipe_t -= dt
	for g in ["swipe.left", "swipe.right", "swipe.up", "swipe.down"]:
		if Sailor.consume(g):
			_swipe = g
			_swipe_t = 0.55
	receiver_t -= dt
	_switch_cd -= dt
	if receiver_t <= 0.0:
		receiver = null
	_possession()
	_choose_human()
	for p in players:
		if p == human:
			_human(p, dt)
		elif p.role == "gk":
			_keeper(p, dt)
		elif p == owner_p:
			_ai_owner(p)
		else:
			_off_ball(p)
	_dribble()
	_clock_tick()
	_refresh_hud(dt)

func _possession() -> void:
	var b: Vector3 = bpos()
	if ball.global_position.y > 0.9:
		return
	if owner_p and (owner_p.busy() or owner_p.flat_pos().distance_to(b) > 2.0):
		owner_p = null
	var best: Node = owner_p
	var bd: float = 1.3
	for p in players:
		if p.busy() or p.hold > 0.0 or p.touch_cd > 0.15 and p != owner_p:
			continue
		var d: float = p.flat_pos().distance_to(b)
		if d < bd and (owner_p == null or (p.team == owner_p.team and d < 0.6)):
			bd = d
			best = p
	if best != owner_p and best != null:
		if _involvement(best):
			return
		ball.touched(best)
		if owner_p == null and passer and is_instance_valid(passer) and best != passer:
			if best.team == passer.team:
				stats["passes"][best.team] += 1
				Sailor.emit("pass.complete", best)
			passer = null
		owner_p = best
		receiver = null
		if possession != best.team:
			possession = best.team
			_shot_live = false
	if owner_p:
		_shot_live = false

func _choose_human() -> void:
	if not human_team:
		return
	if owner_p and owner_p.team == 0 and owner_p.role != "gk":
		_set_human(owner_p)
	elif receiver and receiver.team == 0:
		_set_human(receiver)
	elif Sailor.consume("switch") or Input.is_action_just_pressed("fc_c"):
		var cands: Array = []
		for p in team(0):
			if p != human and p.role != "gk":
				cands.append(p)
		_set_human(_nearest(cands, bpos()))
	elif _switch_cd <= 0.0 and (possession == 1 or owner_p == null) and human and not human.busy():
		# Auto-switch: always give the human the outfield player best placed to reach the ball next.
		var aim: Vector3 = bpos() + Vector3(ball.linear_velocity.x, 0.0, ball.linear_velocity.z) * 0.45
		var best: Node = _nearest(team(0), aim, "gk")
		if best and best != human and best.flat_pos().distance_to(aim) + 2.5 < human.flat_pos().distance_to(aim):
			_set_human(best)
			_switch_cd = 0.45

# ---------------------------------------------------------------- human
func _human(p: Node, dt: float) -> void:
	var input: Vector2 = (Input.get_vector("move_left", "move_right", "move_forward", "move_back") + Sailor.joy).limit_length(1.0)
	var cam: Camera3D = get_viewport().get_camera_3d()
	var yaw: float = cam.global_rotation.y if cam else 0.0
	var dir: Vector3 = Vector3(input.x, 0.0, input.y).rotated(Vector3.UP, yaw)
	var sprint: bool = Input.is_key_pressed(KEY_SHIFT) or (_sprint_btn != null and _sprint_btn.button_pressed and _sprint_btn.is_visible_in_tree()) or input.length() > 0.97
	var pressing: bool = Input.is_key_pressed(KEY_E) or (_press_btn != null and _press_btn.button_pressed and _press_btn.is_visible_in_tree())
	var has: bool = owner_p == p
	if not has and pressing and owner_p and owner_p.team != p.team:
		dir = (owner_p.flat_pos() + owner_p.velocity * 0.25 - p.flat_pos()).normalized()
		sprint = true
	elif not has and possession != 0 and dir.length() < 0.1 and owner_p and owner_p.team != p.team:
		# Jockey: with no input, hold the line between the carrier and goal instead of standing still.
		var g: Vector3 = Vector3(-atk(p.team) * hl, 0.0, 0.0)
		var spot: Vector3 = owner_p.flat_pos().lerp(g, 0.12)
		if p.flat_pos().distance_to(spot) > 1.0:
			dir = (spot - p.flat_pos()).normalized() * 0.6
	p.want = dir
	p.sprinting = sprint
	if has:
		var a_shoot: bool = Sailor.consume("shoot") or Input.is_action_just_pressed("fc_a")
		var a_pass: bool = Sailor.consume("pass") or Input.is_action_just_pressed("fc_b")
		var a_thru: bool = Sailor.consume("through") or Input.is_action_just_pressed("fc_c")
		if a_shoot:
			_shoot(p, dir, _swipe if _swipe_t > 0.0 else "")
			_swipe_t = 0.0
		elif a_pass or a_thru:
			var aim: Vector3 = dir if dir.length() > 0.2 else p.forward()
			var mate: Node = _pass_target(p, aim)
			_pass(p, mate, a_thru, aim)
		elif _swipe_t > 0.0 and (_swipe == "swipe.left" or _swipe == "swipe.right"):
			_skill(p, _swipe)
			_swipe_t = 0.0
	else:
		Sailor.consume("shoot")
		Sailor.consume("pass")
		Sailor.consume("through")
		var a_tackle: bool = Sailor.consume("tackle") or Input.is_action_just_pressed("fc_b")
		var a_slide: bool = Sailor.consume("slide") or Input.is_action_just_pressed("fc_a")
		if a_tackle:
			_tackle(p, 0.72)
		elif a_slide and p.act_cd <= 0.0 and not p.busy():
			p.act_cd = 1.2
			var tgt: Vector3 = owner_p.flat_pos() if owner_p else bpos()
			p.slide(tgt - p.flat_pos())
	if p.slide_t > 0.0:
		_slide_contact(p)

# ---------------------------------------------------------------- actions
func _goal_of(t: int) -> Vector3:
	return Vector3(atk(t) * hl, 0.0, 0.0)

func _shoot(p: Node, dir: Vector3, mod: String) -> void:
	var g: Vector3 = _goal_of(p.team)
	var dist: float = p.flat_pos().distance_to(g)
	var gk: Node = keeper(1 - p.team)
	var far: float = -sign(gk.global_position.z) if gk and abs(gk.global_position.z) > 0.4 else (1.0 if dir.z >= 0.0 else -1.0)
	var aimz: float = clamp(p.global_position.z * 0.15 + dir.z * 3.0 + far * 1.6, -3.2, 3.2)
	var to: Vector3 = Vector3(g.x, 0.0, aimz) - bpos()
	var power: float = clamp(17.0 + dist * 0.42, 18.0, 31.0)
	var lift: float = 0.06 + dist * 0.0035
	var curl: float = 0.0
	var ev: String = "ball.shot"
	match mod:
		"swipe.up":
			power *= 0.62
			lift = 0.42 + dist * 0.004
			ev = "ball.chip"
		"swipe.down":
			power *= 0.86
			curl = far * -atk(p.team) * 34.0
			to = to.rotated(Vector3.UP, far * atk(p.team) * 0.09)
		"swipe.right", "swipe.left":
			power = min(power * 1.18, 34.0)
			lift *= 0.7
	if not p.human:
		to = to.rotated(Vector3.UP, _rng.randf_range(-0.06, 0.06) * (1.4 - difficulty))
	p.face(to, 1.0)
	stats["shots"][p.team] += 1
	_kick(p, to, power, curl, lift, ev)
	if ev != "ball.shot":
		Sailor.emit("ball.shot", ball)

func _kick(p: Node, dir: Vector3, power: float, curl: float, lift: float, ev: String) -> void:
	var exempt: bool = _restart_kind in ["corner", "goal_kick", "throw_in"]
	if _restart_kind != "":
		if _restart_kind == "indirect":
			_indirect_team = p.team
			_indirect_kicker = p
		_clear_restart()
	_offside = [] if exempt else Rules.offside_candidates(players, p.team, atk(p.team), ball.global_position.x, p)
	_offside_team = p.team
	ball.touched(p)
	p.kick_pose = 0.35
	ball.kick_ball(dir, power, curl, lift, ev)
	p.touch_cd = 0.4
	owner_p = null
	passer = p

func _lane_open(from: Vector3, to: Vector3, foe: int) -> float:
	var best: float = 8.0
	var seg: Vector3 = to - from
	var L: float = max(seg.length(), 0.01)
	for o in team(foe):
		var rel: Vector3 = o.flat_pos() - from
		var u: float = clamp(rel.dot(seg) / (L * L), 0.0, 1.0)
		var d: float = (from + seg * u).distance_to(o.flat_pos())
		best = min(best, d)
	return best

func _pass_target(p: Node, aim: Vector3) -> Node:
	var best: Node = null
	var bs: float = -INF
	var from: Vector3 = p.flat_pos()
	for m in team(p.team):
		if m == p:
			continue
		if m in Rules.offside_candidates(players, p.team, atk(p.team), ball.global_position.x, p):
			continue
		var to: Vector3 = m.flat_pos() - from
		var d: float = to.length()
		if d < 3.0 or d > 45.0:
			continue
		var dot: float = to.normalized().dot(aim.normalized())
		if dot < 0.35:
			continue
		var s: float = dot * 10.0 - d * 0.12 + _lane_open(from, m.flat_pos(), 1 - p.team) * 0.8
		if s > bs:
			bs = s
			best = m
	return best

func _pass(p: Node, mate: Node, through: bool, aim: Vector3) -> void:
	var from: Vector3 = bpos()
	var tgt: Vector3 = from + aim.normalized() * 14.0
	if mate:
		var d: float = from.distance_to(mate.flat_pos())
		var travel: float = d / clamp(9.0 + d * 0.5, 10.0, 24.0)
		tgt = mate.flat_pos() + Vector3(mate.velocity.x, 0.0, mate.velocity.z) * travel
		if through:
			tgt += Vector3(atk(p.team) * clamp(d * 0.35, 4.0, 10.0), 0.0, 0.0)
		tgt.x = clamp(tgt.x, -hl + 1.0, hl - 1.0)
		tgt.z = clamp(tgt.z, -hw + 1.0, hw - 1.0)
		receiver = mate
		receiver_t = 2.5
	var dd: float = from.distance_to(tgt)
	var power: float = clamp(8.0 + dd * 0.55, 9.0, 25.0)
	var lift: float = 0.03
	if dd > 28.0 or (mate and _lane_open(from, tgt, 1 - p.team) < 1.2):
		lift = 0.34
		power = clamp(sqrt(dd * 9.8 / 0.72), 12.0, 26.0)
	var dir: Vector3 = tgt - from
	if not p.human:
		dir = dir.rotated(Vector3.UP, _rng.randf_range(-0.05, 0.05) * (1.3 - difficulty))
	p.face(dir, 1.0)
	_kick(p, dir, power, 0.0, lift, "ball.pass")

func _skill(p: Node, sw: String) -> void:
	# Body feint: the carrier drags the ball across and bursts away from the nearest defender.
	var side: Vector3 = Vector3(p.forward().z, 0.0, -p.forward().x) * (1.0 if sw == "swipe.left" else -1.0)
	ball.linear_velocity = Vector3(0, ball.linear_velocity.y, 0) + side * 4.5 + p.forward() * 2.0
	p.velocity += side * 5.0
	p.touch_cd = 0.25
	for o in team(1 - p.team):
		if o.flat_pos().distance_to(p.flat_pos()) < 3.0:
			o.stumble(0.45)
	Sailor.emit("skill", p)

func _tackle(p: Node, chance: float) -> void:
	if p.act_cd > 0.0 or p.busy():
		return
	p.act_cd = 0.45
	if p.human:
		chance = max(chance, 0.9)
	if owner_p == null or owner_p.team == p.team:
		if bpos().distance_to(p.flat_pos()) < 1.4:
			ball.linear_velocity = p.forward() * 5.0
		return
	var d: float = owner_p.flat_pos().distance_to(p.flat_pos())
	if d > 2.6:
		if p.human and d < 5.0:
			# Lunge toward the carrier instead of wasting the press on air.
			p.velocity = (owner_p.flat_pos() - p.flat_pos()).normalized() * 9.0
		return
	var facing: float = (owner_p.flat_pos() - p.flat_pos()).normalized().dot(p.forward())
	if _rng.randf() < chance * (0.6 + 0.4 * max(facing, 0.0)):
		var loser: Node = owner_p
		loser.stumble(0.6)
		# Clean strip: the tackler wins the ball at his own feet.
		ball.linear_velocity = Vector3.ZERO
		ball.global_position = Vector3(p.global_position.x, 0.11, p.global_position.z) + p.forward() * 0.6
		owner_p = p
		possession = p.team
		p.touch_cd = 0.0
		stats["tackles"][p.team] += 1
		Sailor.play_sound("kick")
		Sailor.emit("tackle.won", p)
	else:
		p.stumble(0.2)

func _slide_contact(p: Node) -> void:
	var b: Vector3 = bpos()
	if p.flat_pos().distance_to(b) < 1.5 and ball.global_position.y < 0.6:
		ball.linear_velocity = p.forward() * 7.0 + Vector3.UP * 1.0
		if owner_p and owner_p.team != p.team:
			owner_p.stumble(0.6)
			stats["tackles"][p.team] += 1
			Sailor.emit("tackle.won", p)
		owner_p = null
		p.slide_t = min(p.slide_t, 0.2)
		return
	for o in team(1 - p.team):
		if o.flat_pos().distance_to(p.flat_pos()) < 0.85 and not o.busy():
			# Only a clear challenge from behind is a foul; anything else is a fair block.
			var behind: bool = o.forward().dot((o.flat_pos() - p.flat_pos()).normalized()) > 0.6
			if behind:
				_foul(p, o)
			else:
				o.stumble(0.5)
				if owner_p == o:
					owner_p = null
			return

func _foul(by: Node, on: Node) -> void:
	by.slide_t = 0.0
	by.stumble(1.0)
	on.stumble(0.9)
	stats["fouls"][by.team] += 1
	Sailor.play_sound("whistle")
	Sailor.emit("foul", by)
	var at: Vector3 = on.flat_pos()
	var s: float = atk(on.team)
	var in_box: bool = abs(at.z) < 20.16 and s * at.x > hl - 16.5
	if by.velocity.length() > 6.0 or in_box:
		Sailor.emit("card.yellow", by)
		_flash("YELLOW CARD", 1.6)
	if in_box:
		Sailor.emit("penalty", on)
		_begin_restart("penalty", on.team, Vector3(s * (hl - 11.0), 0.0, 0.0), on)
	else:
		_begin_restart("free_kick", on.team, at, on)

# ---------------------------------------------------------------- dribble
func _dribble() -> void:
	var p: Node = owner_p
	if p == null or p.busy() or p.touch_cd > 0.0 or ball.global_position.y > 0.6:
		return
	ball.touched(p)
	var v: Vector3 = Vector3(p.velocity.x, 0.0, p.velocity.z)
	var fwd: Vector3 = p.forward()
	if v.length() < 0.6:
		# Shielding: standing still keeps the ball under the sole.
		var keep: Vector3 = p.flat_pos() + fwd * 0.55 - bpos()
		ball.linear_velocity = Vector3(keep.x * 4.0, ball.linear_velocity.y, keep.z * 4.0)
		return
	# Close control every few strides; a sprint knocks the ball further ahead into space.
	# Magnetic close control: the ball stays at the boots through turns; only sprinting pushes it ahead.
	var lead: float = 1.15 if p.sprinting else 0.6
	var push: Vector3 = p.flat_pos() + fwd * lead - bpos()
	ball.linear_velocity = Vector3(0.0, min(ball.linear_velocity.y, 0.5), 0.0) + v + push * (5.0 if p.sprinting else 8.0)
	p.touch_cd = 0.18 if p.sprinting else 0.06

# ---------------------------------------------------------------- AI
func _press_dist(p: Node) -> float:
	var o: Node = _nearest(team(1 - p.team), p.flat_pos())
	return o.flat_pos().distance_to(p.flat_pos()) if o else 99.0

func _ai_owner(p: Node) -> void:
	var g: Vector3 = _goal_of(p.team)
	var dist: float = p.flat_pos().distance_to(g)
	var pr: float = _press_dist(p)
	var think: bool = p.act_cd <= 0.0
	if think:
		p.act_cd = lerp(0.6, 0.28, difficulty)
		if dist < 27.0 and (pr > 1.2 or dist < 16.0) and abs(p.global_position.z) < 20.0:
			_shoot(p, (g - p.flat_pos()).normalized(), "swipe.down" if _rng.randf() < 0.35 else "")
			return
		if pr < 3.0 or _rng.randf() < 0.1:
			var best: Node = null
			var bs: float = -INF
			for m in team(p.team):
				if m == p or m.role == "gk" and pr > 2.0:
					continue
				var d: float = m.flat_pos().distance_to(p.flat_pos())
				if d < 5.0 or d > 38.0:
					continue
				var open: float = _lane_open(p.flat_pos(), m.flat_pos(), 1 - p.team)
				if open < 1.3:
					continue
				var prog: float = (m.global_position.x - p.global_position.x) * atk(p.team)
				if prog < -4.0 and pr > 2.2:
					continue
				var s: float = prog * 0.55 + min(open, 6.0) * 1.2 + min(_press_dist(m), 8.0) * 0.6 - d * 0.04
				if s > bs:
					bs = s
					best = m
			if best and (bs > 6.0 or pr < 2.2):
				var run_on: bool = best.role == "fwd" and _press_dist(best) > 4.0
				_pass(p, best, run_on, best.flat_pos() - p.flat_pos())
				return
	var dir: Vector3 = (g - p.flat_pos()).normalized()
	var o: Node = _nearest(team(1 - p.team), p.flat_pos())
	if o:
		var away: Vector3 = p.flat_pos() - o.flat_pos()
		var d2: float = away.length()
		if d2 < 6.0:
			dir += away.normalized() * (6.0 - d2) * 0.25
	if abs(p.global_position.z) > hw - 3.0:
		dir.z -= sign(p.global_position.z) * 0.8
	p.want = dir.normalized()
	p.sprinting = pr > 4.0

func _off_ball(p: Node) -> void:
	var s: float = atk(p.team)
	var b: Vector3 = bpos() + Vector3(ball.linear_velocity.x, 0.0, ball.linear_velocity.z) * 0.3
	var target: Vector3
	var attacking: bool = possession == p.team
	if p == receiver:
		target = b
		p.sprinting = true
	else:
		var mates: Array = []
		for m in team(p.team):
			if m != human and m.role != "gk":
				mates.append(m)
		var chaser: Node = _nearest(mates, b)
		var loose: bool = owner_p == null
		if (not attacking or loose) and p == chaser:
			target = b
			p.sprinting = true
			if owner_p and owner_p.team != p.team and p.flat_pos().distance_to(owner_p.flat_pos()) < 1.6:
				_tackle(p, 0.12 + 0.2 * (difficulty if p.team == 1 else 0.6))
		else:
			var shift: float = 9.0 if attacking else -4.0
			target = Vector3(s * p.anchor.x + b.x * 0.45 + s * shift, 0.0, p.anchor.y * 0.85 + b.z * 0.3)
			if attacking and p.role == "fwd" and owner_p and owner_p.team == p.team:
				# Forwards run in behind the last defender, staying onside.
				var line: float = s * _last_defender_x(1 - p.team)
				target.x = s * min(s * target.x + 8.0, line - 0.8)
			if not attacking and owner_p:
				var cover: Node = _nearest(mates, b, "", chaser)
				if p == cover:
					target = b.lerp(Vector3(-s * hl, 0.0, 0.0), 0.3)
			target.x = clamp(target.x, -hl + 2.0, hl - 2.0)
			target.z = clamp(target.z, -hw + 1.5, hw - 1.5)
			p.sprinting = p.flat_pos().distance_to(target) > 10.0
	var to: Vector3 = target - p.flat_pos()
	p.want = to.normalized() * clamp(to.length() / 2.0, 0.0, 1.0) if to.length() > 0.6 else Vector3.ZERO
	if p.want == Vector3.ZERO:
		p.face(b - p.flat_pos(), 0.1)

func _last_defender_x(t: int) -> float:
	var s: float = -atk(t)
	var xs: Array = []
	for o in team(t):
		xs.append(s * o.global_position.x)
	xs.sort()
	return s * float(xs[max(0, xs.size() - 2)]) if not xs.is_empty() else 0.0

func _keeper(k: Node, dt: float) -> void:
	var s: float = atk(k.team)
	var gc: Vector3 = Vector3(-s * hl, 0.0, 0.0)
	var b: Vector3 = bpos()
	var bv: Vector3 = ball.linear_velocity
	if k.hold > 0.0:
		k.hold -= dt
		k.want = Vector3.ZERO
		ball.place(k.flat_pos() + k.forward() * 0.45 + Vector3.UP * 1.1)
		if k.hold <= 0.0:
			var mate: Node = null
			var bs: float = -INF
			for m in team(k.team):
				if m == k:
					continue
				var open: float = _press_dist(m)
				var sc: float = open - m.flat_pos().distance_to(k.flat_pos()) * 0.08
				if sc > bs:
					bs = sc
					mate = m
			ball.place(k.flat_pos() + k.forward() * 0.6 + Vector3.UP * 0.4)
			k.touch_cd = 0.5
			_pass(k, mate, false, mate.flat_pos() - k.flat_pos() if mate else k.forward())
		return
	if k.dive_t > 0.0:
		_keeper_catch(k)
		return
	# Shot reading: project the ball onto the goal plane and dive if it is on target and reachable.
	if bv.x * -s > 6.0 and _shot_live:
		var t: float = (gc.x + s * 0.6 - ball.global_position.x) / bv.x
		if t > 0.0 and t < 1.6:
			var hz: float = ball.global_position.z + bv.z * t
			var hy: float = ball.global_position.y + bv.y * t - 4.9 * t * t
			if abs(hz) < 4.4 and hy < 2.8:
				if not _save_roll.has(k):
					var skill: float = difficulty if k.team == 1 else 0.6
					var chance: float = clamp(1.25 - bv.length() / 34.0 + 0.25 * skill - abs(hz - k.global_position.z) * 0.07, 0.15, 0.93)
					_save_roll[k] = _rng.randf() < chance
				var dz: float = hz - k.global_position.z
				var reach: float = dz if _save_roll[k] else dz * 0.55
				if abs(dz) > 1.1 and t < 0.75:
					k.dive(reach / max(t, 0.25) * 0.3)
				else:
					k.want = Vector3(0.0, 0.0, sign(dz)) * clamp(abs(dz), 0.0, 1.0)
					k.sprinting = true
				_keeper_catch(k)
				return
	_save_roll.erase(k)
	var in_box: bool = abs(b.z) < 20.0 and -s * b.x > hl - 16.5
	var foe: Node = _nearest(team(1 - k.team), b)
	var target: Vector3
	if in_box and owner_p == null and bv.length() < 9.0 and (foe == null or foe.flat_pos().distance_to(b) > k.flat_pos().distance_to(b) + 1.0):
		target = b
		k.sprinting = true
	else:
		var dirb: Vector3 = (b - gc).normalized()
		var dist: float = b.distance_to(gc)
		target = gc + dirb * clamp(dist * 0.1, 1.0, 5.5)
		k.sprinting = false
	var to: Vector3 = target - k.flat_pos()
	k.want = to.normalized() * clamp(to.length(), 0.0, 1.0) if to.length() > 0.25 else Vector3.ZERO
	k.face(b - k.flat_pos(), 0.2)
	_keeper_catch(k)

func _keeper_catch(k: Node) -> void:
	var s: float = atk(k.team)
	var d: float = ball.global_position.distance_to(k.global_position + Vector3.UP * 0.9)
	var in_box: bool = abs(ball.global_position.z) < 20.0 and -s * ball.global_position.x > hl - 16.5
	if not in_box or d > 1.25 or k.touch_cd > 0.0:
		return
	# An offside attacker interfering within playing distance of the keeper is active.
	for p in _offside:
		if p.flat_pos().distance_to(bpos()) < 1.2 and p.flat_pos().distance_to(k.flat_pos()) < 1.8:
			if _involvement(p):
				return
	if passer and is_instance_valid(passer) and passer.team == k.team:
		return
	var sp: float = ball.linear_velocity.length()
	var roll: bool = _save_roll.get(k, true)
	if not roll:
		return
	ball.touched(k)
	if _shot_live or clock - _shot_clock < 2.5:
		stats["saves"][k.team] += 1
		Sailor.emit("keeper.save", k)
		if Sailor.camera and Sailor.camera.has_method("shake"):
			Sailor.camera.shake(0.3)
	if sp > 24.0 and _rng.randf() < 0.5:
		# Too hot to hold: parry wide.
		ball.linear_velocity = Vector3(s * 6.0, 2.5, sign(ball.global_position.z + 0.01) * 9.0)
		k.touch_cd = 0.6
		_flash("WHAT A SAVE!", 1.2)
	else:
		k.hold = 1.1
		owner_p = null
		possession = k.team
		passer = null
		Sailor.emit("keeper.catch", k)
	_shot_live = false
	_save_roll.erase(k)

# ---------------------------------------------------------------- events, clock, HUD
func _on_event(ev: String) -> void:
	match ev:
		"ball.shot", "ball.chip":
			_shot_live = true
			_shot_clock = clock
			_save_roll.clear()
		"home.goal":
			var t: int = 0 if atk(0) > 0.0 else 1
			score[t] += 1
			_scored(t)
		"away.goal":
			var t: int = 0 if atk(0) < 0.0 else 1
			score[t] += 1
			_scored(t)
		"kickoff":
			_kickoff(1 - _last_scorer)
		"ball.out", "ball.goal_kick":
			owner_p = null
			_shot_live = false

var _last_scorer: int = 0
func _scored(t: int) -> void:
	_last_scorer = t
	Sailor.vars["home_score"] = score[0]
	Sailor.vars["away_score"] = score[1]
	_flash("GOAL!  %s %d - %d %s" % [home_name, score[0], score[1], away_name], 2.6)
	owner_p = null
	_shot_live = false

func _clock_tick() -> void:
	var full: float = max(minutes, 0.5) * 60.0
	if half == 1 and clock >= full * 0.5:
		half = 2
		Sailor.emit("halftime", self)
		_flash("HALF TIME", 2.0)
		_kickoff(1)
	elif clock >= full:
		Sailor.emit("fulltime", self)
		var txt: String = "FULL TIME  %s %d - %d %s" % [home_name, score[0], score[1], away_name]
		if score[0] > score[1]:
			Sailor.emit("match.win", self)
			Sailor._end("win", txt)
		elif score[0] < score[1]:
			Sailor.emit("match.lose", self)
			Sailor._end("lose", txt)
		else:
			Sailor.emit("match.draw", self)
			Sailor._end("draw", txt)
		if _lobby:
			_ready_ok = false
			Sailor.mode = "lobby"
			_lobby.finished(score)

func match_minute() -> int:
	return int(clock / (max(minutes, 0.5) * 60.0) * 90.0)

func _flash(text: String, t: float) -> void:
	if _info:
		_info.text = text
		_info.visible = true
	_flash_t = t

func _btn(text: String, action: String, at: Vector2, size: float) -> Button:
	var b: Button = load("res://sailor/touch_button.gd").new()
	b.text = text
	b.custom_minimum_size = Vector2(size, size)
	b.size = Vector2(size, size)
	b.set_meta("at", at)
	b.position = _ui.size + at
	var sb: StyleBoxFlat = StyleBoxFlat.new()
	sb.bg_color = Color(0.05, 0.07, 0.12, 0.55)
	sb.border_color = Color(1, 1, 1, 0.85)
	sb.set_border_width_all(3)
	sb.set_corner_radius_all(int(size * 0.5))
	b.add_theme_stylebox_override("normal", sb)
	b.add_theme_stylebox_override("hover", sb)
	b.add_theme_font_size_override("font_size", 15 if size < 100 else 19)
	b.add_theme_color_override("font_color", Color(1, 1, 1, 0.95))
	var pr: StyleBoxFlat = sb.duplicate()
	pr.bg_color = Color(1, 1, 1, 0.35)
	b.add_theme_stylebox_override("pressed", pr)
	if action != "":
		b.tapped.connect(func(): Sailor.press(action))
	_ui.add_child(b)
	return b

func _build_hud() -> void:
	for a in [["fc_a", KEY_J], ["fc_b", KEY_K], ["fc_c", KEY_L]]:
		if not InputMap.has_action(a[0]):
			InputMap.add_action(a[0])
			var e: InputEventKey = InputEventKey.new()
			e.physical_keycode = a[1]
			InputMap.action_add_event(a[0], e)
	_hud = CanvasLayer.new()
	_hud.name = "MatchHUD"
	_hud.layer = 5
	add_child(_hud)
	# Phone-first HUD: lay out in a 540-unit logical screen scaled to the real one, so pads stay thumb-sized.
	var vis: Vector2 = get_viewport().get_visible_rect().size
	var k: float = min(vis.x, vis.y) / 540.0
	_ui = Control.new()
	_ui.size = vis / k
	_ui.scale = Vector2(k, k)
	_ui.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_hud.add_child(_ui)
	_build_scoreboard()
	_info = Label.new()
	_info.position = Vector2(0, _ui.size.y * 0.32)
	_info.custom_minimum_size = Vector2(_ui.size.x, 80)
	_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_info.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_info.add_theme_font_size_override("font_size", 40)
	_info.add_theme_color_override("font_color", Color(1.0, 0.93, 0.35))
	_info.add_theme_color_override("font_outline_color", Color(0.05, 0.05, 0.1))
	_info.add_theme_constant_override("outline_size", 10)
	_info.visible = false
	_ui.add_child(_info)
	# Contextual pads: attacking set while we have the ball, defending set while we do not.
	# AAA mobile cluster: A big bottom-right, B to its left, C above; same letters swap meaning on defence.
	_atk = [_btn("A\nSHOOT", "shoot", Vector2(-150, -150), 124), _btn("B\nPASS", "pass", Vector2(-276, -122), 100), _btn("C\nTHROUGH", "through", Vector2(-136, -278), 100)]
	_sprint_btn = _btn("SPRINT", "", Vector2(-372, -96), 74)
	_atk.append(_sprint_btn)
	_def = [_btn("A\nSLIDE", "slide", Vector2(-150, -150), 124), _btn("B\nTACKLE", "tackle", Vector2(-276, -122), 100), _btn("C\nSWITCH", "switch", Vector2(-136, -278), 100)]
	_press_btn = _btn("PRESS", "", Vector2(-372, -96), 74)
	_def.append(_press_btn)
	get_viewport().size_changed.connect(_relayout)
	if human_team and not Sailor.has_joystick:
		_hud.add_child(load("res://sailor/joystick.gd").new())

# Phones rotate after the match starts (portrait -> landscape): re-fit the logical HUD and re-anchor pads.
func _relayout() -> void:
	if _ui == null:
		return
	var vis: Vector2 = get_viewport().get_visible_rect().size
	var k: float = min(vis.x, vis.y) / 540.0
	_ui.size = vis / k
	_ui.scale = Vector2(k, k)
	for b in _atk + _def:
		b.position = _ui.size + (b.get_meta("at") as Vector2)
	if _radar:
		_radar.position = Vector2(_ui.size.x - 132, 62)
	if _info:
		_info.position = Vector2(0, _ui.size.y * 0.32)
		_info.custom_minimum_size = Vector2(_ui.size.x, 80)

func _refresh_hud(dt: float) -> void:
	if _board == null:
		return
	_score_l.text = "%d - %d" % [score[0], score[1]]
	var mm: int = match_minute()
	_clock_l.text = "%02d:%02d" % [mm, int(fmod(clock * 90.0 / (max(minutes, 0.5) * 60.0), 1.0) * 60.0)]
	if _radar:
		_radar.queue_redraw()
	var attacking: bool = possession == 0
	for b in _atk:
		b.visible = human_team and attacking
	for b in _def:
		b.visible = human_team and not attacking
	if _flash_t > 0.0:
		_flash_t -= dt
		if _flash_t <= 0.0:
			_info.visible = false

# Referee snapshots positions at the kick, but flags only active involvement, not merely position.
func _involvement(p: Node) -> bool:
	if _indirect_team >= 0 and p != _indirect_kicker:
		_indirect_team = -1
	if not _offside.is_empty() and p.team != _offside_team:
		_offside.clear() # deliberate possession by an opponent starts a new phase.
	if p not in _offside:
		return false
	var at: Vector3 = p.flat_pos()
	_offside.clear()
	Sailor.emit("offside", p)
	Sailor.play_sound("whistle")
	_raise_flag(at)
	_begin_restart("indirect", 1 - p.team, at)
	return true

func _raise_flag(at: Vector3) -> void:
	if not _flag:
		_flag = MeshInstance3D.new()
		var mesh: BoxMesh = BoxMesh.new()
		mesh.size = Vector3(0.5, 0.4, 0.04)
		_flag.mesh = mesh
		var mat: StandardMaterial3D = StandardMaterial3D.new()
		mat.albedo_color = Color(1.0, 0.65, 0.05)
		mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		_flag.material_override = mat
		add_child(_flag)
	_flag.global_position = Vector3(at.x, 2.0, sign(at.z + 0.001) * (hw + 1.0))
	_flag.visible = true
	_flag_t = 3.0

func handle_boundary(q: Vector3) -> bool:
	if _restart_kind != "":
		return true
	if abs(q.x) > hl + ball.radius:
		var side: float = sign(q.x)
		if abs(q.z) + ball.radius < 3.66 and q.y + ball.radius < 2.44:
			if _indirect_team < 0:
				return false # football.gd emits the actual goal and net reaction.
			var defending: int = 1 if side == atk(0) else 0
			_begin_restart("goal_kick" if _indirect_team != defending else "corner", defending if _indirect_team != defending else 1 - defending, Vector3(side * (hl - 5.5), 0.0, 0.0) if _indirect_team != defending else Vector3(side * (hl - 0.25), 0.0, sign(q.z + 0.001) * (hw - 0.25)))
			return true
		var decision: Dictionary = Rules.restart_for(side, ball.last_team, atk(0))
		var corner: bool = decision.kind == "corner"
		var spot: Vector3 = Vector3(side * (hl - 0.25 if corner else hl - 5.5), 0.0, sign(q.z + 0.001) * (hw - 0.25) if corner else 0.0)
		_begin_restart(decision.kind, decision.team, spot)
		return true
	if abs(q.z) > hw + ball.radius:
		_begin_restart("throw_in", 1 - ball.last_team if ball.last_team >= 0 else 0, Vector3(clamp(q.x, -hl + 0.5, hl - 0.5), 0.0, sign(q.z) * (hw - 0.1)))
		return true
	return false

func _clear_restart() -> void:
	_restart_kind = ""
	_restart_team = -1
	_taker = null
	ball.freeze = false

func _begin_restart(kind: String, t: int, at: Vector3, preferred: Node = null) -> void:
	_restart_kind = kind
	_restart_team = t
	_restart_at = Vector3(clamp(at.x, -hl + 0.1, hl - 0.1), 0.0, clamp(at.z, -hw + 0.1, hw - 0.1))
	_restart_t = 1.2
	_offside.clear()
	_indirect_team = -1
	owner_p = null
	receiver = null
	passer = null
	_shot_live = false
	ball._dead = 0.0
	ball.freeze = true
	ball.place(_restart_at + Vector3.UP * ball.radius)
	_taker = keeper(t) if kind == "goal_kick" else (preferred if preferred else _nearest(team(t), at, "gk"))
	if not _taker:
		_clear_restart()
		return
	var s: float = atk(t)
	var aim: Vector3 = (_goal_of(t) - at).normalized()
	if kind == "corner":
		aim = (Vector3(s * (hl - 10.0), 0.0, 0.0) - at).normalized()
	elif kind == "throw_in":
		aim = Vector3(0.0, 0.0, -sign(at.z))
	_taker.global_position = at - aim * 0.65
	_taker.face(aim)
	possession = t
	for p in players:
		p.want = Vector3.ZERO
		p.velocity = Vector3.ZERO
		p.stun = 0.0
		p.slide_t = 0.0
		if p == _taker:
			continue
		if kind == "penalty" and p.role != "gk":
			p.global_position.x = s * min(s * p.global_position.x, s * at.x - 9.15)
		elif kind == "corner" and p.role != "gk":
			p.global_position = Vector3(s * (hl - 8.0 - (p.number % 4) * 3.0), 0.0, float(p.number % 5 - 2) * 3.5)
		if p.team != t and p.role != "gk":
			var sep: Vector3 = p.flat_pos() - at
			if sep.length() < 9.15:
				p.global_position = at + (sep.normalized() if sep.length() > 0.01 else aim) * 9.15
	# Three-man wall for direct free kicks inside shooting range; defenders face the ball.
	if kind == "free_kick" and at.distance_to(_goal_of(t)) < 35.0:
		var defenders: Array = team(1 - t).filter(func(p): return p.role != "gk")
		var tangent: Vector3 = Vector3(-aim.z, 0.0, aim.x)
		for i in min(3, defenders.size()):
			defenders[i].global_position = at + aim * 9.15 + tangent * (i - 1) * 0.7
			defenders[i].face(-aim)
	if t == 0:
		_set_human(_taker)
	Sailor.emit("ball." + kind, ball)
	_flash("OFFSIDE · INDIRECT FREE KICK" if kind == "indirect" else kind.replace("_", " ").to_upper(), 2.5)

func _set_play(dt: float) -> void:
	_restart_t -= dt
	for p in players:
		p.want = Vector3.ZERO
		p.velocity = Vector3.ZERO
	if _taker == null:
		_clear_restart()
		return
	var kind: String = _restart_kind
	var shoot: bool = false
	var pass_it: bool = false
	if _taker.human:
		var joy: Vector2 = (Sailor.joy + Input.get_vector("move_left", "move_right", "move_forward", "move_back")).limit_length(1.0)
		if joy.length() > 0.2:
			var cam: Camera3D = get_viewport().get_camera_3d()
			_taker.face(Vector3(joy.x, 0.0, joy.y).rotated(Vector3.UP, cam.global_rotation.y if cam else 0.0), 0.15)
		shoot = Sailor.consume("shoot") or Input.is_action_just_pressed("fc_a")
		pass_it = Sailor.consume("pass") or Sailor.consume("through") or Input.is_action_just_pressed("fc_b") or Input.is_action_just_pressed("fc_c")
	else:
		shoot = _restart_t < -0.8 and kind in ["free_kick", "penalty"] and _restart_at.distance_to(_goal_of(_restart_team)) < 32.0
		pass_it = _restart_t < -0.8 and not shoot
	if _restart_t > 0.0 or not (shoot or pass_it):
		return
	var p: Node = _taker
	if kind == "corner":
		var target: Vector3 = Vector3(atk(p.team) * (hl - 10.0), 0.0, 0.0)
		var dist: float = _restart_at.distance_to(target)
		_kick(p, target - _restart_at, sqrt(dist * 9.8 / 0.8), 14.0, 0.48, "ball.cross")
	elif kind == "throw_in":
		ball.place(_restart_at + Vector3.UP * 1.7)
		_kick(p, p.forward(), 11.0, 0.0, 0.3, "ball.throw")
	elif shoot and kind not in ["indirect", "goal_kick"]:
		_shoot(p, p.forward(), "swipe.down" if kind == "free_kick" else "")
	else:
		var mate: Node = _pass_target(p, p.forward())
		_pass(p, mate, false, p.forward())

# Broadcast scoreboard (club chips, score, clock) and a radar of all players, like a TV graphic.
func _chip(text: String, c: Color, w: float) -> Label:
	var l: Label = Label.new()
	l.text = text
	l.custom_minimum_size = Vector2(w, 38)
	l.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	l.add_theme_font_size_override("font_size", 19)
	var sb: StyleBoxFlat = StyleBoxFlat.new()
	sb.bg_color = c
	l.add_theme_stylebox_override("normal", sb)
	return l

func _build_scoreboard() -> void:
	var row: HBoxContainer = HBoxContainer.new()
	row.add_theme_constant_override("separation", 0)
	row.position = Vector2(12, 14)
	var home: Label = _chip(home_name, home_color.darkened(0.15), 62)
	var bar: ColorRect = ColorRect.new()
	bar.color = Color(1, 1, 1)
	bar.custom_minimum_size = Vector2(5, 38)
	row.add_child(bar)
	row.add_child(home)
	_score_l = _chip("0 - 0", Color(0.97, 0.97, 0.98), 74)
	_score_l.add_theme_color_override("font_color", Color(0.05, 0.06, 0.1))
	_score_l.add_theme_font_size_override("font_size", 22)
	row.add_child(_score_l)
	row.add_child(_chip(away_name, away_color.darkened(0.15), 62))
	_clock_l = _chip("00:00", Color(0.04, 0.05, 0.09, 0.92), 70)
	_clock_l.add_theme_color_override("font_color", Color(0.6, 1.0, 0.55))
	row.add_child(_clock_l)
	_board = Label.new()
	_board.visible = false
	_ui.add_child(_board)
	_ui.add_child(row)
	_radar = Control.new()
	_radar.custom_minimum_size = Vector2(120, 78)
	_radar.size = Vector2(120, 78)
	_radar.position = Vector2(_ui.size.x - 132, 62)
	_radar.draw.connect(_draw_radar)
	_ui.add_child(_radar)

func _draw_radar() -> void:
	var sz: Vector2 = _radar.size
	_radar.draw_rect(Rect2(Vector2.ZERO, sz), Color(0.03, 0.2, 0.08, 0.72))
	_radar.draw_rect(Rect2(Vector2.ZERO, sz), Color(1, 1, 1, 0.6), false, 2.0)
	_radar.draw_line(Vector2(sz.x * 0.5, 0), Vector2(sz.x * 0.5, sz.y), Color(1, 1, 1, 0.4), 1.0)
	for p in players:
		var q: Vector2 = Vector2((p.global_position.x / (hl * 2.0) + 0.5) * sz.x, (p.global_position.z / (hw * 2.0) + 0.5) * sz.y)
		_radar.draw_circle(q, 5.0 if p == human else 3.5, Color(1, 0.9, 0.1) if p == human else (home_color if p.team == 0 else away_color).lightened(0.25))
	if ball:
		_radar.draw_circle(Vector2((ball.global_position.x / (hl * 2.0) + 0.5) * sz.x, (ball.global_position.z / (hw * 2.0) + 0.5) * sz.y), 3.0, Color(1, 1, 1))

# Back to the front end after full time: clears teams and HUD so the next match starts fresh.
func reset_for_lobby() -> void:
	for p in players:
		p.queue_free()
	players.clear()
	owner_p = null
	human = null
	Sailor.player = null
	receiver = null
	passer = null
	score = [0, 0]
	clock = 0.0
	half = 1
	stats = {"passes": [0, 0], "shots": [0, 0], "tackles": [0, 0], "saves": [0, 0], "fouls": [0, 0]}
	_clear_restart()
	if _hud:
		_hud.queue_free()
		_hud = null
	_atk = []
	_def = []
	if Sailor.event_fired.is_connected(_on_event):
		Sailor.event_fired.disconnect(_on_event)
	if Sailor._banner:
		Sailor._banner.visible = false
	Sailor.mode = "play"
	ball.place(Vector3(0.0, 0.11, 0.0))
