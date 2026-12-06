"""Sailor text-to-outfit: one sentence -> verified, draped, fabric-textured outfit.

    python text_to_outfit.py "a burgundy evening dress with a satin top" --name evening [--design design.json] [--offline]

Pipeline (every step is Sailor's own engine path; nothing is faked):
  1. DESIGN   sentence -> design JSON {garments:[{name,upper,wb,bottom,set}], fabrics:[...], colors:[...]}
              by an LLM (Anthropic Messages API, needs ANTHROPIC_API_KEY) constrained to GarmentCode's knobs and the fabric library,
              or --design FILE (a design written by an assistant), or --offline (keyword rules over the known-good designs).
  2. VALIDATE every knob is checked against GarmentCode's own ranges/options (design_outfit.apply); fabrics must exist in the library;
              colours must be #rrggbb; garments are ordered inner -> outer. Errors go back to the LLM for one repair attempt.
  3. PATTERNS GarmentCode (vendored, MIT) writes sewing-pattern specs -> tools/garments/specs/.
  4. REQUEST  adds the outfit to tools/cloth/request.json; the sailor-cloth workflow then sews + drapes it (libuipc, GPU), renders it with the
              fabric maps, and the gate admits only garments that pass into tools/garments/catalog.json. The engine refuses uncatalogued garments.
"""
import argparse, json, os, re, shutil, subprocess, sys, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = json.load(open(os.path.join(HERE, "..", "fabrics", "library", "library.json")))
FABRICS = [f["name"] for f in LIB["fabrics"]]
HEX = re.compile(r"^#[0-9a-fA-F]{6}$")
MAX_GARMENTS = 4

# ---------- 1a. offline keyword designer (known-good designs; used when no LLM key is available) ----------
_G = {g["name"]: g for f in ("formal", "casual", "party") for g in json.load(open(os.path.join(HERE, "designs", f + ".json")))["garments"]}
KNOWN = {"pencil skirt": _G["pencil_skirt"], "skirt": _G["pencil_skirt"], "godet": _G["godet_skirt"], "flare": _G["godet_skirt"], "party": _G["godet_skirt"],
         "pants": _G["straight_pants"], "trousers": _G["straight_pants"], "jeans": _G["straight_pants"], "blouse": _G["fitted_blouse"], "shirt": _G["fitted_blouse"],
         "tee": _G["square_tee"], "t-shirt": _G["square_tee"], "strapless": _G["strapless_top"], "top": _G["strapless_top"]}  # the exact designs that passed the gate in run 39
COLORS = {"burgundy": "#8a1c2b", "red": "#b3202c", "navy": "#2b3560", "blue": "#2f6f8f", "black": "#1c1c22", "white": "#f4f1ea", "ivory": "#efe9dc",
          "cream": "#e9dfc9", "green": "#2f6b4a", "olive": "#5d5a30", "khaki": "#7a6a4c", "grey": "#6b6e75", "gray": "#6b6e75", "pink": "#d98ca3",
          "yellow": "#d9b33a", "orange": "#c4622d", "purple": "#5b2a6e", "brown": "#5a3b27", "beige": "#c8b494", "teal": "#1e6f6f"}
FABRIC_WORDS = {"satin": "satin", "silk": "satin", "wool": "wool_suiting", "suit": "wool_suiting", "linen": "linen", "cotton": "cotton_poplin", "poplin": "cotton_poplin",
                "twill": "cotton_twill", "chino": "cotton_twill", "denim": "cotton_twill", "jersey": "jersey_knit", "knit": "jersey_knit", "crepe": "crepe",
                "oxford": "oxford", "tweed": "tweed", "plaid": "plaid", "tartan": "plaid", "gingham": "gingham_check", "check": "check_twill", "ribbed": "ribbed_knit"}
DEFAULT_FABRIC = {"pencil_skirt": "wool_suiting", "godet_skirt": "crepe", "straight_pants": "cotton_twill", "fitted_blouse": "cotton_poplin", "square_tee": "jersey_knit", "strapless_top": "satin"}
BOTTOMS = {"pencil_skirt", "godet_skirt", "straight_pants"}


