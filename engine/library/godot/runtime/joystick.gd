extends Control
# Floating virtual joystick: touch anywhere on the left half, drag to move. Writes Sailor.joy.

var _touch: int = -1
var _origin: Vector2 = Vector2.ZERO
var _knob: Vector2 = Vector2.ZERO
const RADIUS: float = 70.0

func _ready() -> void:
    set_anchors_preset(Control.PRESET_FULL_RECT)
    mouse_filter = Control.MOUSE_FILTER_IGNORE

func _input(event: InputEvent) -> void:
    if event is InputEventScreenTouch:
        if event.pressed and _touch == -1 and event.position.x < get_viewport_rect().size.x * 0.5:
            _touch = event.index
            _origin = event.position
            _knob = event.position
        elif not event.pressed and event.index == _touch:
            _touch = -1
            Sailor.joy = Vector2.ZERO
        queue_redraw()
    elif event is InputEventScreenDrag and event.index == _touch:
        var d: Vector2 = (event.position - _origin).limit_length(RADIUS)
        _knob = _origin + d
        Sailor.joy = d / RADIUS
        queue_redraw()

func _draw() -> void:
    if _touch == -1:
        return
    draw_circle(_origin, RADIUS, Color(1, 1, 1, 0.18))
    draw_circle(_knob, 30.0, Color(1, 1, 1, 0.55))
