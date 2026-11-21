extends Camera3D
# Follow / orbit / fixed / isometric camera with smoothing and trauma shake.

@export var mode: String = "follow"
@export var distance: float = 9.0

var trauma: float = 0.0
var spin: float = 0.0
var user_yaw: float = 0.0
var zoom_k: float = 1.0

# Touch camera control from gestures.gd: drag orbits follow cameras, pinch zooms (clamped).
func orbit(d: float) -> void:
    if mode == "follow" or mode == "orbit":
        user_yaw += d

func zoom(f: float) -> void:
    if mode != "fixed":
        zoom_k = clamp(zoom_k * f, 0.5, 1.8)

func _ready() -> void:
    Sailor.camera = self
    make_current()
    if mode == "isometric":
        fov = 35.0
    elif mode == "broadcast":
        fov = 52.0

func shake(amount: float) -> void:
    trauma = clamp(trauma + amount, 0.0, 1.0)

func _process(dt: float) -> void:
    var p: Node3D = Sailor.player if is_instance_valid(Sailor.player) else null
    if mode == "broadcast":
        _broadcast(dt, p)
    elif mode != "fixed" and p and is_instance_valid(p):
        var offset: Vector3 = Vector3(0, distance * 0.6, distance)
        if mode == "isometric":
            offset = Vector3(distance, distance * 1.1, distance) * 0.9
        elif mode == "orbit":
            spin += dt * 0.25
            offset = Vector3(sin(spin) * distance, distance * 0.5, cos(spin) * distance)
        offset = offset.rotated(Vector3.UP, user_yaw) * zoom_k
        var aim: Vector3 = p.global_position + Vector3.UP
        global_position = global_position.lerp(aim + offset, clamp(6.0 * dt, 0.0, 1.0))
        if global_position.distance_to(aim) > 0.01:
            look_at(aim, Vector3.UP)
    trauma = max(trauma - dt * 1.5, 0.0)
    var k: float = trauma * trauma
    h_offset = randf_range(-1.0, 1.0) * 0.4 * k
    v_offset = randf_range(-1.0, 1.0) * 0.4 * k

# Broadcast "tele" camera for portrait phones: low behind the home attack, looking up the pitch,
# so depth reads vertically on screen; leads the ball and pulls closer near the box.
var _look: Vector3 = Vector3.ZERO
func _broadcast(dt: float, p: Node3D) -> void:
    var vs: Vector2 = get_viewport().get_visible_rect().size
    if vs.x > vs.y * 1.15:
        _sideline(dt, p)
        return
    var b: Node3D = get_tree().get_first_node_in_group("ball") as Node3D
    var t: Vector3 = b.global_position if b else (p.global_position if p and is_instance_valid(p) else Vector3.ZERO)
    var hl: float = 52.5
    var st: Node = get_tree().get_first_node_in_group("stadium")
    if st:
        hl = float(st.pitch_length) * 0.5
    var dir: float = 1.0
    var m: Node = get_tree().get_first_node_in_group("match")
    if m and m.has_method("atk"):
        dir = m.atk(0)
    if p and is_instance_valid(p):
        t = t.lerp(p.global_position, 0.35)
    var near_box: float = clamp((dir * t.x - (hl - 30.0)) / 20.0, 0.0, 1.0)
    var back: float = (16.0 - 4.0 * near_box) * zoom_k
    var high: float = (10.5 - 2.5 * near_box) * zoom_k
    var cx: float = t.x - dir * back
    var limit: float = hl - 3.0
    if dir * cx < -limit:
        # Near our own goal: stay inside the pitch and rise, never drop into the stands or the net.
        high += (-limit - dir * cx) * 0.6
        cx = -dir * limit
    var want: Vector3 = Vector3(cx, high, t.z * 0.75)
    global_position = global_position.lerp(want, clamp(3.2 * dt, 0.0, 1.0))
    _look = _look.lerp(Vector3(t.x + dir * 7.0, 0.0, t.z), clamp(4.5 * dt, 0.0, 1.0))
    look_at(_look, Vector3.UP)

# Landscape TV camera (the AAA mobile view): high on the near touchline, tracking play left/right,
# so the pitch runs across the screen and joystick right = attack right.
func _sideline(dt: float, p: Node3D) -> void:
    var b: Node3D = get_tree().get_first_node_in_group("ball") as Node3D
    var t: Vector3 = b.global_position if b else Vector3.ZERO
    if p and is_instance_valid(p):
        t = t.lerp(p.global_position, 0.25)
    var hl: float = 52.5
    var hw: float = 34.0
    var st: Node = get_tree().get_first_node_in_group("stadium")
    if st:
        hl = float(st.pitch_length) * 0.5
        hw = float(st.pitch_width) * 0.5
    fov = lerp(fov, 36.0, clamp(3.0 * dt, 0.0, 1.0))
    var cx: float = clamp(t.x, -hl + 9.0, hl - 9.0)
    var depth: float = (hw * 0.45 + 12.0) * zoom_k
    var high: float = 12.5 * zoom_k
    var want: Vector3 = Vector3(cx, high, clamp(t.z * 0.35, -hw * 0.2, hw * 0.2) + depth)
    global_position = global_position.lerp(want, clamp(2.8 * dt, 0.0, 1.0))
    _look = _look.lerp(Vector3(cx, 0.0, t.z * 0.8 + 1.5), clamp(4.0 * dt, 0.0, 1.0))
    look_at(_look, Vector3.UP)
