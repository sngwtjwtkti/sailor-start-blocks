extends CanvasLayer
# Engine-owned football front end: Kick Off, Manager Career (squad, tactics, league table, transfers,
# fixtures, saved seasons) and Settings, in an FC-style broadcast menu. game.gd starts from its choice
# and hands the result back at full time. Games configure it with data; Claude never writes menus.

var game: Node
var _root: Control
var _career: Dictionary = {}
var _quick: Dictionary = {"difficulty": 1, "minutes": 4.0, "formation": "4-3-3"}
var _mode: String = ""
var _scroll: ScrollContainer
var _tid: int = -1
var _tstart: Vector2
var _tmoved: float = 0.0
const SAVE := "user://sailor_career.json"
const LEVELS := ["AMATEUR", "PRO", "WORLD CLASS", "LEGENDARY"]
const LEVEL_K := [0.3, 0.55, 0.75, 0.95]
const FORMATIONS := ["4-3-3", "4-4-2", "4-2-3-1", "3-5-2", "5-3-2"]
const CLUBS := ["Pirates", "Harbor City", "Northgate", "Lionsport", "Atlas United", "Riverside", "Dynamo Bay"]
const FIRST := ["Leo", "Marco", "Kai", "Nico", "Theo", "Rafa", "Luca", "Ivan", "Omar", "Jonas", "Sami", "Diego", "Tomas", "Eli", "Bruno", "Yuri", "Hugo", "Mateo"]
const LAST := ["Silva", "Moreau", "Becker", "Costa", "Novak", "Adeyemi", "Rossi", "Larsen", "Ortega", "Kovac", "Mendes", "Haas", "Duarte", "Okafor", "Varga", "Lindqvist", "Ferreira", "Petrov"]
const ACCENT := Color(0.0, 0.9, 0.62)
const BG := Color(0.02, 0.04, 0.1, 0.8)

func _ready() -> void:
	layer = 20
	_load()
	main_menu()
	get_viewport().size_changed.connect(_refit)

# Rotating the phone re-fits the open screen to the new logical size instead of leaving it cropped.
func _refit() -> void:
	if _root == null or not is_instance_valid(_root):
		return
	var vis: Vector2 = get_viewport().get_visible_rect().size
	var k: float = min(vis.x, vis.y) / 540.0
	_root.size = vis / k
	_root.scale = Vector2(k, k)
	if _scroll and _scroll.get_child_count() > 0:
		var mg: MarginContainer = _scroll.get_child(0) as MarginContainer
		mg.custom_minimum_size = _root.size
		_fit_margin(mg)

# Landscape phones get a centred console-style column instead of edge-to-edge bars.
func _fit_margin(margin: MarginContainer) -> void:
	var wide: bool = _root.size.x > _root.size.y * 1.15
	var side: int = int(max(28.0, (_root.size.x - 620.0) * 0.5)) if wide else 28
	for sd in ["left", "right"]:
		margin.add_theme_constant_override("margin_" + sd, side)
	margin.add_theme_constant_override("margin_top", 24 if wide else 60)
	margin.add_theme_constant_override("margin_bottom", 24 if wide else 60)

# ------------------------------------------------------------ widgets
func _clear() -> VBoxContainer:
	if _root:
		_root.queue_free()
	# Phone-first sizing: lay out in a 540-unit-wide logical screen and scale to the real one.
	var vis: Vector2 = get_viewport().get_visible_rect().size
	var k: float = min(vis.x, vis.y) / 540.0
	_root = Control.new()
	_root.size = vis / k
	_root.scale = Vector2(k, k)
	add_child(_root)
	var bg: ColorRect = ColorRect.new()
	bg.color = BG
	bg.set_anchors_preset(Control.PRESET_FULL_RECT)
	_root.add_child(bg)
	var scroll: ScrollContainer = ScrollContainer.new()
	scroll.set_anchors_preset(Control.PRESET_FULL_RECT)
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_root.add_child(scroll)
	_scroll = scroll
	var margin: MarginContainer = MarginContainer.new()
	margin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_fit_margin(margin)
	margin.custom_minimum_size = Vector2(_root.size.x, _root.size.y)
	scroll.add_child(margin)
	var col: VBoxContainer = VBoxContainer.new()
	col.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	col.size_flags_vertical = Control.SIZE_EXPAND_FILL
	col.add_theme_constant_override("separation", 18)
	margin.add_child(col)
	return col

