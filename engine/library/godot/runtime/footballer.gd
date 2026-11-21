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
var kick_pose: float = 0.0
var _anim: AnimationPlayer
var _skeleton: Skeleton3D
var _last_clip: String = ""
var _chev: MeshInstance3D
var _name_l: Label3D
var _head: int = -1
const SURNAMES := ["SILVA", "MOREAU", "BECKER", "COSTA", "NOVAK", "ADEYEMI", "ROSSI", "LARSEN", "ORTEGA", "KOVAC", "MENDES", "HAAS", "DUARTE", "OKAFOR", "VARGA", "PETROV", "FERREIRA", "LINDQVIST", "REYES", "SATO", "MBEKI", "NUNEZ"]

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
	var model: Node3D = load("res://sailor/footballer-red.glb" if t == 0 else "res://sailor/footballer-blue.glb").instantiate()
	_rig.add_child(model)
	_prepare_materials(model, role == "gk")
	# glTF athletes already face +Z, the body's forward(); never flip them (that made them run backwards).
	var box: AABB = _model_box(model)
	var scale_k: float = 1.8 / max(box.size.y, 0.01)
	model.scale = Vector3.ONE * scale_k
	model.position.y = -box.position.y * scale_k
	_anim = _find_animation(model)
	_skeleton = _find_skeleton(model)
	# Athletic proportions: the CC0 athletes ship with toy-sized heads; shrink the head bone and
	# re-fit to 1.8 m so bodies read as real footballers (about 7.5 heads tall) from the TV camera.
	if _skeleton:
		_head = _skeleton.find_bone("Head")
		if _head < 0:
			_head = _skeleton.find_bone("mixamorig:Head")
		if _head >= 0:
			model.scale *= 1.18
			model.position.y = -box.position.y * scale_k * 1.18
	if _anim:
		for clip in _anim.get_animation_list():
			if clip.to_lower() in ["walk", "run"]:
				_anim.get_animation(clip).loop_mode = Animation.LOOP_LINEAR
	# Visible kit number and goalkeeper gloves, without replacing the textured athlete.
	var label: Label3D = Label3D.new()
	label.text = str(num)
	label.font_size = 48
	label.pixel_size = 0.004
	label.position = Vector3(0, 1.25, -0.23)
	label.rotation.y = PI
	_rig.add_child(label)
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
	# Controlled-player marker like AAA mobile football: floating green chevron and surname above the head.
	_chev = MeshInstance3D.new()
	var cone: CylinderMesh = CylinderMesh.new()
	cone.top_radius = 0.3
	cone.bottom_radius = 0.0
	cone.height = 0.42
	cone.radial_segments = 3
	_chev.mesh = cone
	_chev.position = Vector3(0, 2.45, 0)
	var cm: StandardMaterial3D = StandardMaterial3D.new()
	cm.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	cm.albedo_color = Color(0.25, 1.0, 0.45)
	cm.no_depth_test = true
	_chev.material_override = cm
	_chev.visible = false
	add_child(_chev)
	_name_l = Label3D.new()
	_name_l.text = SURNAMES[(num * 7 + t * 5) % SURNAMES.size()]
	_name_l.billboard = BaseMaterial3D.BILLBOARD_ENABLED
	_name_l.no_depth_test = true
	_name_l.fixed_size = true
	_name_l.pixel_size = 0.0012
	_name_l.font_size = 20
	_name_l.outline_size = 10
	_name_l.position = Vector3(0, 2.95, 0)
	_name_l.visible = false
	add_child(_name_l)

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
	if _chev:
		_chev.visible = on
		_name_l.visible = on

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
		# Arcade-tight response: near-instant starts, stops and cuts, slightly heavier only at full sprint.
		var cut: bool = flat.length() > 1.0 and w.length() > 0.1 and w.normalized().dot(flat.normalized()) < 0.4
		var accel: float = 70.0 if (cut or w.length() < 0.1) else (42.0 if not sprinting else 30.0)
		flat = flat.move_toward(w * top, accel * dt)
		if w.length() > 0.1:
			face(w, clamp((24.0 if not sprinting else 16.0) * dt, 0.0, 1.0))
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
	kick_pose = max(0.0, kick_pose - dt)
	if _anim:
		var clip: String = "Run" if sp > 4.0 else "Walk"
		if sp > 0.3 and not busy() and kick_pose <= 0.0:
			if _last_clip != clip:
				_anim.play(clip, 0.18)
				_last_clip = clip
			_anim.speed_scale = clamp(sp / (7.0 if clip == "Run" else 2.5), 0.65, 1.4)
		else:
			_anim.pause()
			_last_clip = ""
	if _skeleton and kick_pose > 0.0:
		var leg: int = _skeleton.find_bone("RightUpLeg")
		if leg >= 0:
			_skeleton.set_bone_pose_rotation(leg, _skeleton.get_bone_rest(leg).basis.get_rotation_quaternion() * Quaternion(Vector3.RIGHT, -sin(kick_pose / 0.35 * PI) * 1.2))
	var k: float = clamp(sp / 7.0, 0.0, 1.3)
	_phase += dt * (5.0 + sp * 1.25)
	for i in _legs.size():
		var s: float = sin(_phase + PI * i)
		(_legs[i] as Node3D).rotation.x = s * 0.75 * k
		(_arms[i] as Node3D).rotation.x = -s * 0.6 * k
	var tilt: Vector3 = Vector3(0.12 * k if sprinting else 0.06 * k, 0.0, 0.0)
	var drop: float = 0.0
	if slide_t > 0.0:
		# Real slide: hips drop to the turf, torso leans back, leading leg sweeps forward along the ground.
		tilt = Vector3(-0.55, 0.0, 0.0)
		drop = -0.55
		if _skeleton:
			for bn in ["RightUpLeg", "mixamorig:RightUpLeg"]:
				var li: int = _skeleton.find_bone(bn)
				if li >= 0:
					_skeleton.set_bone_pose_rotation(li, _skeleton.get_bone_rest(li).basis.get_rotation_quaternion() * Quaternion(Vector3.RIGHT, -1.35))
			for bn in ["LeftLeg", "mixamorig:LeftLeg"]:
				var ki: int = _skeleton.find_bone(bn)
				if ki >= 0:
					_skeleton.set_bone_pose_rotation(ki, _skeleton.get_bone_rest(ki).basis.get_rotation_quaternion() * Quaternion(Vector3.RIGHT, 1.4))
	elif dive_t > 0.0:
		tilt = Vector3(0.0, 0.0, -1.3 * sign(velocity.z + 0.001) * sign(cos(rotation.y) + 0.001))
		for a in _arms:
			(a as Node3D).rotation.x = -2.8
	elif stun > 0.0:
		tilt = Vector3(0.35, 0.0, 0.2)
	_rig.rotation = _rig.rotation.lerp(tilt, clamp(12.0 * dt, 0.0, 1.0))
	_rig.position.y = lerp(_rig.position.y, drop + abs(sin(_phase)) * 0.05 * k, clamp(14.0 * dt, 0.0, 1.0))
	if _skeleton and _head >= 0:
		_skeleton.set_bone_pose_scale(_head, Vector3.ONE * 0.68)
	if _chev and _chev.visible:
		_chev.rotation.y += dt * 2.5
		_chev.position.y = 2.45 + sin(_phase * 0.5) * 0.06

