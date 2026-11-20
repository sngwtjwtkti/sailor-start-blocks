extends CharacterBody3D
# NPC behaviours: idle, patrol, chase, flee, talk. Contact attacks damage the player on a cooldown.

@export var behaviour: String = "idle"
@export var speed: float = 2.5
@export var attack_damage: float = 0.0
@export var attack_range: float = 1.4

var gravity: float = 20.0
var home: Vector3
var t: float = 0.0
var cooldown: float = 0.0
var talking: bool = false
var anim: SailorAnim

func _ready() -> void:
    home = global_position
    t = float(abs(hash(name)) % 628) / 100.0
    if attack_damage > 0.0 or has_meta("max_health"):
        add_to_group("enemy")
    anim = SailorAnim.new(self)

func _physics_process(dt: float) -> void:
    t += dt
    cooldown -= dt
    var target: Vector3 = home
    var p: Node3D = Sailor.player
    var near: float = 999.0
    if p and is_instance_valid(p):
        near = p.global_position.distance_to(global_position)
    var dir: Vector3 = Vector3.ZERO
    if Sailor.mode == "play":
        match behaviour:
            "patrol":
                target = home + Vector3(cos(t * 0.5), 0, sin(t * 0.5)) * 4.0
                dir = target - global_position
            "chase":
                if p and near < 14.0:
                    dir = p.global_position - global_position
            "flee":
                if p and near < 7.0:
                    dir = global_position - p.global_position
            "talk":
                if near < 2.5 and not talking:
                    talking = true
                    Sailor.emit(name + ".talk", self)
                elif near > 3.5:
                    talking = false
    dir.y = 0
    if dir.length() > 0.2:
        dir = dir.normalized()
        rotation.y = lerp_angle(rotation.y, atan2(dir.x, dir.z), 8.0 * dt)
    else:
        dir = Vector3.ZERO
    velocity.x = dir.x * speed
    velocity.z = dir.z * speed
    if not is_on_floor():
        velocity.y -= gravity * dt
    move_and_slide()
    if attack_damage > 0.0 and p and near <= attack_range and cooldown <= 0.0 and Sailor.mode == "play":
        cooldown = 1.0
        anim.play("attack", 0.4)
        Sailor.damage(p, attack_damage)
        Sailor.emit(name + ".attack", self)
    anim.update(dt, Vector2(velocity.x, velocity.z).length(), speed, is_on_floor())