func _label(parent: Control, text: String, size: int, c: Color = Color(1, 1, 1), center: bool = false) -> Label:
	var l: Label = Label.new()
	l.text = text
	l.add_theme_font_size_override("font_size", size)
	l.add_theme_color_override("font_color", c)
	l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	if center:
		l.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	parent.add_child(l)
	return l

func _style(c: Color, border: Color, r: int = 18) -> StyleBoxFlat:
	var sb: StyleBoxFlat = StyleBoxFlat.new()
	sb.bg_color = c
	sb.border_color = border
	sb.set_border_width_all(3)
	sb.set_corner_radius_all(r)
	sb.content_margin_left = 22
	sb.content_margin_right = 22
	sb.content_margin_top = 14
	sb.content_margin_bottom = 14
	return sb

func _button(parent: Control, text: String, cb: Callable, primary: bool = false, h: float = 96) -> Button:
	var b: Button = Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(0, h)
	b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	b.add_theme_font_size_override("font_size", 32 if primary else 28)
	var base: Color = ACCENT if primary else Color(0.09, 0.13, 0.24, 0.95)
	b.add_theme_color_override("font_color", Color(0.02, 0.05, 0.1) if primary else Color(1, 1, 1))
	b.add_theme_color_override("font_pressed_color", Color(0.02, 0.05, 0.1))
	b.add_theme_stylebox_override("normal", _style(base, ACCENT if not primary else base))
	b.add_theme_stylebox_override("hover", _style(base.lightened(0.08), ACCENT))
	b.add_theme_stylebox_override("pressed", _style(ACCENT.lightened(0.2), ACCENT))
	b.add_theme_stylebox_override("focus", _style(base, Color(1, 1, 1)))
	b.add_to_group("sailor_menu_btn")
	b.pressed.connect(func():
		Sailor.play_sound("kick")
		cb.call())
	parent.add_child(b)
	return b

func _card(parent: Control) -> VBoxContainer:
	var p: PanelContainer = PanelContainer.new()
	p.add_theme_stylebox_override("panel", _style(Color(0.06, 0.09, 0.18, 0.95), Color(1, 1, 1, 0.12), 22))
	parent.add_child(p)
	var v: VBoxContainer = VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	p.add_child(v)
	return v

func _choice(parent: Control, title: String, options: Array, current: int, cb: Callable) -> void:
	_label(parent, title, 22, Color(0.65, 0.72, 0.85))
	var row: HFlowContainer = HFlowContainer.new()
	row.add_theme_constant_override("h_separation", 10)
	row.add_theme_constant_override("v_separation", 10)
	parent.add_child(row)
	for i in options.size():
		var b: Button = Button.new()
		b.text = str(options[i])
		b.custom_minimum_size = Vector2(150, 72)
		b.add_theme_font_size_override("font_size", 24)
		var on: bool = i == current
		b.add_theme_color_override("font_color", Color(0.02, 0.05, 0.1) if on else Color(1, 1, 1))
		b.add_theme_stylebox_override("normal", _style(ACCENT if on else Color(0.1, 0.14, 0.26), ACCENT if on else Color(1, 1, 1, 0.2), 14))
		b.add_theme_stylebox_override("pressed", _style(ACCENT, ACCENT, 14))
		b.add_theme_stylebox_override("hover", _style(ACCENT if on else Color(0.13, 0.18, 0.32), ACCENT, 14))
		var idx: int = i
		b.add_to_group("sailor_menu_btn")
		b.pressed.connect(func(): cb.call(idx))
		row.add_child(b)

func _header(col: Control, kicker: String, title: String) -> void:
	_label(col, kicker, 22, ACCENT)
	_label(col, title, 52)
	var line: ColorRect = ColorRect.new()
	line.color = ACCENT
	line.custom_minimum_size = Vector2(120, 6)
	line.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	col.add_child(line)

