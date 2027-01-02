"""Deterministic prompt -> drive-arena spec (works with no AI call). The worker may ask Claude for a spec instead
(see compiler/CLAUDE_SPEC_PROMPT.md); anything Claude returns goes through spec_schema.validate before it is built."""
import re, json, sys
from spec_schema import validate

VEH = [("taxi", ["taxi", "cab"]), ("pickup", ["truck", "pickup", "snowplow", "plow", "jeep", "suv", "monster truck"]), ("sportscar", ["car", "sports", "racer", "race", "drive", "vehicle", "ferrari"])]
ENE = [("penguin", ["penguin"]), ("alien", ["alien", "martian", "ufo", "robot"]), ("monkey", ["monkey", "ape", "gorilla", "chimp"])]
PRO = [("snowball", ["snowball", "snow ball", "snow"]), ("tomato", ["tomato", "tomatoes", "veggie"]), ("rock", ["rock", "rocks", "stone", "boulder"]), ("banana", ["banana"])]
THE = [("snow", ["snow", "ice", "arctic", "rink", "winter", "frozen", "penguin"]), ("desert", ["desert", "sand", "dune", "canyon", "mars", "cactus"]), ("meadow", [])]
DEF_PRO = {"monkey": "banana", "penguin": "snowball", "alien": "rock"}
VERBS = {"monkey": ("squashed", "SPLAT!"), "penguin": ("flattened", "FLATTENED!"), "alien": ("zapped", "ZAPPED!")}
EMOJI = {"banana": "🍌", "snowball": "❄️", "tomato": "🍅", "rock": "🪨"}
HITL = {"banana": "BANANA!", "snowball": "SNOWBALL!", "tomato": "SPLAT!", "rock": "BONK!"}
SPLAT = {"monkey": ["#8a5a34", "#ffd21f"], "penguin": ["#1d2330", "#f4f7fb"], "alien": ["#7be26a", "#ff4fd8"]}
PSPLAT = {"banana": "#ffd21f", "snowball": "#dff0ff", "tomato": "#e8321f", "rock": "#9a9da4"}
COLORS = {"red": "#e8322b", "blue": "#2f7fe0", "yellow": "#ffc82e", "green": "#2fa84f", "purple": "#8a45d6", "orange": "#ff7a1a", "black": "#2a2d33", "pink": "#ff6fa8", "white": "#f2f4f7"}
NUMW = {"one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7, "eight": 8, "nine": 9, "ten": 10, "twelve": 12, "fifteen": 15, "twenty": 20}

def pick(text, table, default):
    best, pos = default, 10**9
    for key, words in table:
        for w in words:
            m = re.search(r"\b" + re.escape(w), text)
            if m and m.start() < pos: best, pos = key, m.start()
    return best

def num(text, patterns, default):
    for pat in patterns:
        m = re.search(pat, text)
        if m:
            v = m.group(1); return int(v) if v.isdigit() else NUMW.get(v, default)
    return default

RUN_WORDS = r"\b(run|runs|running|runner|endless|dash|sprint|dodge|jump|jumping|slide|sliding|coins?|collect|escape|chase|flee|parkour|temple)\b"
CHAR = [("penguin", ["penguin"]), ("alien", ["alien", "martian", "robot"]), ("monkey", ["monkey", "ape", "gorilla", "chimp"])]
COINE = [("🍌", ["banana"]), ("⭐", ["star"]), ("💎", ["gem", "diamond", "crystal"]), ("🐟", ["fish"]), ("🍅", ["tomato"]), ("🪙", [])]

def is_runner(t):
    return bool(re.search(RUN_WORDS, t)) and not re.search(r"\b(drive|driving|car|truck|taxi)\b", t)

def runner_spec(prompt, t):
    ch = pick(t, CHAR, "monkey"); theme = pick(t, THE, "meadow")
    dist = num(t, [r"(\d+) ?(?:m|meters|metres)\b"], 600); dist = max(200, min(dist, 2000))
    lives = num(t, [r"(\d+|\w+) (?:lives|hits|strikes)"], 3); lives = max(1, min(lives, 8))
    obs = ["low", "tall", "bar"]
    if re.search(r"no slid|without slid", t): obs = ["low", "tall"]
    title = " ".join(w.capitalize() for w in re.sub(r"[^a-z0-9 ]", " ", t).split()[:3]) or "Runner"
    return {"kit": "runner", "title": title, "prompt": prompt.strip(), "arena": {"theme": theme},
            "player": {"character": ch, "scale": 1.0, "speed": 11, "maxSpeed": 22},
            "track": {"obstacles": obs, "gap": 16, "coinEvery": 5, "coinEmoji": pick(t, COINE, "🪙")},
            "rules": {"win": {"distance": dist}, "lose": {"lives": lives}}, "hud": {"label": "Distance"},
            "text": {"start": f"Run {dist}m! Swipe to dodge!", "win": "YOU MADE IT!", "lose": "GAME OVER"}}

def spec_from_prompt(prompt):
    t = prompt.lower()
    if is_runner(t): return runner_spec(prompt, t)
    enemy = pick(t, ENE, "monkey"); veh = pick(t, VEH, "sportscar")
    theme = pick(t, THE, "meadow") if enemy != "penguin" else "snow"
    # projectile: explicit mention beats default; ignore the word "snow" when it's only the setting
    pro = pick(t, PRO, DEF_PRO[enemy]) if re.search(r"throw|toss|fling|hurl|shoot|bomb|chuck", t) else DEF_PRO[enemy]
    hits = num(t, [r"(\d+|\w+) (?:banana |snowball |tomato |rock )?hits?", r"(\d+|\w+) (?:hits|lives|strikes)"], 4)
    kills = num(t, [r"(?:squash|run over|flatten|hit|smash|zap|crush|kill|drive on|drive into|get) (\d+|\w+) ", r"(\d+) (?:monkeys|penguins|aliens|enemies)"], 12)
    kills = max(3, min(kills, 40)); hits = max(1, min(hits, 10))
    color = next((c for n, c in COLORS.items() if re.search(r"\b" + n + r"\b", t)), {"taxi": "#ffc82e", "pickup": "#2f7fe0"}.get(veh, "#e8322b"))
    verb, kill = VERBS[enemy]
    title = " ".join(w.capitalize() for w in re.sub(r"[^a-z0-9 ]", " ", t).split()[:3]) or "Road Rage"
    noun = enemy; nouns = enemy + "s"
    return {
        "kit": "drive-arena", "title": title, "prompt": prompt.strip(),
        "arena": {"half": 24, "theme": theme},
        "player": {"vehicle": veh, "color": color, "maxSpeed": 17 if veh != "pickup" else 16},
        "enemy": {"model": enemy, "noun": noun, "nouns": nouns, "verb": verb, "maxAlive": 7, "total": max(30, kills * 2 + 6), "spawnEvery": 1.5,
                  "splat": SPLAT[enemy], "throw": {"projectile": pro, "every": 2.8, "range": 34}},
        "projectile": {"model": pro, "hitRadius": 1.7, "emoji": EMOJI[pro], "hitLabel": HITL[pro], "splat": PSPLAT[pro]},
        "rules": {"win": {"kills": kills}, "lose": {"hits": hits}},
        "text": {"kill": kill, "start": f"{verb.capitalize()} {kills} {nouns}! Dodge the {pro}s!", "win": "YOU WIN!", "lose": "GAME OVER", "brake": "DRIFT"},
    }

if __name__ == "__main__":
    spec = spec_from_prompt(" ".join(sys.argv[1:]) or "drive a car, drive on monkeys, they throw bananas, 4 hits lose")
    probs = validate(spec)
    print(json.dumps(spec, indent=2, ensure_ascii=False)); 
    if probs: print("INVALID:", probs, file=sys.stderr); sys.exit(1)
