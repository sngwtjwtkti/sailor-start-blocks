extends Area3D
# Collectible: spins and bobs, adds to a Sailor variable and fires "<id>.collect" when the player touches it.

@export var item: String = "coin"
@export var amount: float = 1.0
var base_y: float
var t: float = 0.0
var taken: bool = false

func _ready() -> void:
    base_y = position.y
    t = float(abs(hash(name)) % 100) / 10.0
    body_entered.connect(_on_body)

func _process(dt: float) -> void:
    t += dt
    rotate_y(2.0 * dt)
    position.y = base_y + sin(t * 3.0) * 0.12

func _on_body(body: Node) -> void:
    if taken or not body.is_in_group("player"):
        return
    taken = true
    set_deferred("monitoring", false)
    Sailor.collect(self, item, amount)
    var tw: Tween = create_tween()
    tw.tween_property(self, "scale", Vector3.ONE * 1.4, 0.08)
    tw.tween_property(self, "scale", Vector3.ZERO, 0.15)
    tw.tween_callback(queue_free)
