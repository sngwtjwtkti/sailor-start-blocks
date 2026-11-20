extends CharacterBody3D
# Player controller for every GameProject controller mode; reads keys, Sailor.joy and HUD buttons.

@export var controller: String = "third-person"
@export var speed: float = 6.0
@export var jump: float = 7.0
@export var attack_damage: float = 0.0
@export var attack_range: float = 2.0

var gravity: float = 20.0
var anim: SailorAnim

func _ready() -> void:
    add_to_group("player")
    Sailor.player = self
    anim = SailorAnim.new(self)
    if controller == "first-person":
        Input.mouse_mode = Input.MOUSE_MODE_CAPTURED

func _unhandled_input(event: InputEvent) -> void:
    if controller == "first-person" and event is InputEventMouseMotion:
        rotate_y(-event.relative.x * 0.003)

func _physics_process(dt: float) -> void:
    var input: Vector2 = Vector2.ZERO
    if Sailor.mode == "play":
        input = (Input.get_vector("move_left", "move_right", "move_forward", "move_back") + Sailor.joy).limit_length(1.0)
    var dir: Vector3 = Vector3.ZERO
    match controller:
        "side":
            dir = Vector3(input.x, 0, 0)
        "first-person":
            dir = transform.basis * Vector3(input.x, 0, input.y)
        "vehicle":
            rotate_y(-input.x * 2.2 * dt * sign(-input.y + 0.001))
            dir = transform.basis * Vector3(0, 0, -input.y)
        _:
            var cam: Camera3D = get_viewport().get_camera_3d()
            var yaw: float = cam.global_rotation.y if cam else 0.0
            dir = Vector3(input.x, 0, input.y).rotated(Vector3.UP, yaw)
    velocity.x = dir.x * speed
    velocity.z = dir.z * speed
    if is_on_floor():
        if Sailor.mode == "play" and jump > 0.0 and (Input.is_action_just_pressed("jump") or Sailor.consume("jump")):
            velocity.y = jump
            Sailor.juice(self)
    else:
        velocity.y -= gravity * dt
    move_and_slide()
    for i in get_slide_collision_count():
        var c = get_slide_collision(i).get_collider()
        if c is RigidBody3D:
            c.apply_central_impulse((dir + Vector3.UP * 0.2) * float(c.get_meta("kick", 4.0)) * dt * 6.0)
    if dir.length() > 0.1 and controller != "first-person" and controller != "vehicle":
        rotation.y = lerp_angle(rotation.y, atan2(dir.x, dir.z), 12.0 * dt)
    if Sailor.mode == "play" and (Input.is_action_just_pressed("attack") or Sailor.consume("attack")):
        _attack()
    if global_position.y < -30.0:
        Sailor.emit("player.fall", self)
        global_position = Vector3(0, 2, 0)
        velocity = Vector3.ZERO
    anim.update(dt, Vector2(velocity.x, velocity.z).length(), speed, is_on_floor())

func _attack() -> void:
    anim.play("attack", 0.4)
    Sailor.emit("player.attack", self)
    if attack_damage <= 0.0:
        return
    for n in get_tree().get_nodes_in_group("enemy"):
        if n is Node3D and n.global_position.distance_to(global_position) <= attack_range:
            Sailor.damage(n, attack_damage)
