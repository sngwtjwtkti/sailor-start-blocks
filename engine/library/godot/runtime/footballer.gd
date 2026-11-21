extends CharacterBody3D
# Engine-owned footballer body, spawned by match.gd: run/sprint with momentum, dribble touches,
# sprint knock-ons, slide tackles, stumbles and goalkeeper dives, with a procedural running rig.
# match.gd makes every decision (human input or AI); this script only moves and animates the body.

var team: int = 0
var role: String = "mid"
var anchor: Vector2 = Vector2.ZERO
var number: int = 1
var human: bool = false
var speed: float = 6.8
var sprint_speed: float = 9.0
var want: Vector3 = Vector3.ZERO
var sprinting: bool = false
var stun: float = 0.0
var slide_t: float = 0.0
var dive_t: float = 0.0
var touch_cd: float = 0.0
var act_cd: float = 0.0
var hold: float = 0.0
var gravity: float = 20.0
var _phase: float = 0.0
var _rig: Node3D
var _legs: Array = []
var _arms: Array = []
var _ring: MeshInstance3D

func setup(t: int, r: String, a: Vector2, kit: Color, trim: Color, num: int) -> void:
	team = t
	role = r
	anchor = a
	number = num
	add_to_group("footballer")
	add_to_group("team%d" % t)
	var shape: CollisionShape3D = CollisionShape3D.new()
	var cap: CapsuleShape3D = CapsuleShape3D.new()
	cap.radius = 0.32
	cap.height = 1.8
	shape.shape = cap
	shape.position = Vector3(0, 0.9, 0)
	add_child(shape)
	_rig = Node3D.new()
	add_child(_rig)
	var shirt: Color = Color(0.95, 0.85, 0.15) if r == "gk" else kit
	var skin: Color = Color(0.86, 0.66, 0.5) if num % 3 != 0 else Color(0.45, 0.3, 0.2)
	_part(_rig, _capsule(0.2, 0.62), Vector3(0, 1.22, 0), shirt)
	_part(_rig, _sphere(0.13), Vector3(0, 1.68, 0), skin)
	_part(_rig, _capsule(0.19, 0.3), Vector3(0, 0.88, 0), trim.darkened(0.35) if r != "gk" else Color(0.1, 0.1, 0.12))
	for side in [-1.0, 1.0]:
		var hip: Node3D = Node3D.new()
		hip.position = Vector3(0.1 * side, 0.82, 0)
		_rig.add_child(hip)
		_part(hip, _capsule(0.075, 0.8), Vector3(0, -0.4, 0), skin)
		_part(hip, _capsule(0.085, 0.36), Vector3(0, -0.55, 0), trim)
		_part(hip, _box(Vector3(0.11, 0.07, 0.24)), Vector3(0, -0.79, 0.05), Color(0.08, 0.08, 0.1))
		_legs.append(hip)
		var sh: Node3D = Node3D.new()
		sh.position = Vector3(0.25 * side, 1.45, 0)
		_rig.add_child(sh)
		_part(sh, _capsule(0.065, 0.6), Vector3(0, -0.28, 0), skin)
		_part(sh, _capsule(0.075, 0.26), Vector3(0, -0.1, 0), shirt)
		_arms.append(sh)
	_ring = MeshInstance3D.new()
	var tor: TorusMesh = TorusMesh.new()
	tor.inner_radius = 0.42
	tor.outer_radius = 0.52
	_ring.mesh = tor
	_ring.position = Vector3(0, 0.03, 0)
	var rm: StandardMaterial3D = StandardMaterial3D.new()
	rm.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	rm.albedo_color = Color(1.0, 0.86, 0.1)
	_ring.material_override = rm
	_ring.visible = false
	add_child(_ring)

func _capsule(r: float, h: float) -> Mesh:
	var m: CapsuleMesh = CapsuleMesh.new()
	m.radius = r
	m.height = h
	m.radial_segments = 10
	m.rings = 3
	return m

func _sphere(r: float) -> Mesh:
	var m: SphereMesh = SphereMesh.new()
	m.radius = r
	m.height = r * 2.0
	m.radial_segments = 12
	m.rings = 6
	return m

func _box(s: Vector3) -> Mesh:
	var m: BoxMesh = BoxMesh.new()
	m.size = s
	return m

