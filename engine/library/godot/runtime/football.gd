extends RigidBody3D
# Engine-owned match ball: air drag, Magnus curl, rolling resistance, dribble touches, pass and shoot,
# woodwork clang, goal-line detection, net billow and restarts. Games react with rules on these events:
# goal, home.goal (into the east goal), away.goal (west), kickoff, ball.kick, ball.pass, ball.shot,
# ball.woodwork, ball.out, ball.goal_kick. Optional sounds by asset id: kick, clang, net, whistle, goal.

@export var radius: float = 0.11
@export var drag_k: float = 0.003
@export var magnus_k: float = 0.0011
@export var rolling: float = 0.045
@export var shot_power: float = 27.0
@export var pass_power: float = 14.0

const GOAL_W: float = 7.32
const GOAL_H: float = 2.44

var _cool: float = 0.0
var _touch: float = 0.0
var _dead: float = 0.0
var _restart: Vector3 = Vector3.ZERO
var _after: String = ""
var _clang: float = 0.0
var last_team: int = -1
var last_player: Node = null

func touched(p: Node) -> void:
	if p and p.is_in_group("footballer"):
		last_team = p.team
		last_player = p

func _ready() -> void:
	add_to_group("ball")
	contact_monitor = true
	max_contacts_reported = 6
	continuous_cd = true
	can_sleep = false
	angular_damp = 0.4
	body_entered.connect(_on_hit)

func _stadium() -> Node:
	return get_tree().get_first_node_in_group("stadium")

func _physics_process(dt: float) -> void:
	_cool = max(_cool - dt, 0.0)
	_touch = max(_touch - dt, 0.0)
	_clang = max(_clang - dt, 0.0)
	if _dead > 0.0:
		_dead -= dt
		if _dead <= 0.0:
			place(_restart)
			if _after != "":
				Sailor.emit(_after, self)
		return
	var v: Vector3 = linear_velocity
	var sp: float = v.length()
	if sp > 0.05:
		apply_central_force(-v * sp * drag_k)
		apply_central_force(angular_velocity.cross(v) * magnus_k)
	if global_position.y < radius + 0.04 and abs(v.y) < 0.6:
		var flat: Vector3 = Vector3(v.x, 0.0, v.z)
		if flat.length() > 0.05:
			apply_central_force(-flat.normalized() * rolling * mass * 9.8)
			var roll: Vector3 = Vector3(flat.z, 0.0, -flat.x) / radius
			angular_velocity = angular_velocity.lerp(roll + Vector3(0.0, angular_velocity.y * 0.97, 0.0), 0.15)
	_control()
	_lines()

func _control() -> void:
	if get_tree().get_first_node_in_group("match") != null:
		return # match.gd owns every touch in a full match.
	var p: Node3D = Sailor.player
	if p == null or not is_instance_valid(p) or Sailor.mode != "play":
		return
	var to: Vector3 = global_position - p.global_position
	to.y = 0.0
	if to.length() > 1.1 or global_position.y > 0.7:
		return
	var fwd: Vector3 = Vector3(sin(p.rotation.y), 0.0, cos(p.rotation.y))
	if Sailor.consume("shoot"):
		var st: Node = _stadium()
		var hl: float = float(st.pitch_length) * 0.5 if st else 52.5
		var side: float = 1.0 if fwd.x >= 0.0 else -1.0
		var aim: Vector3 = Vector3(side * hl, 0.0, clamp(p.global_position.z + fwd.z * 10.0, -3.1, 3.1)) - global_position
		# Joystick sideways while shooting bends the ball.
		kick_ball(aim, shot_power, -Sailor.joy.x * 32.0, 0.2, "ball.shot")
	elif Sailor.consume("pass"):
		kick_ball(fwd, pass_power, 0.0, 0.03, "ball.pass")
	elif _cool <= 0.0 and _touch <= 0.0:
		var cb: CharacterBody3D = p as CharacterBody3D
		var pv: Vector3 = cb.velocity if cb else Vector3.ZERO
		pv.y = 0.0
		if pv.length() > 0.5:
			# Dribble: a touch every few strides keeps the ball just ahead, never glued to the foot.
			var push: Vector3 = p.global_position + fwd * 0.85 - global_position
			push.y = 0.0
			linear_velocity = Vector3(0.0, linear_velocity.y, 0.0) + pv * 1.12 + push * 3.0
			_touch = 0.28

