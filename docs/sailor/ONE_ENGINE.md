# One engine: audit by running it, and the plan (1 January 2027)

Unlike the 6 December gap audit, everything here was measured by building and running the code.

## The finding

**Sailor is not missing systems. It has two engines that never met.** The good work (bodies, sewn clothes, rigs, motion, cloth, UI looks) was built and tested in a lab path that no game can load, while games run on a small separate core.

| Measured | Result |
| --- | --- |
| Release build, `main` merged with the character branch | passes |
| Engine test suite on that merge, before the changes below | 882 passed, 0 failed, 1 ignored |
| Sample games finished by the autoplayer | 12 of 12 |
| Non-test engine code a running game can reach (`tools/engine_reach.py`; 12,388 of 36,128 lines before this work) | about a third |
| Components in the registry that a system runs | 22 of 58 |

Green tests hid it: each island passes its own tests, and no test asked whether a game could use the island. That script is now the number to watch.

## State of each system

| System | What exists | Why players do not see it | State |
| --- | --- | --- | --- |
| Characters | Rigged CC0 body, hair, eyes, brows | Lived only in the `--drape` / `--hero-render` lab renderer | **Connected**: `player.character` |
| Clothes | 19 gate-passed sewn garments | Same | **Connected** for one outfit, skinned to the body; no live cloth motion yet |
| HUD and UI | 10 looks, real fonts, icon set | HUD drew a 3x5 pixel font for every game | **Connected**: HUD uses the game's look, default `clean` |
| Browser | Player shell | Skipped the game's models, environment, light and plants | **Connected** in code via `stage.rs`; not yet run in a browser |
| Rigging | Control rig, articulation, retopology (about 9,500 lines) | Nothing in the game path imports them | Island |
| Animation | Motion synthesis, mocap import | Games use a procedural 17-joint walk | Island; the actor is driven by the 17-joint rig |
| Physics | Rapier, used for ragdoll, rubble and the car effect | The game world uses its own box and sphere solver | Half connected |
| Simulation | Fluid, fracture, fibre cloth | Effects only, not available from game data; `cloth.rs` has no caller | Half connected |
| World building | Terrain, biomes, scene composer | A game world is capped at 60 m half-size and 400 entities | Connected, too small |
| Props and assets | Shape recipes, 15 library assets, glTF import | A game file cannot reference a glTF model | Half connected |
| Scripting | Luau host | The game format has no script field | Island |

## What changed in this branch

1. `tools/actors/bake_actor.py` bakes body, draped garments, hair, brows, lashes, eyes and shoes into one skinned `.actor`. It welds panel seams, orients every panel, removes skin under cloth, and adds hem bands and fold shading.
2. `src/actor.rs` loads it, validates it, and drives its 53 bones from the game's rig.
3. `src/stage.rs` is the single set-up path for desktop, captures and the browser.
4. `uipack::game_hud` draws every game's HUD in its chosen look.
5. Natural ground no longer uses a striped floor texture as its bump map, and low sun is white-balanced.

## Plan, in order, each with a gate a game must pass

| # | Work | Gate |
| --- | --- | --- |
| 1 | Actors for enemies and NPCs, plus an outfit and face recipe per character | A game with 5 different dressed people |
| 2 | Real motion: import licensed mocap clips onto the actor's own 53 bones, with blending and foot lock | Walk, run, stop, turn and jump; foot slide under 2 cm |
| 3 | One physics world: Rapier replaces the box solver | All sample games still finish; replays identical |
| 4 | glTF props in the game format, with colliders | A furnished street made only from library models |
| 5 | Scripts in the game format | One mechanic that rules cannot express, same result on two runs |
| 6 | Bigger worlds: streaming past 60 m, more entities | A 1 km walk with no visible pop-in |
| 7 | Live cloth and hair on the actor | Skirt and ponytail move, no body penetration over 10 s |
| 8 | Face and skin pass; expressions in game | Side by side with a reference photo, judged by eye |
| 9 | Delete the islands nothing adopted | Reach above 80% |

**Rule from now on:** work counts as done only when a game in `games/` uses it and a frame from that game shows it.

## Known visual faults today

- Soil still goes too red at golden hour, and skin in shade is too orange.
- The face looks stern; brows are too angular.
- Trousers are loose; the actor's fingers do not move.
- Trees are stylised blobs next to a realistic person.
- No real GPU or phone has run any of this. All frames are software Vulkan, so there are no performance numbers for the 237,000-triangle actor, which needs lower-detail versions before phones.
