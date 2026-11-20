extends Button
# HUD action button that works with several fingers at once (joystick + jump + attack).
# Touches are handled directly; the mouse path stays for desktop.

signal tapped

var _touch: int = -1

func _ready() -> void:
    add_to_group("sailor_touch_ui")
    focus_mode = Control.FOCUS_NONE
    pressed.connect(func(): tapped.emit())

func _input(event: InputEvent) -> void:
    if not is_visible_in_tree():
        return
    if event is InputEventScreenTouch:
        if event.pressed and _touch == -1 and get_global_rect().has_point(event.position):
            _touch = event.index
            button_pressed = true
            modulate = Color(0.85, 0.85, 0.85)
            tapped.emit()
            Sailor.buzz(10)
            get_viewport().set_input_as_handled()
        elif not event.pressed and event.index == _touch:
            _touch = -1
            button_pressed = false
            modulate = Color(1, 1, 1)
