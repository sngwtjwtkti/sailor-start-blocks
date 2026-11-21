extends Node
# Sailor runtime (autoload "Sailor"). Engine-owned: runs GameProject rules, HUD, input and platform calls.
# Compiled games only supply data (res://data/project.json) and scenes; they never rewrite this file.

signal event_fired(name: String)

var data: Dictionary = {}
var vars: Dictionary = {}
var scene_id: String = ""
var mode: String = "play"
var joy: Vector2 = Vector2.ZERO
var player: Node3D = null
var camera: Node = null
var root: Node = null
var elapsed: float = 0.0
var _hud: CanvasLayer = null
var _binds: Array = []
var _timers: Array = []
var _banner: Label = null
var _pressed: Dictionary = {}
var _sounds: Dictionary = {}
var has_joystick: bool = false
var _pause_depth: int = 0
var _shop_ready: bool = false
var _shop_btn: Button = null
var _uses_swipe: bool = false
var _bridge_on: bool = false

func _ready() -> void:
    process_mode = Node.PROCESS_MODE_ALWAYS
    var f: FileAccess = FileAccess.open("res://data/project.json", FileAccess.READ)
    if f:
        var parsed = JSON.parse_string(f.get_as_text())
        if parsed is Dictionary:
            data = parsed
    _bind("move_left", [KEY_A, KEY_LEFT])
    _bind("move_right", [KEY_D, KEY_RIGHT])
    _bind("move_forward", [KEY_W, KEY_UP])
    _bind("move_back", [KEY_S, KEY_DOWN])
    _bind("jump", [KEY_SPACE])
    _bind("attack", [KEY_J, KEY_ENTER])
    _start_bridge()

# Web bridge: loads the engine-owned bridge.js once; it links SailorShop/SailorAds to this runtime.
func _start_bridge() -> void:
    if not OS.has_feature("web") or _bridge_on:
        return
    var f: FileAccess = FileAccess.open("res://sailor/bridge.js", FileAccess.READ)
    if f:
        JavaScriptBridge.eval(f.get_as_text(), true)
        _bridge_on = true

func _bind(action: String, keys: Array) -> void:
    if InputMap.has_action(action):
        return
    InputMap.add_action(action)
    for k in keys:
        var ev: InputEventKey = InputEventKey.new()
        ev.physical_keycode = k
        InputMap.action_add_event(action, ev)

func scene_data() -> Dictionary:
    var scenes = data.get("scenes", {})
    if scenes is Dictionary and scenes.has(scene_id):
        return scenes[scene_id]
    return {}

func enter(id: String, scene_root: Node) -> void:
    scene_id = id
    root = scene_root
    mode = "play"
    elapsed = 0.0
    _pressed.clear()
    _uses_swipe = false
    for r in scene_data().get("rules", []):
        if str(r.get("when", "")).begins_with("swipe."):
            _uses_swipe = true
    _build_hud()
    emit("start")

func _process(dt: float) -> void:
    if mode == "play":
        elapsed += dt
    for l in _timers:
        if is_instance_valid(l):
            l.text = "%d:%02d" % [int(elapsed) / 60, int(elapsed) % 60]
    if OS.has_feature("web"):
        var done = JavaScriptBridge.eval("(window.__sailorQ||[]).splice(0).concat((window.__sailorRewards||[]).splice(0).map(function(e){return 'ev:'+e})).join('\\n')", true)
        if done is String and done != "":
            for msg in done.split("\n"):
                bridge_message(msg)

# One message from bridge.js (also used by tests to simulate the web page).
func bridge_message(msg: String) -> void:
    if msg == "pause":
        set_paused(true)
    elif msg == "resume":
        set_paused(false)
    elif msg == "shop:ready":
        _shop_ready = true
        if _shop_btn and is_instance_valid(_shop_btn):
            _shop_btn.visible = true
    elif msg.begins_with("own:"):
        var parts: PackedStringArray = msg.split(":")
        if parts.size() == 3:
            vars["owned_" + parts[1]] = float(parts[2])
            _refresh()
    elif msg.begins_with("ev:"):
        emit(msg.substr(3))

# Ads and the shop sheet pause the game; nested pauses resume only when all have ended.
func set_paused(on: bool) -> void:
    _pause_depth = max(_pause_depth + (1 if on else -1), 0)
    var p: bool = _pause_depth > 0
    joy = Vector2.ZERO
    if get_tree().paused != p:
        get_tree().paused = p
        AudioServer.set_bus_mute(0, p)

