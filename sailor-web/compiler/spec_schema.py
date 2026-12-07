"""Sailor drive-arena game spec: registry + validator. Single source of truth for what a spec may contain."""
VEHICLES = {"sportscar", "pickup", "taxi"}
ENEMIES = {"monkey", "penguin", "alien"}
PROJECTILES = {"banana", "snowball", "tomato", "rock"}
THEMES = {"meadow", "snow", "desert"}
KITS = {"drive-arena", "runner"}
OBSTACLES = {"low", "tall", "bar"}

def validate(spec):
    """Returns a list of human-readable problems ([] = valid)."""
    p = []
    def need(path, typ, lo=None, hi=None, choices=None):
        cur = spec
        for k in path.split("."):
            if not isinstance(cur, dict) or k not in cur:
                p.append(f"missing {path}"); return None
            cur = cur[k]
        if typ == "num":
            if not isinstance(cur, (int, float)) or isinstance(cur, bool): p.append(f"{path} must be a number"); return cur
            if lo is not None and cur < lo: p.append(f"{path} below {lo}")
            if hi is not None and cur > hi: p.append(f"{path} above {hi}")
        elif typ == "str":
            if not isinstance(cur, str) or not cur.strip(): p.append(f"{path} must be a non-empty string")
            elif choices is not None and cur not in choices: p.append(f"{path} must be one of {sorted(choices)}")
            elif len(cur) > 120: p.append(f"{path} too long")
        return cur
    need("kit", "str", choices=KITS); need("title", "str")
    if spec.get("kit") == "runner": return _runner(spec, p, need)
    need("arena.half", "num", 14, 40); need("arena.theme", "str", choices=THEMES)
    need("player.vehicle", "str", choices=VEHICLES); need("player.color", "str"); need("player.maxSpeed", "num", 8, 28)
    need("enemy.model", "str", choices=ENEMIES); need("enemy.noun", "str"); need("enemy.nouns", "str"); need("enemy.verb", "str")
    need("enemy.maxAlive", "num", 2, 14); need("enemy.total", "num", 6, 80); need("enemy.spawnEvery", "num", .5, 5)
    need("enemy.throw.projectile", "str", choices=PROJECTILES); need("enemy.throw.every", "num", 1, 8); need("enemy.throw.range", "num", 10, 60)
    need("projectile.model", "str", choices=PROJECTILES); need("projectile.hitRadius", "num", 1, 3); need("projectile.emoji", "str"); need("projectile.hitLabel", "str"); need("projectile.splat", "str")
    kills = need("rules.win.kills", "num", 3, 60); hits = need("rules.lose.hits", "num", 1, 12)
    total = spec.get("enemy", {}).get("total")
    if isinstance(kills, (int, float)) and isinstance(total, (int, float)) and kills > total: p.append("rules.win.kills exceeds enemy.total (unwinnable)")
    for k in ("kill", "start", "win", "lose", "brake"): need("text." + k, "str")
    sp = spec.get("enemy", {}).get("splat")
    if not (isinstance(sp, list) and len(sp) == 2): p.append("enemy.splat must be two colors")
    return p


def _runner(spec, p, need):
    need("arena.theme", "str", choices=THEMES); need("player.character", "str", choices=ENEMIES); need("player.speed", "num", 6, 16); need("player.maxSpeed", "num", 12, 30)
    need("track.gap", "num", 12, 30); need("track.coinEvery", "num", 0, 12); need("track.coinEmoji", "str")
    ob = spec.get("track", {}).get("obstacles")
    if not (isinstance(ob, list) and ob and all(o in OBSTACLES for o in ob)): p.append("track.obstacles must be a non-empty list of " + str(sorted(OBSTACLES)))
    need("rules.win.distance", "num", 150, 3000); need("rules.lose.lives", "num", 1, 8)
    for k in ("start", "win", "lose"): need("text." + k, "str")
    return p
