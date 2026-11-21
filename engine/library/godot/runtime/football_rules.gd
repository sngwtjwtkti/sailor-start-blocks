extends RefCounted
# Pure football decisions. Coordinates are projected into the attacking direction.
static func offside_candidates(players: Array, attacking: int, direction: float, ball_x: float, kicker: Node) -> Array:
	var defenders: Array = []
	for p in players:
		if p.team != attacking:
			defenders.append(direction * p.global_position.x)
	defenders.sort()
	if defenders.size() < 2:
		return []
	var line: float = max(0.0, max(direction * ball_x, float(defenders[defenders.size() - 2])))
	var flagged: Array = []
	for p in players:
		if p.team == attacking and p != kicker and direction * p.global_position.x > line + 0.05:
			flagged.append(p)
	return flagged

static func restart_for(side: float, last_team: int, home_direction: float) -> Dictionary:
	var defending: int = 1 if side == home_direction else 0
	return {"kind": "corner" if last_team == defending else "goal_kick", "team": 1 - defending if last_team == defending else defending}