func gesture(name: String) -> void:
    if mode != "play" or get_tree().paused:
        return
    press(name)
    emit(name)

func look(rel: Vector2) -> void:
    if _uses_swipe or mode != "play" or get_tree().paused:
        return
    if player and player.get("controller") == "first-person":
        player.rotate_y(-rel.x * 0.006)
    elif camera and camera.has_method("orbit"):
        camera.orbit(-rel.x * 0.008)

func buzz(ms: int = 12) -> void:
    _js("navigator.vibrate&&navigator.vibrate(%d)" % ms)

func press(action: String) -> void:
    _pressed[action] = true

func consume(action: String) -> bool:
    if _pressed.get(action, false):
        _pressed.erase(action)
        return true
    return false

func emit(ev: String, ctx: Node = null) -> void:
    event_fired.emit(ev)
    for r in scene_data().get("rules", []):
        if r.get("when", "") == ev:
            for a in r.get("do", []):
                run(a, ctx)

func run(a: Dictionary, ctx: Node = null) -> void:
    var act: String = a.get("action", "")
    match act:
        "add":
            var v: String = a.get("var", "score")
            vars[v] = float(vars.get(v, 0)) + float(a.get("value", 1))
            _refresh()
        "set":
            vars[a.get("var", "score")] = a.get("value", 0)
            _refresh()
        "spawn":
            var src: Node = find(a.get("prefab", a.get("target", "")))
            if src and src is Node3D:
                var dup: Node3D = src.duplicate()
                src.get_parent().add_child(dup)
                var at = a.get("at", null)
                if at is Array and at.size() == 3:
                    dup.global_position = Vector3(at[0], at[1], at[2])
        "destroy":
            var t: Node = ctx if a.get("target", "self") == "self" else find(a.get("target", ""))
            if t:
                t.queue_free()
        "play":
            play_sound(a.get("asset", ""))
        "emit":
            emit.call_deferred(str(a.get("event", "")), ctx)
        "win":
            _end("win", a.get("text", "You win!"))
        "lose":
            _end("lose", a.get("text", "Try again"))
        "goto":
            get_tree().change_scene_to_file.call_deferred("res://scenes/%s.tscn" % a.get("scene", ""))
        "shake":
            if camera and camera.has_method("shake"):
                camera.shake(float(a.get("amount", 0.5)))
        "juice":
            var j: Node = ctx if not a.has("target") else find(a.get("target", ""))
            if j is Node3D:
                juice(j)
        "buy":
            _platform("buy", [str(a.get("item", ""))], "shop.unavailable")
        "rewardAd":
            _platform("reward", [str(a.get("event", "")), str(a.get("failEvent", "ad.unavailable"))], str(a.get("failEvent", "ad.unavailable")))
        "interstitial":
            _platform("interstitial", [str(a.get("event", ""))], str(a.get("event", "")))
        "openShop":
            _platform("openShop", [], "shop.unavailable")

func find(id: String) -> Node:
    if root == null or id == "":
        return null
    return root.find_child(id, true, false)

func juice(n: Node3D) -> void:
    var s: Vector3 = n.scale
    var tw: Tween = n.create_tween()
    tw.tween_property(n, "scale", s * Vector3(1.25, 0.8, 1.25), 0.08)
    tw.tween_property(n, "scale", s, 0.18).set_trans(Tween.TRANS_BACK).set_ease(Tween.EASE_OUT)

func collect(pickup: Node3D, item: String, amount: float) -> void:
    vars[item] = float(vars.get(item, 0)) + amount
    _refresh()
    emit(pickup.name + ".collect", pickup)
    if item != String(pickup.name):
        emit(item + ".collect", pickup)

func damage(target: Node, amount: float) -> void:
    if target == null or not target.has_meta("max_health"):
        return
    var hp: float = float(target.get_meta("hp", target.get_meta("max_health")))
    hp -= amount
    target.set_meta("hp", hp)
    emit(target.name + ".hit", target)
    if target is Node3D:
        juice(target)
    if hp <= 0.0:
        emit(target.name + ".defeat", target)
        if target == player:
            _end("lose", "Defeated")
        else:
            target.queue_free()