# ------------------------------------------------------------ screens
func main_menu() -> void:
	var col: VBoxContainer = _clear()
	var top: Control = Control.new()
	top.size_flags_vertical = Control.SIZE_EXPAND_FILL
	col.add_child(top)
	_label(col, "SAILOR", 30, ACCENT, true)
	_label(col, "FOOTBALL", 76, Color(1, 1, 1), true)
	_label(col, "%s  vs  %s" % [game.home_name, game.away_name], 26, Color(0.7, 0.76, 0.9), true)
	var gap: Control = Control.new()
	gap.custom_minimum_size = Vector2(0, 40)
	col.add_child(gap)
	_button(col, "KICK OFF", quick_menu, true, 120)
	_button(col, "MANAGER CAREER", career_hub, false, 110)
	_button(col, "SETTINGS", settings_menu, false, 96)
	_label(col, "Move with the stick. Attack: SHOOT, PASS, THRU, SPRINT. Defend: TACKLE, SLIDE, SWITCH, PRESS. Swipe while shooting for finesse, chip or power.", 20, Color(0.6, 0.66, 0.8), true)
	var bottom: Control = Control.new()
	bottom.size_flags_vertical = Control.SIZE_EXPAND_FILL
	col.add_child(bottom)

func quick_menu() -> void:
	var col: VBoxContainer = _clear()
	_header(col, "KICK OFF", "Quick Match")
	var c: VBoxContainer = _card(col)
	_choice(c, "DIFFICULTY", LEVELS, _quick.difficulty, func(i): _quick.difficulty = i; quick_menu())
	_choice(c, "HALF LENGTH", ["1 MIN", "2 MIN", "3 MIN", "5 MIN"], [2.0, 4.0, 6.0, 10.0].find(_quick.minutes), func(i): _quick.minutes = [2.0, 4.0, 6.0, 10.0][i]; quick_menu())
	_choice(c, "FORMATION", FORMATIONS, max(FORMATIONS.find(_quick.formation), 0), func(i): _quick.formation = FORMATIONS[i]; quick_menu())
	_button(col, "PLAY MATCH", func(): _start({"formation": _quick.formation, "difficulty": LEVEL_K[_quick.difficulty], "minutes": _quick.minutes, "away": game.away_name}, "quick"), true, 120)
	_button(col, "BACK", main_menu)

func settings_menu() -> void:
	var col: VBoxContainer = _clear()
	_header(col, "OPTIONS", "Settings")
	var c: VBoxContainer = _card(col)
	var cam: Node = get_viewport().get_camera_3d()
	var zooms: Array = [0.8, 1.0, 1.25]
	var zi: int = 1
	if cam and "zoom_k" in cam:
		zi = zooms.find(snappedf(cam.zoom_k, 0.05))
	_choice(c, "CAMERA", ["CLOSE", "TELE", "WIDE"], max(zi, 0), func(i):
		if cam and "zoom_k" in cam:
			cam.zoom_k = zooms[i]
		settings_menu())
	_choice(c, "SOUND", ["ON", "OFF"], 1 if AudioServer.is_bus_mute(0) else 0, func(i): AudioServer.set_bus_mute(0, i == 1); settings_menu())
	_button(col, "RESET CAREER", func(): _career = _new_career(); _save(); settings_menu())
	_button(col, "BACK", main_menu)

# ------------------------------------------------------------ career
func _name(seed_i: int) -> String:
	return "%s %s" % [FIRST[seed_i % FIRST.size()], LAST[(seed_i * 7 + 3) % LAST.size()]]

