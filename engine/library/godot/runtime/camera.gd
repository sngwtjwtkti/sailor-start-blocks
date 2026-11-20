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

func shake(amount: float) -> void:
    trauma = clamp(trauma + amount, 0.0, 1.0)

func _process(dt: float) -> void:
    var p: Node3D = Sailor.player
    if mode != "fixed" and p and is_instance_valid(p):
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
