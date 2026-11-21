extends Node3D
# Engine-owned football stadium, built from compiled data: goals with real woodwork and billowing nets,
# tiered stands with an animated crowd, LED boards, corner flags and floodlight towers.
# Games never script this; rules react to the ball's events (see football.gd).

@export var pitch_length: float = 105.0
@export var pitch_width: float = 68.0
@export var home_color: Color = Color(0.85, 0.1, 0.15)
@export var away_color: Color = Color(0.1, 0.3, 0.85)
@export var accent: Color = Color(1.0, 0.8, 0.2)
@export var crowd: float = 0.85
@export var tiers: int = 2
@export var night: bool = true

const GOAL_W: float = 7.32
const GOAL_H: float = 2.44
const GOAL_D: float = 2.0
const POST_R: float = 0.06

var excitement: float = 0.0
var _crowd_mat: ShaderMaterial = null
var _led_mat: ShaderMaterial = null
var _nets: Dictionary = {}
var _net_age: Dictionary = {}
var _flags: Array = []
var _flash: float = 0.0
var _t: float = 0.0

func _ready() -> void:
	add_to_group("stadium")
	_goal(1.0)
	_goal(-1.0)
	_stands()
	_boards()
	_corner_flags()
	if night:
		_floodlights()
	Sailor.event_fired.connect(_on_event)

func _process(dt: float) -> void:
	_t += dt
	for side in _nets:
		_net_age[side] = float(_net_age[side]) + dt
		(_nets[side] as ShaderMaterial).set_shader_parameter("age", _net_age[side])
	# The crowd leans in when the ball nears either box.
	var base: float = 0.05
	var b: Node3D = get_tree().get_first_node_in_group("ball") as Node3D
	if b and abs(b.global_position.x) > pitch_length * 0.5 - 20.0:
		base = 0.3
	excitement = max(lerp(excitement, base, clamp(dt * 0.6, 0.0, 1.0)), base)
	_flash = max(_flash - dt * 0.35, 0.0)
	if _crowd_mat:
		_crowd_mat.set_shader_parameter("excite", excitement)
	if _led_mat:
		_led_mat.set_shader_parameter("flash", _flash)
	for f in _flags:
		(f as Node3D).rotation.y = sin(_t * 2.1 + (f as Node3D).position.x) * 0.35

func _on_event(ev: String) -> void:
	if ev == "goal":
		excitement = 1.0
		_flash = 1.0
	elif ev == "ball.woodwork":
		excitement = max(excitement, 0.7)

# Shake the net at a world point; side is +1 (east goal) or -1 (west goal).
func billow(side: float, at: Vector3, power: float = 1.0) -> void:
	var m: ShaderMaterial = _nets.get(side, null)
	if m == null:
		return
	m.set_shader_parameter("impact", at)
	m.set_shader_parameter("strength", clamp(power, 0.2, 1.6))
	_net_age[side] = 0.0

func _mat(c: Color, rough: float = 0.8, emit: float = 0.0) -> StandardMaterial3D:
	var m: StandardMaterial3D = StandardMaterial3D.new()
	m.albedo_color = c
	m.roughness = rough
	if emit > 0.0:
		m.emission_enabled = true
		m.emission = c
		m.emission_energy_multiplier = emit
	return m

func _mesh(parent: Node, mesh: Mesh, pos: Vector3, mat: Material, rot: Vector3 = Vector3.ZERO) -> MeshInstance3D:
	var mi: MeshInstance3D = MeshInstance3D.new()
	mi.mesh = mesh
	mi.position = pos
	mi.rotation = rot
	mi.material_override = mat
	parent.add_child(mi)
	return mi