func _part(parent: Node3D, mesh: Mesh, at: Vector3, c: Color) -> void:
	var mi: MeshInstance3D = MeshInstance3D.new()
	mi.mesh = mesh
	mi.position = at
	var mat: StandardMaterial3D = StandardMaterial3D.new()
	mat.albedo_color = c
	mat.roughness = 0.7
	mat.rim_enabled = true
	mat.rim = 0.25
	mi.material_override = mat
	parent.add_child(mi)

func forward() -> Vector3:
	return Vector3(sin(rotation.y), 0.0, cos(rotation.y))

func flat_pos() -> Vector3:
	return Vector3(global_position.x, 0.0, global_position.z)

func busy() -> bool:
	return stun > 0.0 or slide_t > 0.0 or dive_t > 0.0

func set_human(on: bool) -> void:
	human = on
	if _ring:
		_ring.visible = on

func slide(dir: Vector3) -> void:
	slide_t = 0.65
	var d: Vector3 = Vector3(dir.x, 0.0, dir.z).normalized()
	if d != Vector3.ZERO:
		rotation.y = atan2(d.x, d.z)
	velocity = forward() * 11.0

func dive(dz: float) -> void:
	dive_t = 0.75
	velocity = Vector3(0.0, 2.2, clamp(dz * 4.0, -8.5, 8.5))

func stumble(t: float) -> void:
	stun = max(stun, t)

func face(dir: Vector3, k: float = 1.0) -> void:
	if dir.length() > 0.05:
		rotation.y = lerp_angle(rotation.y, atan2(dir.x, dir.z), k)

func _physics_process(dt: float) -> void:
	stun -= dt
	touch_cd -= dt
	act_cd -= dt
	var flat: Vector3 = Vector3(velocity.x, 0.0, velocity.z)
	if slide_t > 0.0 or dive_t > 0.0:
		slide_t -= dt
		dive_t -= dt
		flat = flat.move_toward(Vector3.ZERO, 14.0 * dt)
	elif stun > 0.0:
		flat = flat.move_toward(Vector3.ZERO, 18.0 * dt)
	else:
		var w: Vector3 = Vector3(want.x, 0.0, want.z).limit_length(1.0)
		var top: float = sprint_speed if sprinting else speed
		# Momentum: quick to accelerate, slower to turn at full sprint (weighty, not arcade-snappy).
		var accel: float = 16.0 if flat.length() < 3.0 else (9.0 if not sprinting else 6.5)
		flat = flat.move_toward(w * top, accel * top * dt * 0.35)
		if w.length() > 0.1:
			face(w, clamp((14.0 if not sprinting else 8.0) * dt, 0.0, 1.0))
	velocity.x = flat.x
	velocity.z = flat.z
	if is_on_floor() and velocity.y <= 0.0:
		velocity.y = -0.5
	else:
		velocity.y -= gravity * dt
	move_and_slide()
	_animate(dt)

func _animate(dt: float) -> void:
	if _rig == null:
		return
	var sp: float = Vector2(velocity.x, velocity.z).length()
	var k: float = clamp(sp / 7.0, 0.0, 1.3)
	_phase += dt * (5.0 + sp * 1.25)
	for i in _legs.size():
		var s: float = sin(_phase + PI * i)
		(_legs[i] as Node3D).rotation.x = s * 0.75 * k
		(_arms[i] as Node3D).rotation.x = -s * 0.6 * k
	var tilt: Vector3 = Vector3(0.12 * k if sprinting else 0.06 * k, 0.0, 0.0)
	if slide_t > 0.0:
		tilt = Vector3(-1.15, 0.0, 0.0)
		for l in _legs:
			(l as Node3D).rotation.x = -1.2
	elif dive_t > 0.0:
		tilt = Vector3(0.0, 0.0, -1.3 * sign(velocity.z + 0.001) * sign(cos(rotation.y) + 0.001))
		for a in _arms:
			(a as Node3D).rotation.x = -2.8
	elif stun > 0.0:
		tilt = Vector3(0.35, 0.0, 0.2)
	_rig.rotation = _rig.rotation.lerp(tilt, clamp(12.0 * dt, 0.0, 1.0))
	_rig.position.y = abs(sin(_phase)) * 0.05 * k
