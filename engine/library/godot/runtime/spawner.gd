extends Node3D
# Copies a prefab entity at this spot every few seconds (bounded so games never flood).

@export var prefab: String = ""
@export var every: float = 3.0
const LIMIT: int = 40
var t: float = 0.0
var made: int = 0

func _process(dt: float) -> void:
    if Sailor.mode != "play" or made >= LIMIT:
        return
    t += dt
    if t < every:
        return
    t = 0.0
    var src: Node = Sailor.find(prefab)
    if src is Node3D:
        var dup: Node3D = src.duplicate()
        get_parent().add_child(dup)
        dup.global_position = global_position
        made += 1