def offline_design(sentence):
    s = sentence.lower(); picked, pos = [], {}
    for key in sorted(KNOWN, key=len, reverse=True):  # longest keyword first, one garment per name
        i = s.find(key)
        if i >= 0 and KNOWN[key]["name"] not in pos: picked.append(KNOWN[key]); pos[KNOWN[key]["name"]] = i
    if not picked: raise SystemExit("offline designer: no garment word recognised (skirt, pants, blouse, tee, strapless top, ...). Set ANTHROPIC_API_KEY or pass --design.")
    picked.sort(key=lambda g: 0 if g["name"] in BOTTOMS else 1)  # inner (bottom) layer first
    def owner(i):  # adjectives come before their noun: attach to the nearest garment word at or after i, else the nearest before
        after = [g["name"] for g in picked if pos[g["name"]] >= i]; 
        return min(after, key=lambda n: pos[n]) if after else max(pos, key=lambda n: pos[n])
    cols, fabs = {}, {}
    for w, h in COLORS.items():
        for m in re.finditer(r"\b" + w + r"\b", s): cols.setdefault(owner(m.start()), h)
    for w, f in FABRIC_WORDS.items():
        for m in re.finditer(r"\b" + w + r"\b", s): fabs.setdefault(owner(m.start()), f)
    return {"garments": picked, "fabrics": [fabs.get(g["name"], DEFAULT_FABRIC[g["name"]]) for g in picked],
            "colors": [cols.get(g["name"], "#9a9a9a") for g in picked]}


# ---------- 1b. LLM designer ----------
def knob_summary(schema):
    out = []
    for k, v in schema["knobs"].items():
        if k.startswith("meta."): continue
        out.append(f"{k}: default {v['default']!r}, allowed {v['range']}")
    return "\n".join(out)


def build_prompt(sentence, schema):
    ex = json.load(open(os.path.join(HERE, "designs", "formal.json")))
    return f"""You are Sailor's garment designer. Turn the user's sentence into an outfit design for GarmentCode sewing-pattern programs.
Return ONLY a JSON object: {{"garments":[...], "fabrics":[one fabric name per garment], "colors":[one #rrggbb per garment]}}.
Rules:
- 1 to {MAX_GARMENTS} garments, ordered INNER to OUTER (bottoms/dresses first, then tops, then jackets). Each garment: {{"name": snake_case, "upper": one of {schema['meta']['upper']}, "wb": one of {schema['meta']['wb']}, "bottom": one of {schema['meta']['bottom']}, "set": {{knob: value}}, "open_front": optional true for vests/cardigans/jackets that hang open}}.
- A skirt/trouser garment uses wb "StraightWB" (waistband holds it up) and upper null. A top uses upper "FittedShirt" or "Shirt" and bottom null.
- Only use knobs from the list below, values inside the allowed range/options. Unknown knobs and out-of-range values are rejected.
- fabrics must be chosen from: {FABRICS}.  colors are sRGB hex. 'print' fabrics (plaid, gingham_check, check_twill) keep their own dyes, so their colour is ignored.
- Garments that are known to pass physical verification: pencil skirt, godet skirt, straight pants, fitted V-neck blouse, square-neck tee, strapless top. Stay close to these shapes; very loose or very long outer garments (jackets, coats) may fail verification.
Example design (pencil skirt + V-neck blouse): {json.dumps(ex)}
Knobs:
{knob_summary(schema)}

User sentence: {sentence}"""


def call_llm(prompt):
    key = os.environ.get("ANTHROPIC_API_KEY")
    if not key: return None
    body = json.dumps({"model": os.environ.get("SAILOR_LLM_MODEL", "claude-sonnet-5-5"), "max_tokens": 3000, "messages": [{"role": "user", "content": prompt}]}).encode()
    req = urllib.request.Request("https://api.anthropic.com/v1/messages", body, {"x-api-key": key, "anthropic-version": "2023-06-01", "content-type": "application/json"})
    txt = json.load(urllib.request.urlopen(req, timeout=120))["content"][0]["text"]
    m = re.search(r"\{.*\}", txt, re.S)
    return json.loads(m.group(0)) if m else None


