extends Control
# Touch gestures for every Godot game: tap, swipes, one-finger camera drag and two-finger pinch zoom.
# Fires rule events "tap", "swipe.left|right|up|down" and sets them as one-shot actions (Sailor.consume).
# Touches on the joystick half or on HUD buttons are left alone.

const TAP_TIME: float = 0.25
const TAP_MOVE: float = 18.0
const SWIPE_MIN: float = 70.0
const SWIPE_TIME: float = 0.4

var _start: Dictionary = {}
var _pos: Dictionary = {}
var _pinch: float = 0.0

func _ready() -> void:
    set_anchors_preset(Control.PRESET_FULL_RECT)
    mouse_filter = Control.MOUSE_FILTER_IGNORE

func _on_ui(p: Vector2) -> bool:
    for n in get_tree().get_nodes_in_group("sailor_touch_ui"):
        if n is Control and n.is_visible_in_tree() and n.get_global_rect().grow(6.0).has_point(p):
            return true
    return false

func _input(event: InputEvent) -> void:
    if event is InputEventScreenTouch:
        if event.pressed:
            if _on_ui(event.position):
                return
            if Sailor.has_joystick and event.position.x < get_viewport_rect().size.x * 0.5:
                return
            _start[event.index] = [event.position, Time.get_ticks_msec() / 1000.0]
            _pos[event.index] = event.position
            _pinch = 0.0
        elif _start.has(event.index):
            var s: Array = _start[event.index]
            _start.erase(event.index)
            _pos.erase(event.index)
            if _pos.size() > 0:
                return
            var d: Vector2 = event.position - s[0]
            var dt: float = Time.get_ticks_msec() / 1000.0 - s[1]
            if dt <= TAP_TIME and d.length() <= TAP_MOVE:
                Sailor.gesture("tap")
            elif dt <= SWIPE_TIME and d.length() >= SWIPE_MIN:
                if abs(d.x) > abs(d.y):
                    Sailor.gesture("swipe.right" if d.x > 0 else "swipe.left")
                else:
                    Sailor.gesture("swipe.down" if d.y > 0 else "swipe.up")
    elif event is InputEventScreenDrag and _pos.has(event.index):
        _pos[event.index] = event.position
        if _pos.size() >= 2:
            var k: Array = _pos.keys()
            var dist: float = (_pos[k[0]] as Vector2).distance_to(_pos[k[1]])
            if _pinch > 0.0 and Sailor.camera and Sailor.camera.has_method("zoom"):
                Sailor.camera.zoom(_pinch / max(dist, 1.0))
            _pinch = dist
        else:
            Sailor.look(event.relative)