func _solid(parent: Node, size: Vector3, pos: Vector3, meta: String) -> void:
	var body: StaticBody3D = StaticBody3D.new()
	body.position = pos
	body.set_meta(meta, true)
	var pm: PhysicsMaterial = PhysicsMaterial.new()
	pm.bounce = 0.55 if meta == "woodwork" else 0.0
	pm.absorbent = meta == "net"
	pm.friction = 1.0
	body.physics_material_override = pm
	var cs: CollisionShape3D = CollisionShape3D.new()
	var sh: BoxShape3D = BoxShape3D.new()
	sh.size = size
	cs.shape = sh
	body.add_child(cs)
	parent.add_child(body)

func _goal(side: float) -> void:
	var g: Node3D = Node3D.new()
	g.name = "GoalEast" if side > 0.0 else "GoalWest"
	g.position = Vector3(side * pitch_length * 0.5, 0.0, 0.0)
	add_child(g)
	var white: StandardMaterial3D = _mat(Color(0.97, 0.97, 0.97), 0.3)
	var post: CylinderMesh = CylinderMesh.new()
	post.top_radius = POST_R
	post.bottom_radius = POST_R
	post.height = GOAL_H + POST_R
	var bar: CylinderMesh = CylinderMesh.new()
	bar.top_radius = POST_R
	bar.bottom_radius = POST_R
	bar.height = GOAL_W + POST_R * 4.0
	for z in [-(GOAL_W * 0.5 + POST_R), GOAL_W * 0.5 + POST_R]:
		_mesh(g, post, Vector3(0, (GOAL_H + POST_R) * 0.5, z), white)
		_solid(g, Vector3(POST_R * 2.0, GOAL_H + POST_R, POST_R * 2.0), Vector3(0, (GOAL_H + POST_R) * 0.5, z), "woodwork")
	_mesh(g, bar, Vector3(0, GOAL_H + POST_R, 0), white, Vector3(PI * 0.5, 0, 0))
	_solid(g, Vector3(POST_R * 2.0, POST_R * 2.0, GOAL_W + POST_R * 4.0), Vector3(0, GOAL_H + POST_R, 0), "woodwork")
	# Support frame at the back.
	var grey: StandardMaterial3D = _mat(Color(0.75, 0.76, 0.78), 0.5)
	var rod: CylinderMesh = CylinderMesh.new()
	rod.top_radius = 0.025
	rod.bottom_radius = 0.025
	rod.height = GOAL_W
	_mesh(g, rod, Vector3(side * GOAL_D, 0.03, 0), grey, Vector3(PI * 0.5, 0, 0))
	# Nets: subdivided quads so the billow bends them.
	var m: ShaderMaterial = ShaderMaterial.new()
	m.shader = load("res://sailor/net.gdshader")
	m.set_shader_parameter("push_dir", Vector3(side, 0.0, 0.0))
	_nets[side] = m
	_net_age[side] = 99.0
	var back: QuadMesh = QuadMesh.new()
	back.size = Vector2(GOAL_W, GOAL_H)
	back.subdivide_width = 24
	back.subdivide_depth = 10
	_mesh(g, back, Vector3(side * GOAL_D, GOAL_H * 0.5, 0), m, Vector3(0, PI * 0.5, 0))
	var sidem: QuadMesh = QuadMesh.new()
	sidem.size = Vector2(GOAL_D, GOAL_H)
	sidem.subdivide_width = 8
	sidem.subdivide_depth = 10
	for z in [-GOAL_W * 0.5, GOAL_W * 0.5]:
		_mesh(g, sidem, Vector3(side * GOAL_D * 0.5, GOAL_H * 0.5, z), m)
	var top: QuadMesh = QuadMesh.new()
	top.size = Vector2(GOAL_D, GOAL_W)
	top.subdivide_width = 8
	top.subdivide_depth = 24
	_mesh(g, top, Vector3(side * GOAL_D * 0.5, GOAL_H, 0), m, Vector3(-PI * 0.5, 0, 0))
	_solid(g, Vector3(0.1, GOAL_H, GOAL_W), Vector3(side * (GOAL_D + 0.05), GOAL_H * 0.5, 0), "net")
	for z in [-(GOAL_W * 0.5 + 0.05), GOAL_W * 0.5 + 0.05]:
		_solid(g, Vector3(GOAL_D, GOAL_H, 0.1), Vector3(side * GOAL_D * 0.5, GOAL_H * 0.5, z), "net")
	_solid(g, Vector3(GOAL_D, 0.1, GOAL_W), Vector3(side * GOAL_D * 0.5, GOAL_H + 0.05, 0), "net")

