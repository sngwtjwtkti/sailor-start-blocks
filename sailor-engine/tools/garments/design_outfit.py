"""Text-to-outfit, step 2: an outfit design (JSON, written from the user's sentence) -> GarmentCode sewing-pattern specs.
Usage (needs the GarmentCode checkout + venv, see gen_patterns.py):  python design_outfit.py outfit.json out_dir [arm_pose_angle]
outfit.json: {"garments":[{"name":"my_jacket","upper":"Shirt","wb":null,"bottom":null,"set":{"shirt.length":1.8,"sleeve.sleeveless":false,...}}]}
Every value is validated against GarmentCode's own ranges/options (clamped or rejected, never silently invented).
`python design_outfit.py --schema` prints the full list of knobs the designer may use."""
import copy, json, os, sys, yaml
GC = os.environ.get("GARMENTCODE", os.path.join(os.path.dirname(os.path.abspath(__file__)), "vendor", "GarmentCode"))
sys.path.insert(0, GC); os.chdir(GC)
from assets.garment_programs.meta_garment import MetaGarment
from assets.bodies.body_params import BodyParameters

base = yaml.safe_load(open("./assets/design_params/default.yaml"))["design"]

def schema():
    s = {}
    for sec, d in base.items():
        for k, v in d.items():
            if isinstance(v, dict) and "v" in v:
                s[f"{sec}.{k}"] = {"default": v["v"], "range": v.get("range"), "type": v.get("type")}
    return s

def apply(d, sets, log):
    sc = schema()
    for key, val in sets.items():
        if key not in sc:
            log.append(f"rejected unknown knob {key}"); continue
        sec, k = key.split(".", 1); rng = sc[key]["range"]
        if isinstance(rng, list) and len(rng) == 2 and all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in rng) and isinstance(val, (int, float)) and not isinstance(val, bool):
            new = min(max(val, rng[0]), rng[1])
            if new != val: log.append(f"{key}: {val} clamped to {new} (range {rng})")
            val = new
        elif isinstance(rng, list) and val not in rng:
            log.append(f"rejected {key}={val!r}: allowed {rng}"); continue
        d[sec][k]["v"] = val

def build(outfit, out_dir, arm=48.2):
    body = BodyParameters("./assets/bodies/mean_all.yaml"); body.params["arm_pose_angle"] = arm
    meas = outfit.get("body", {"waist": 70.0, "hips": 101.0, "bust": 88.0, "underbust": 76.0, "leg_circ": 53.0, "neck_w": 17.0})
    for k, v in meas.items(): body.params[k] = v
    body.eval_dependencies()
    names, notes = [], []
    for g in outfit["garments"]:
        d = copy.deepcopy(base); log = []
        for slot in ("upper", "wb", "bottom"):
            if slot in g:
                allowed = base["meta"][slot]["range"]
                if g[slot] in allowed: d["meta"][slot]["v"] = g[slot]
                else: log.append(f"rejected meta.{slot}={g[slot]!r}: allowed {allowed}")
            else: d["meta"][slot]["v"] = None
        apply(d, g.get("set", {}), log)
        mg = MetaGarment(g["name"], body, d); p = mg.assembly()
        p.serialize(out_dir, tag="", to_subfolder=True, with_3d=False, with_text=False, view_ids=False)
        if g.get("open_front"):  # hang open (vest, cardigan, jacket): drop the centre-front stitch, keep every other seam
            sp = os.path.join(out_dir, g["name"], f"{g['name']}_specification.json"); spec = json.load(open(sp)); st = spec["pattern"]["stitches"]
            keep = [x for x in st if {x[0]["panel"], x[1]["panel"]} != {"left_ftorso", "right_ftorso"}]
            log.append(f"open front: removed {len(st) - len(keep)} centre-front stitch(es)"); spec["pattern"]["stitches"] = keep; json.dump(spec, open(sp, "w"))
        names.append(g["name"]); notes.append({"garment": g["name"], "notes": log})
    return names, notes

if __name__ == "__main__":
    if sys.argv[1] == "--schema":
        print(json.dumps({"meta": {k: base["meta"][k]["range"] for k in base["meta"]}, "knobs": schema()}, indent=1)); sys.exit()
    outfit = json.load(open(sys.argv[1])); out = sys.argv[2]
    names, notes = build(outfit, out, float(sys.argv[3]) if len(sys.argv) > 3 else 48.2)
    print(json.dumps({"specs": [f"{n}/{n}_specification.json" for n in names], "notes": notes}, indent=1))
