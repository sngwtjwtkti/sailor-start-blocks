extends RigidBody3D
# Physics ball the player can kick; triggers with by="ball" detect it.

func _ready() -> void:
    add_to_group("ball")
    contact_monitor = true
    max_contacts_reported = 4