# Four stands of stepped concrete, filled with fans in team colours (one MultiMesh, one draw call).
func _stands() -> void:
	var hl: float = pitch_length * 0.5
	var hw: float = pitch_width * 0.5
	var rows_per: int = 8
	var concrete: StandardMaterial3D = _mat(Color(0.32, 0.34, 0.38), 0.9)
	var seat_home: StandardMaterial3D = _mat(home_color.darkened(0.35), 0.7)
	var root: Node3D = Node3D.new()
	root.name = "Stands"
	add_child(root)
	var spots: Array = []
	var rng: RandomNumberGenerator = RandomNumberGenerator.new()
	rng.seed = 7
	var gap: float = 6.0
	for side in 4:
		var long: bool = side < 2
		var sgn: float = 1.0 if side % 2 == 0 else -1.0
		var d0: float = (hw if long else hl) + gap
		var span: float = (pitch_length if long else pitch_width) + gap * 2.0
		var row: int = 0
		for t in clamp(tiers, 1, 3):
			for r in rows_per:
				var d: float = d0 + row * 0.85 + t * 2.5
				var y: float = 0.5 + row * 0.5 + t * 2.0
				var run: float = span + row * 1.7
				var tread: BoxMesh = BoxMesh.new()
				tread.size = Vector3(run, y, 0.85) if long else Vector3(0.85, y, run)
				var pos: Vector3 = Vector3(0, y * 0.5, sgn * d) if long else Vector3(sgn * d, y * 0.5, 0)
				_mesh(root, tread, pos, seat_home if (row % 2 == 1) else concrete)
				var n: int = int(run / 0.95)
				for i in n:
					if rng.randf() > crowd:
						continue
					var u: float = -run * 0.5 + (i + 0.5) * (run / n)
					var at: Vector3 = Vector3(u, y + 0.42, sgn * d) if long else Vector3(sgn * d, y + 0.42, u)
					var roll: float = rng.randf()
					# The east end leans away, the rest home.
					var away_share: float = 0.75 if (not long and sgn < 0.0) else 0.18
					var c: Color = away_color if roll < away_share else (home_color if roll < 0.85 else Color.from_hsv(rng.randf(), 0.3, rng.randf_range(0.3, 0.95)))
					spots.append([at, c.lerp(Color.WHITE, rng.randf() * 0.15)])
				row += 1
			row += 1
		# Roof lip over the top tier.
		var roof: BoxMesh = BoxMesh.new()
		var rd: float = d0 + row * 0.85 + 4.0
		roof.size = Vector3(span + row * 1.7, 0.4, 9.0) if long else Vector3(9.0, 0.4, span + row * 1.7)
		_mesh(root, roof, Vector3(0, 0.5 + row * 0.5 + 10.0, sgn * rd) if long else Vector3(sgn * rd, 0.5 + row * 0.5 + 10.0, 0), _mat(Color(0.2, 0.21, 0.24), 0.6))
	var fan: BoxMesh = BoxMesh.new()
	fan.size = Vector3(0.5, 0.85, 0.4)
	var mm: MultiMesh = MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.mesh = fan
	mm.instance_count = spots.size()
	for i in spots.size():
		mm.set_instance_transform(i, Transform3D(Basis(), spots[i][0]))
		mm.set_instance_color(i, spots[i][1])
	var mmi: MultiMeshInstance3D = MultiMeshInstance3D.new()
	mmi.name = "Crowd"
	mmi.multimesh = mm
	_crowd_mat = ShaderMaterial.new()
	_crowd_mat.shader = load("res://sailor/crowd.gdshader")
	mmi.material_override = _crowd_mat
	mmi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(mmi)