func _new_career() -> Dictionary:
	var squad: Array = []
	var pos: Array = ["GK", "RB", "CB", "CB", "LB", "CM", "CM", "CAM", "RW", "ST", "LW", "GK", "CB", "CM", "ST", "RW"]
	for i in pos.size():
		squad.append({"name": _name(i * 5 + 1), "pos": pos[i], "ovr": 64 + (i * 13) % 12, "age": 19 + (i * 3) % 14})
	var market: Array = []
	for i in 8:
		var p: String = ["ST", "CAM", "CB", "LW", "CM", "GK", "RB", "RW"][i]
		var o: int = 72 + (i * 5) % 14
		market.append({"name": _name(i * 11 + 40), "pos": p, "ovr": o, "age": 20 + i, "price": snappedf(pow(1.18, o - 70) * 4.0, 0.1)})
	var table: Dictionary = {}
	for c in [game.home_name] + CLUBS:
		table[c] = [0, 0, 0, 0, 0, 0, 0]
	var strength: Dictionary = {}
	for i in CLUBS.size():
		strength[CLUBS[i]] = 66 + (i * 9) % 16
	return {"season": 1, "week": 0, "budget": 30.0, "formation": "4-3-3", "squad": squad, "market": market, "table": table, "strength": strength, "last": ""}

func _load() -> void:
	if FileAccess.file_exists(SAVE):
		var f: FileAccess = FileAccess.open(SAVE, FileAccess.READ)
		var d = JSON.parse_string(f.get_as_text())
		if d is Dictionary and d.has("squad"):
			_career = d
			return
	_career = _new_career()

func _save() -> void:
	var f: FileAccess = FileAccess.open(SAVE, FileAccess.WRITE)
	if f:
		f.store_string(JSON.stringify(_career))

func _team_ovr() -> int:
	var xs: Array = _career.squad.map(func(p): return int(p.ovr))
	xs.sort()
	xs.reverse()
	var s: int = 0
	for i in min(11, xs.size()):
		s += xs[i]
	return int(s / float(max(min(11, xs.size()), 1)))

func _opponent() -> String:
	return CLUBS[int(_career.week) % CLUBS.size()]

func career_hub() -> void:
	var col: VBoxContainer = _clear()
	_header(col, "MANAGER CAREER  ·  SEASON %d" % int(_career.season), game.home_name + " FC")
	var c: VBoxContainer = _card(col)
	_label(c, "MATCHWEEK %d / %d" % [int(_career.week) + 1, CLUBS.size()], 22, Color(0.65, 0.72, 0.85))
	var opp: String = _opponent()
	_label(c, "NEXT:  vs  %s" % opp.to_upper(), 36)
	_label(c, "Your OVR %d   ·   Their OVR %d   ·   Budget €%.1fM" % [_team_ovr(), int(_career.strength[opp]), float(_career.budget)], 22, Color(0.8, 0.85, 0.95))
	_label(c, "League position: %d" % _position(game.home_name), 22, ACCENT)
	if str(_career.last) != "":
		_label(c, "Last result: " + str(_career.last), 20, Color(0.7, 0.75, 0.88))
	_button(col, "PLAY NEXT MATCH", _play_career, true, 120)
	var grid: GridContainer = GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 14)
	grid.add_theme_constant_override("v_separation", 14)
	col.add_child(grid)
	_button(grid, "SQUAD", squad_screen)
	_button(grid, "TACTICS", tactics_screen)
	_button(grid, "TABLE", table_screen)
	_button(grid, "TRANSFERS", transfers_screen)
	_button(col, "BACK", main_menu)

func _play_career() -> void:
	var opp: String = _opponent()
	var gap: float = (float(_career.strength[opp]) - _team_ovr()) / 20.0
	_start({"formation": _career.formation, "difficulty": clamp(0.55 + gap, 0.25, 0.95), "minutes": 4.0, "away": opp.substr(0, 3).to_upper(), "club": opp}, "career")

func squad_screen() -> void:
	var col: VBoxContainer = _clear()
	_header(col, "SQUAD  ·  OVR %d" % _team_ovr(), "First Team")
	var c: VBoxContainer = _card(col)
	var sq: Array = _career.squad.duplicate()
	sq.sort_custom(func(a, b): return int(a.ovr) > int(b.ovr))
	for i in sq.size():
		var p: Dictionary = sq[i]
		var row: HBoxContainer = HBoxContainer.new()
		c.add_child(row)
		var l: Label = _label(row, "%s   %s   %d yrs" % [p.pos, p.name, int(p.age)], 24, Color(1, 1, 1) if i < 11 else Color(0.6, 0.66, 0.8))
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		_label(row, str(int(p.ovr)), 30, ACCENT)
	_button(col, "BACK", career_hub)