func play_sound(id: String) -> void:
    var path: String = data.get("sounds", {}).get(id, "")
    if path == "" or root == null:
        return
    var p: AudioStreamPlayer = AudioStreamPlayer.new()
    p.stream = load(path)
    root.add_child(p)
    p.finished.connect(p.queue_free)
    p.play()

# Shop/ads calls go through bridge.js; outside the web (editor, tests, desktop) the fallback event fires
# so games never wait forever on a missing platform.
func _platform(fn: String, args: Array, fallback: String) -> void:
    if OS.has_feature("web") and _bridge_on:
        var js: Array = []
        for x in args:
            js.append(JSON.stringify(x))
        JavaScriptBridge.eval("window.SailorGodot&&SailorGodot.%s(%s)" % [fn, ",".join(js)], true)
    elif fallback != "":
        emit.call_deferred(fallback)

func _js(code: String) -> void:
    if OS.has_feature("web"):
        JavaScriptBridge.eval(code, true)

func _end(result: String, text: String) -> void:
    if mode != "play":
        return
    mode = result
    if _banner:
        _banner.text = text
        _banner.visible = true

func _refresh() -> void:
    for b in _binds:
        var l: Control = b[0]
        if not is_instance_valid(l):
            continue
        var v = vars.get(b[1], 0)
        if l is ProgressBar:
            l.value = float(v)
        elif l is Label:
            l.text = "%s  %s" % [b[2], str(int(v)) if v is float and v == floor(v) else str(v)]

func _build_hud() -> void:
    _binds.clear()
    _timers.clear()
    _hud = CanvasLayer.new()
    _hud.name = "SailorHUD"
    root.add_child(_hud)
    var box: VBoxContainer = VBoxContainer.new()
    box.position = Vector2(16, 16)
    _hud.add_child(box)
    var want_joy: bool = DisplayServer.is_touchscreen_available()
    var buttons: HBoxContainer = HBoxContainer.new()
    buttons.set_anchors_preset(Control.PRESET_BOTTOM_RIGHT)
    buttons.position = Vector2(-260, -110)
    _hud.add_child(buttons)
    for w in scene_data().get("ui", []):
        var kind: String = w.get("widget", "text")
        var bind: String = w.get("bind", "")
        match kind:
            "counter":
                var l: Label = _label(24)
                box.add_child(l)
                _binds.append([l, bind, bind.capitalize()])
            "bar":
                var pb: ProgressBar = ProgressBar.new()
                pb.custom_minimum_size = Vector2(220, 22)
                pb.max_value = float(w.get("max", 100))
                box.add_child(pb)
                _binds.append([pb, bind, ""])
            "timer":
                var t: Label = _label(24)
                box.add_child(t)
                _timers.append(t)
            "text":
                var tx: Label = _label(22)
                tx.text = bind
                box.add_child(tx)
            "button":
                var btn: Button = load("res://sailor/touch_button.gd").new()
                btn.text = bind.capitalize()
                btn.custom_minimum_size = Vector2(110, 80)
                btn.tapped.connect(func(): press(bind); emit(bind + ".press"))
                buttons.add_child(btn)
            "joystick":
                want_joy = true
    has_joystick = want_joy and player != null
    if has_joystick:
        var stick = load("res://sailor/joystick.gd").new()
        _hud.add_child(stick)
    _hud.add_child(load("res://sailor/gestures.gd").new())
    _shop_btn = load("res://sailor/touch_button.gd").new()
    _shop_btn.text = "Shop"
    _shop_btn.custom_minimum_size = Vector2(110, 64)
    _shop_btn.set_anchors_preset(Control.PRESET_TOP_RIGHT)
    _shop_btn.position = Vector2(-130, 16)
    _shop_btn.visible = _shop_ready
    _shop_btn.tapped.connect(func(): _platform("openShop", [], "shop.unavailable"))
    _hud.add_child(_shop_btn)
    _banner = _label(56)
    _banner.set_anchors_preset(Control.PRESET_CENTER)
    _banner.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
    _banner.visible = false
    _hud.add_child(_banner)
    _refresh()

func _label(size: int) -> Label:
    var l: Label = Label.new()
    l.add_theme_font_size_override("font_size", size)
    l.add_theme_color_override("font_outline_color", Color(0.1, 0.12, 0.2))
    l.add_theme_constant_override("outline_size", 8)
    return l
