class_name SailorAnim
extends RefCounted
# Finds an imported model's AnimationPlayer and cross-fades idle / walk / run / jump / attack from movement.

var player: AnimationPlayer = null
var clips: Dictionary = {}
var current: String = ""
var _locked: float = 0.0

func _init(owner: Node) -> void:
    player = _find(owner)
    if player == null:
        return
    for n in player.get_animation_list():
        var l: String = String(n).to_lower()
        for key in ["idle", "walk", "run", "jump", "attack", "hit", "death"]:
            if not clips.has(key) and l.contains(key):
                clips[key] = n
    for key in ["idle", "walk", "run"]:
        if clips.has(key):
            player.get_animation(clips[key]).loop_mode = Animation.LOOP_LINEAR
    if not clips.has("run") and clips.has("walk"):
        clips["run"] = clips["walk"]
    if not clips.has("walk") and clips.has("run"):
        clips["walk"] = clips["run"]

func _find(n: Node) -> AnimationPlayer:
    for c in n.get_children():
        if c is AnimationPlayer:
            return c
        var r: AnimationPlayer = _find(c)
        if r:
            return r
    return null

func play(key: String, lock: float = 0.0) -> void:
    if player == null or not clips.has(key):
        return
    if current == key and lock == 0.0:
        return
    current = key
    _locked = lock
    player.play(clips[key], 0.2)

func update(dt: float, hspeed: float, top: float, on_floor: bool) -> void:
    if _locked > 0.0:
        _locked -= dt
        return
    if not on_floor:
        play("jump")
    elif hspeed > top * 0.6:
        play("run")
    elif hspeed > 0.15:
        play("walk")
    else:
        play("idle")