func tactics_screen() -> void:
	var col: VBoxContainer = _clear()
	_header(col, "TACTICS", "Formation")
	var c: VBoxContainer = _card(col)
	_choice(c, "SHAPE", FORMATIONS, max(FORMATIONS.find(_career.formation), 0), func(i): _career.formation = FORMATIONS[i]; _save(); tactics_screen())
	_label(c, "Your players hold this shape, press from it and run in behind from it.", 20, Color(0.7, 0.75, 0.88))
	_button(col, "BACK", career_hub)

func _sorted_table() -> Array:
	var rows: Array = []
	for k in _career.table.keys():
		rows.append([k] + _career.table[k])
	rows.sort_custom(func(a, b): return a[7] > b[7] if a[7] != b[7] else (a[5] - a[6]) > (b[5] - b[6]))
	return rows

func _position(club: String) -> int:
	var rows: Array = _sorted_table()
	for i in rows.size():
		if rows[i][0] == club:
			return i + 1
	return rows.size()

func table_screen() -> void:
	var col: VBoxContainer = _clear()
	_header(col, "SEASON %d" % int(_career.season), "League Table")
	var c: VBoxContainer = _card(col)
	_label(c, "#   CLUB                 P   W  D  L   GD  PTS", 20, Color(0.65, 0.72, 0.85))
	var rows: Array = _sorted_table()
	for i in rows.size():
		var r: Array = rows[i]
		var me: bool = r[0] == game.home_name
		_label(c, "%d   %-18s %2d  %d  %d  %d  %+3d  %3d" % [i + 1, str(r[0]).substr(0, 18), r[1], r[2], r[3], r[4], r[5] - r[6], r[7]], 22, ACCENT if me else Color(1, 1, 1))
	_button(col, "BACK", career_hub)

func transfers_screen() -> void:
	var col: VBoxContainer = _clear()
	_header(col, "TRANSFER MARKET", "Budget €%.1fM" % float(_career.budget))
	var c: VBoxContainer = _card(col)
	for i in _career.market.size():
		var p: Dictionary = _career.market[i]
		var row: HBoxContainer = HBoxContainer.new()
		row.add_theme_constant_override("separation", 12)
		c.add_child(row)
		var l: Label = _label(row, "%s  %s  ·  %d OVR" % [p.pos, p.name, int(p.ovr)], 22)
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var idx: int = i
		var can: bool = float(_career.budget) >= float(p.price)
		var b: Button = _button(row, "€%.1fM" % float(p.price), func(): _buy(idx), can, 70)
		b.custom_minimum_size = Vector2(170, 70)
		b.size_flags_horizontal = Control.SIZE_SHRINK_END
		b.disabled = not can
	_label(col, "Signings join your squad straight away and lift your team rating.", 20, Color(0.7, 0.75, 0.88))
	_button(col, "BACK", career_hub)

func _buy(i: int) -> void:
	var p: Dictionary = _career.market[i]
	if float(_career.budget) < float(p.price):
		return
	_career.budget = float(_career.budget) - float(p.price)
	_career.squad.append({"name": p.name, "pos": p.pos, "ovr": p.ovr, "age": p.age})
	_career.market.remove_at(i)
	_save()
	transfers_screen()

func _record(a: String, b: String, ga: int, gb: int) -> void:
	var ta: Array = _career.table[a]
	var tb: Array = _career.table[b]
	ta[0] += 1; tb[0] += 1
	ta[4] += ga; ta[5] += gb; tb[4] += gb; tb[5] += ga
	if ga > gb:
		ta[1] += 1; tb[3] += 1; ta[6] += 3
	elif ga < gb:
		tb[1] += 1; ta[3] += 1; tb[6] += 3
	else:
		ta[2] += 1; tb[2] += 1; ta[6] += 1; tb[6] += 1

