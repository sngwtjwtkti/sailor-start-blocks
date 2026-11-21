extends Control
# Floating virtual joystick: touch anywhere on the left half, drag to move. Writes Sailor.joy.

var _touch: int = -1
var _origin: Vector2 = Vector2.ZERO
var _knob: Vector2 = Vector2.ZERO
const RADIUS: float = 70.0

func _ready() -> void:
    set_anchors_preset(Control.PRESET_FULL_RECT)
    get_viewport().size_changed.connect(queue_redraw)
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
        # Resting stick bottom-left, like AAA mobile pads, so players always see where to put a thumb.
        var vs: Vector2 = get_viewport_rect().size
        var r: float = min(vs.x, vs.y) * 0.13
        var c: Vector2 = Vector2(r * 1.6, vs.y - r * 1.6)
        draw_arc(c, r, 0.0, TAU, 48, Color(1, 1, 1, 0.35), 3.0)
        draw_circle(c, r * 0.45, Color(1, 1, 1, 0.22))
        for a in [0.0, PI * 0.5, PI, PI * 1.5]:
            var d: Vector2 = Vector2.RIGHT.rotated(a)
            draw_colored_polygon(PackedVector2Array([c + d * r * 0.82, c + d * r * 0.66 + d.orthogonal() * r * 0.09, c + d * r * 0.66 - d.orthogonal() * r * 0.09]), Color(1, 1, 1, 0.5))
        return
    draw_circle(_origin, RADIUS, Color(1, 1, 1, 0.18))
    draw_circle(_knob, 30.0, Color(1, 1, 1, 0.55))