# ---------- 2. validation ----------
def validate(d, schema):
    errs = []
    gs = d.get("garments")
    if not isinstance(gs, list) or not 1 <= len(gs) <= MAX_GARMENTS: return [f"garments must be a list of 1-{MAX_GARMENTS}"]
    for k, default in (("fabrics", None), ("colors", None)):
        if not isinstance(d.get(k), list) or len(d[k]) != len(gs): errs.append(f"{k} must list exactly one entry per garment ({len(gs)})")
    names = set()
    for i, g in enumerate(gs):
        n = g.get("name", "")
        if not re.fullmatch(r"[a-z][a-z0-9_]{1,40}", n or ""): errs.append(f"garment {i}: name must be snake_case")
        if n in names: errs.append(f"duplicate garment name {n}")
        names.add(n)
        if "open_front" in g and not isinstance(g["open_front"], bool): errs.append(f"{n}.open_front must be true/false")
        for slot in ("upper", "wb", "bottom"):
            if slot in g and g[slot] not in schema["meta"][slot]: errs.append(f"{n}.{slot}={g[slot]!r}: allowed {schema['meta'][slot]}")
        if not (g.get("upper") or g.get("bottom")): errs.append(f"{n}: needs an upper or a bottom")
        for key, val in g.get("set", {}).items():
            if key not in schema["knobs"]: errs.append(f"{n}: unknown knob {key}"); continue
            rng = schema["knobs"][key]["range"]
            if isinstance(rng, list) and len(rng) != 2 and val not in rng: errs.append(f"{n}: {key}={val!r} allowed {rng}")
    for f in d.get("fabrics", []) if isinstance(d.get("fabrics"), list) else []:
        if f not in FABRICS and not str(f).isdigit(): errs.append(f"unknown fabric {f!r}; library: {FABRICS}")
    for c in d.get("colors", []) if isinstance(d.get("colors"), list) else []:
        if not HEX.match(str(c)): errs.append(f"bad colour {c!r}; use #rrggbb")
    return errs


def main():
    ap = argparse.ArgumentParser(); ap.add_argument("sentence"); ap.add_argument("--name", default="custom")
    ap.add_argument("--design", help="design JSON written by an assistant (skips the LLM call)"); ap.add_argument("--offline", action="store_true")
    ap.add_argument("--no-request", action="store_true", help="do not touch tools/cloth/request.json"); ap.add_argument("--dry", action="store_true", help="validate and generate patterns in /tmp only; write nothing into the repo"); ap.add_argument("--arm", type=float, default=48.2)
    a = ap.parse_args()
    import design_outfit  # vendored GarmentCode; chdir's into it
    schema = {"meta": {k: design_outfit.base["meta"][k]["range"] for k in design_outfit.base["meta"]}, "knobs": design_outfit.schema()}
    design, how = None, ""
    if a.design: design, how = json.load(open(a.design)), "design file"
    elif not a.offline:
        prompt = build_prompt(a.sentence, schema)
        for attempt in range(2):
            design = call_llm(prompt); how = "LLM"
            if design is None: break
            errs = validate(design, schema)
            if not errs: break
            prompt += f"\n\nYour previous answer was rejected:\n- " + "\n- ".join(errs) + "\nReturn a corrected JSON object only."
        else: raise SystemExit("LLM design still invalid: " + "; ".join(errs))
    if design is None: design, how = offline_design(a.sentence), "offline keyword rules"
    errs = validate(design, schema)
    if errs: raise SystemExit("design rejected:\n- " + "\n- ".join(errs))
    out = os.path.join("/tmp", "t2o_" + a.name); shutil.rmtree(out, ignore_errors=True)
    names, notes = design_outfit.build(design, out, a.arm)
    specs_dir = os.path.join(HERE, "specs")
    cat = json.load(open(os.path.join(HERE, "catalog.json")))["garments"]; catalogued = {g["garment"] for g in cat}
    for n in names:
        src, dst = os.path.join(out, n, f"{n}_specification.json"), os.path.join(specs_dir, f"{n}_specification.json")
        if os.path.exists(dst) and json.load(open(src))["pattern"]["panels"] == json.load(open(dst))["pattern"]["panels"]: continue  # same panels (stitch listing order is nondeterministic): keep the exact bytes the catalog hash covers
        if n in catalogued: raise SystemExit(f"garment name {n!r} is already in the catalog with a different pattern; choose another name")
        if not a.dry: shutil.copy(src, dst)
    entry = {"garments": [f"{n}_specification.json" for n in names], "fabrics": ",".join(str(f) for f in design["fabrics"]), "colors": ",".join(design["colors"])}
    if not a.no_request and not a.dry:
        rp = os.path.join(HERE, "..", "cloth", "request.json"); req = json.load(open(rp)); req["outfits"][a.name] = entry; req["run"] = req.get("run", 0) + 1
        json.dump(req, open(rp, "w")); entry["request"] = os.path.relpath(rp)
    print(json.dumps({"designed_by": how, "outfit": a.name, "entry": entry, "knob_notes": notes}, indent=1))


if __name__ == "__main__":
    sys.path.insert(0, HERE); main()