# ------------------------------------------------------------ match flow
func _start(cfg: Dictionary, mode: String) -> void:
	_mode = mode
	_career["_club"] = cfg.get("club", "")
	game.formation = cfg.formation
	game.difficulty = cfg.difficulty
	game.minutes = cfg.minutes
	game.away_name = cfg.away
	if _root:
		_root.queue_free()
		_root = null
	game.start_match()

func finished(score: Array) -> void:
	var col: VBoxContainer = _clear()
	_label(col, "FULL TIME", 30, ACCENT, true)
	_label(col, "%s  %d - %d  %s" % [game.home_name, score[0], score[1], game.away_name], 60, Color(1, 1, 1), true)
	var res: String = "WIN" if score[0] > score[1] else ("LOSS" if score[0] < score[1] else "DRAW")
	_label(col, res, 40, ACCENT if res == "WIN" else Color(1, 0.8, 0.3), true)
	var st: Dictionary = game.stats
	var c: VBoxContainer = _card(col)
	for k in ["shots", "passes", "tackles", "saves", "fouls"]:
		_label(c, "%-10s  %3d   —   %-3d" % [k.to_upper(), st[k][0], st[k][1]], 24, Color(1, 1, 1), true)
	if _mode == "career":
		var opp: String = str(_career.get("_club", _opponent()))
		_record(game.home_name, opp, score[0], score[1])
		var others: Array = CLUBS.filter(func(x): return x != opp)
		var rng: RandomNumberGenerator = RandomNumberGenerator.new()
		rng.seed = int(_career.week) * 31 + int(_career.season)
		for i in range(0, others.size() - 1, 2):
			var a: String = others[i]
			var b: String = others[i + 1]
			var da: float = float(_career.strength[a]) - float(_career.strength[b])
			_record(a, b, max(0, rng.randi_range(0, 3) + int(da / 8.0)), max(0, rng.randi_range(0, 3) - int(da / 8.0)))
		_career.budget = float(_career.budget) + (3.0 if res == "WIN" else (1.5 if res == "DRAW" else 0.5))
		_career.last = "%s %d - %d %s" % [game.home_name, score[0], score[1], opp]
		_career.week = int(_career.week) + 1
		if int(_career.week) >= CLUBS.size():
			_label(col, "SEASON %d COMPLETE — FINISHED #%d" % [int(_career.season), _position(game.home_name)], 28, ACCENT, true)
			var fresh: Dictionary = _new_career()
			fresh.season = int(_career.season) + 1
			fresh.squad = _career.squad
			fresh.budget = float(_career.budget) + 10.0
			fresh.formation = _career.formation
			_career = fresh
		_save()
	_button(col, "CONTINUE", _continue, true, 120)

func _continue() -> void:
	game.reset_for_lobby()
	if _mode == "career":
		career_hub()
	else:
		main_menu()

# Touch: the project turns off mouse emulation (for multi-touch HUD pads), so plain Buttons and
# ScrollContainers never see a finger. The menu reads touches itself: drag scrolls, a short tap presses.
func _input(event: InputEvent) -> void:
	if _root == null or not is_instance_valid(_root) or not _root.is_visible_in_tree():
		return
	if event is InputEventScreenTouch:
		if event.pressed and _tid == -1:
			_tid = event.index
			_tstart = event.position
			_tmoved = 0.0
		elif not event.pressed and event.index == _tid:
			_tid = -1
			if _tmoved < 24.0:
				_tap(event.position)
		get_viewport().set_input_as_handled()
	elif event is InputEventScreenDrag and event.index == _tid:
		_tmoved += event.relative.length()
		if _scroll and is_instance_valid(_scroll):
			_scroll.scroll_vertical -= int(event.relative.y / max(_root.scale.y, 0.01))
		get_viewport().set_input_as_handled()

func _tap(p: Vector2) -> void:
	var hits: Array = get_tree().get_nodes_in_group("sailor_menu_btn")
	for i in range(hits.size() - 1, -1, -1):
		var b = hits[i]
		if b is Button and is_instance_valid(b) and not b.is_queued_for_deletion() and b.is_visible_in_tree() and not b.disabled and b.get_global_rect().has_point(p):
			b.pressed.emit()
			return
