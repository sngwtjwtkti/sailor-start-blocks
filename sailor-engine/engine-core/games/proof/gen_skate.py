#!/usr/bin/env python3
"""One scene, three styles: the same library assets placed once, restyled by the style pack. Usage: gen_skate.py street_realistic > skate_realistic.json"""
import json, sys
style = sys.argv[1] if len(sys.argv) > 1 else "street_realistic"
A = lambda a, x, z, **k: dict({"asset": a, "at": [x, 0, z]}, **k)
g = {"sailor": 1, "name": "Skate plaza", "description": "A small skate plaza built only from library assets.", "style": style,
     "world": {"half": [30, 30], "walls": False}, "player": {"start": [0, 0, 12], "speed": 6.0, "camera": {"mode": "follow"}},
     "win_when": {"test": "var", "name": "score", "op": ">=", "value": 1}, "objective": [{"text": "Skate the plaza"}],
     "assets": [A("quarter_pipe", -6, -7), A("grind_rail", 4.5, -5), A("ledge", 9, -9), A("bench", -1, -13), A("street_lamp", -11, -11), A("street_lamp", 13, -4),
                A("trash_can", 2.5, -13.5), A("traffic_cone", 1.0, -3.0), A("traffic_cone", 1.6, -2.6), A("traffic_cone", 7.5, -3.0),
                A("building_tall", -17, -27), A("building_mid", -2, -28), A("building_tall", 13, -27), A("building_low", 26, -20), A("building_low", -27, -18), A("street_tree", -9, -16), A("street_tree", 7, -17), A("street_tree", 20, -10), A("planter", -4, -15), A("planter", 5, -15.5), A("crate_stack", 12, -12), A("barrier", -10, 2), A("barrier", -7.7, 2), A("skateboard", 0.0, -1.0), A("skateboard", -3.2, -3.0), A("skateboard", 3.0, 0.2)]}
print(json.dumps(g, indent=1))
