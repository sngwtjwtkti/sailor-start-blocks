extends Area3D
# Zone that fires a Sailor event when the player (or a ball) enters it.

@export var event: String = ""
@export var by: String = "player"

func _ready() -> void:
    body_entered.connect(_on_body)

func _on_body(body: Node) -> void:
    if body.is_in_group(by if by != "" else "player"):
        Sailor.emit(event, body)