func kick_ball(dir: Vector3, power: float, curl: float = 0.0, lift: float = 0.0, ev: String = "ball.kick") -> void:
	var d: Vector3 = Vector3(dir.x, 0.0, dir.z).normalized()
	if d == Vector3.ZERO:
		d = Vector3.RIGHT
	linear_velocity = d * power + Vector3.UP * power * lift
	angular_velocity = Vector3.UP * curl + Vector3(d.z, 0.0, -d.x) * (power / radius) * 0.15
	_cool = 0.35
	Sailor.play_sound("kick")
	Sailor.emit(ev, self)
	if ev != "ball.kick":
		Sailor.emit("ball.kick", self)

func place(at: Vector3) -> void:
	linear_velocity = Vector3.ZERO
	angular_velocity = Vector3.ZERO
	PhysicsServer3D.body_set_state(get_rid(), PhysicsServer3D.BODY_STATE_TRANSFORM, Transform3D(Basis(), at))
	global_position = at

func _dead_ball(ev: String, at: Vector3, wait: float, after: String = "") -> void:
	_dead = wait
	_restart = at
	_after = after
	Sailor.emit(ev, self)

func _lines() -> void:
	var st: Node = _stadium()
	if st == null:
		if global_position.y < -10.0:
			place(Vector3(0.0, 1.0, 0.0))
		return
	var hl: float = float(st.pitch_length) * 0.5
	var hw: float = float(st.pitch_width) * 0.5
	var q: Vector3 = global_position
	var match_node: Node = get_tree().get_first_node_in_group("match")
	if match_node and (abs(q.x) > hl + radius or abs(q.z) > hw + radius):
		if match_node.handle_boundary(q):
			return
	if abs(q.x) > hl + radius:
		var side: float = sign(q.x)
		if abs(q.z) < GOAL_W * 0.5 and q.y < GOAL_H:
			if st.has_method("billow"):
				st.billow(side, q, linear_velocity.length() / 18.0)
			Sailor.play_sound("goal")
			if Sailor.camera and Sailor.camera.has_method("shake"):
				Sailor.camera.shake(0.6)
			_dead_ball("home.goal" if side > 0.0 else "away.goal", Vector3(0.0, radius, 0.0), 3.0, "kickoff")
			Sailor.emit("goal", self)
			var p: Node3D = Sailor.player
			if p and is_instance_valid(p):
				p.global_position = Vector3(-1.5, p.global_position.y, 0.0)
		else:
			_dead_ball("ball.goal_kick", Vector3(side * (hl - 5.5), radius, 0.0), 1.2)
	elif abs(q.z) > hw + radius:
		_dead_ball("ball.out", Vector3(clamp(q.x, -hl + 1.0, hl - 1.0), radius, sign(q.z) * (hw - 0.4)), 1.2)
	elif q.y < -5.0:
		place(Vector3(0.0, radius, 0.0))

func _on_hit(body: Node) -> void:
	if body.is_in_group("footballer"):
		touched(body)
	var speed: float = linear_velocity.length()
	if body.has_meta("woodwork") and speed > 3.0 and _clang <= 0.0:
		_clang = 0.3
		Sailor.play_sound("clang")
		if Sailor.camera and Sailor.camera.has_method("shake"):
			Sailor.camera.shake(0.25)
		Sailor.emit("ball.woodwork", self)
	elif body.has_meta("net") and speed > 2.0:
		var st: Node = _stadium()
		if st and st.has_method("billow"):
			st.billow(sign(global_position.x), global_position, speed / 14.0)
		Sailor.play_sound("net")
