extends Node3D
# Root of every compiled scene: tells the Sailor runtime which scene's rules apply.

@export var scene_id: String = ""

func _ready() -> void:
    Sailor.enter(scene_id, self)
