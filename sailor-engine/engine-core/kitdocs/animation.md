# Animation kit (project `animation` block)
Declare how the player character moves. Without this block the built-in walk/jump cycle plays. With it, YOUR clips and state machine drive the body; face, look-at, hair and overlays still work. Root motion is not used: the simulation moves the character, the animation poses it.

## Shape
```json
"animation": {
  "clips":   { "<name>": <clip> },
  "states":  [ { "name": "ground", "motion": {"clip": "idle"} | {"blend": {"param": "speed", "points": [[0,"idle"],[3,"walk"],[8,"run"]]}}, "speed": 1.0 } ],
  "transitions": [ { "from": "ground" | "*", "to": "air", "when": [ <cond> ], "fade": 0.15 } ],
  "start": "ground",
  "vars": { "charge": "power" },
  "sources": { "hero": "<base64 of a .glb or .gltf>" }
}
```
## Clips (exactly one kind each)
- `{"procedural": "idle|walk|run|jump|fall|dash|hit|wave", "loop": true}` built in, ready to use.
- `{"keys": {"duration": 0.6, "tracks": {"r_shoulder": [{"t":0,"rot":[0,0,0]},{"t":0.3,"rot":[-90,0,0]}], "hips": [{"t":0,"y":0},{"t":0.3,"y":-0.1}]}}, "loop": false}` keyframes you write. `rot` is Euler degrees x,y,z (x swings an arm or leg forward/back, z lifts it sideways). Only the hips take `y` (metres). Times must increase. Bones: hips, chest, head, r_shoulder, r_elbow, r_hand, l_shoulder, l_elbow, l_hand, r_hip, r_knee, r_foot, l_hip, l_knee, l_foot (right is -x, left is +x).
- `{"gltf": "hero", "clip": "Run", "loop": true}` studio mocap from `sources.hero`, retargeted onto our rig. The file's skeleton needs hips, head, both arms (upper arm + forearm) and both legs (thigh + shin); hands/feet/spine are optional. Bone names from Mixamo, Unreal, VRM/Unity and Blender are understood. Facing +Z, Y up. Finger/twist bones are ignored; scale and morph channels are ignored; cubic-spline tangents are ignored (key values used).
## Parameters and triggers
Parameters (for blend points and `param` conditions): `speed` (m/s), `vy` (vertical m/s), `grounded` (1/0), plus any name you list in `vars` (follows that game variable).
Triggers: `jump`, `dash`, `hit` fire by themselves (jump/dash/getting caught). Any other trigger name used in a transition is fired by a rule action `{"act":"animate","trigger":"slash"}` (rules can fire it on touch, on an event, from a timer...). A trigger waits 0.25 s for a transition to take it.
## Conditions (`when`, all must hold)
`{"param":"speed","gt":0.5}` `{"param":"vy","lt":-1}` `{"trigger":"jump"}` `{"exit_time":0.95}` (fraction through the state's clip; use it to return from one-shot clips). A transition needs at least one condition. `"from": "*"` means any state.
## Tips
- A one-shot state (jump, attack, cheer) needs an `exit_time` transition back to the ground state or it never leaves.
- Check with `check`, then `playtest` and `screenshot` at a tick during the state to see the pose.
- Do not paste or read `sources` in chat: it is large. In project folders it is `data/animation.json` plus `data/animsrc/<key>.b64`.
- Example: breadth/visible/ledge_hopper_animated.json.