func _boards() -> void:
	_led_mat = ShaderMaterial.new()
	_led_mat.shader = load("res://sailor/led.gdshader")
	_led_mat.set_shader_parameter("col_a", home_color)
	_led_mat.set_shader_parameter("col_b", away_color)
	_led_mat.set_shader_parameter("col_c", accent)
	var hl: float = pitch_length * 0.5
	var hw: float = pitch_width * 0.5
	var board: BoxMesh = BoxMesh.new()
	board.size = Vector3(pitch_length * 0.85, 0.9, 0.12)
	var end_board: BoxMesh = BoxMesh.new()
	end_board.size = Vector3(0.12, 0.9, pitch_width * 0.32)
	for s in [-1.0, 1.0]:
		_mesh(self, board, Vector3(0, 0.45, s * (hw + 3.2)), _led_mat)
		for z in [-1.0, 1.0]:
			_mesh(self, end_board, Vector3(s * (hl + 3.5), 0.45, z * (GOAL_W * 0.5 + 4.0 + pitch_width * 0.16)), _led_mat)

func _corner_flags() -> void:
	var pole: CylinderMesh = CylinderMesh.new()
	pole.top_radius = 0.02
	pole.bottom_radius = 0.02
	pole.height = 1.5
	var cloth: QuadMesh = QuadMesh.new()
	cloth.size = Vector2(0.4, 0.3)
	var yellow: StandardMaterial3D = _mat(accent, 0.6)
	yellow.cull_mode = BaseMaterial3D.CULL_DISABLED
	for x in [-1.0, 1.0]:
		for z in [-1.0, 1.0]:
			var f: Node3D = Node3D.new()
			f.position = Vector3(x * pitch_length * 0.5, 0, z * pitch_width * 0.5)
			add_child(f)
			_mesh(f, pole, Vector3(0, 0.75, 0), _mat(Color.WHITE, 0.4))
			var c: Node3D = Node3D.new()
			c.position = Vector3(0, 1.35, 0)
			f.add_child(c)
			_mesh(c, cloth, Vector3(0.2, 0, 0), yellow)
			_flags.append(c)

func _floodlights() -> void:
	var hl: float = pitch_length * 0.5
	var hw: float = pitch_width * 0.5
	var steel: StandardMaterial3D = _mat(Color(0.5, 0.52, 0.56), 0.5)
	var lamp: StandardMaterial3D = _mat(Color(1.0, 0.98, 0.9), 0.2, 6.0)
	var i: int = 0
	for x in [-1.0, 1.0]:
		for z in [-1.0, 1.0]:
			var base: Vector3 = Vector3(x * (hl + 14.0), 0, z * (hw + 20.0))
			var mast: CylinderMesh = CylinderMesh.new()
			mast.top_radius = 0.35
			mast.bottom_radius = 0.7
			mast.height = 36.0
			_mesh(self, mast, base + Vector3(0, 18.0, 0), steel)
			var head: BoxMesh = BoxMesh.new()
			head.size = Vector3(5.0, 3.0, 0.4)
			var h: MeshInstance3D = _mesh(self, head, base + Vector3(0, 36.5, 0), lamp)
			h.look_at_from_position(h.position, Vector3(x * hl * 0.2, 0, 0), Vector3.UP)
			var l: SpotLight3D = SpotLight3D.new()
			l.light_color = Color(1.0, 0.97, 0.9)
			l.light_energy = 2.4
			l.spot_range = 220.0
			l.spot_angle = 38.0
			l.spot_attenuation = 0.4
			l.shadow_enabled = i == 0
			l.shadow_bias = 0.12
			l.shadow_normal_bias = 2.5
			add_child(l)
			l.look_at_from_position(base + Vector3(0, 36.0, 0), Vector3(-x * hl * 0.15, 0, -z * hw * 0.2), Vector3.UP)
			i += 1