func _find_animation(n: Node) -> AnimationPlayer:
	if n is AnimationPlayer:
		return n
	for child in n.get_children():
		var found: AnimationPlayer = _find_animation(child)
		if found:
			return found
	return null

func _find_skeleton(n: Node) -> Skeleton3D:
	if n is Skeleton3D:
		return n
	for child in n.get_children():
		var found: Skeleton3D = _find_skeleton(child)
		if found:
			return found
	return null

func _model_box(n: Node3D) -> AABB:
	var result: AABB = AABB()
	if n is MeshInstance3D:
		result = n.get_aabb()
	for child in n.get_children():
		if child is Node3D:
			var b: AABB = _model_box(child)
			if b.size != Vector3.ZERO:
				result = result.merge(b) if result.size != Vector3.ZERO else b
	return result

func _prepare_materials(n: Node, goalkeeper: bool) -> void:
	if n is MeshInstance3D:
		for i in n.mesh.get_surface_count():
			var source: Material = n.get_active_material(i)
			if source is StandardMaterial3D:
				var mat: StandardMaterial3D = source.duplicate()
				var image: Image = Image.new()
				var texture_bytes: PackedByteArray = FileAccess.get_file_as_bytes("res://sailor/footballer-red.kit" if team == 0 else "res://sailor/footballer-blue.kit")
				if image.load_png_from_buffer(texture_bytes) == OK:
					mat.albedo_texture = ImageTexture.create_from_image(image)
				mat.metallic = 0.0
				mat.roughness = 0.85
				mat.emission_enabled = false
				mat.albedo_color = Color(0.8, 1.0, 0.5) if goalkeeper else Color.WHITE
				n.set_surface_override_material(i, mat)
	for child in n.get_children():
		_prepare_materials(child, goalkeeper)
