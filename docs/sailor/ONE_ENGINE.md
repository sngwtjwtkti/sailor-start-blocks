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

## State of each system (updated 2 January 2027, after the Shabbat work)

"In a game" means a file in `games/` uses it and a frame from that game shows it.

| System | In a game today | Still missing |
| --- | --- | --- |
| Characters | 13 rigged, dressed people with grown hair, beards and brows, three distances of detail | Faces read as game faces, not photographs; one body base; no generator for a new face from a sentence |
| Clothes | Skinned outfits, modern and medieval; capes, flags, banners, hems, hair and beards move | Shirts and trousers are skinned, not simulated; the sewn jacket still fails its gate |
| Rigging | 68 bones and swing bones on every person | `rig`, `articulate` and `retopo` (about 7,100 lines) still feed no game |
| Animation | Captured walking, running, turning, talking and swordplay with blending and planted feet | No climbing, swimming, riding or crouching; no clip made from text |
| Physics | One Rapier world for loose things, ropes, hinges, breakables; cars; ships on waves | Characters use their own controller |
| Worlds | Open land up to 4 km across, forests, towns, paths, houses with interiors, weather, sea | Built whole at the start, not streamed; no rivers or caves |
| Props | 105 scanned or modelled pieces with colliders | A new prop needs a library model or a bake; no prop from text in a game |
| Scripting | Sandboxed Rhai scripts in five shipped games | No debugger |
| HUD and UI | Ten looks, conversations, health bars, prompts | No menus, inventory or map |
| Browser | Six games in real Chrome with a software graphics driver | Never run on a real graphics card, a phone or Safari; too heavy for most phones |

`tools/engine_reach.py` on 2 January: 15,078 of 37,556 non-test lines (40%) can be reached by a running game. The other 60% is still unused code. The goal of 80% is not met.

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

## Known visual faults today (2 January 2027)

- Close up, skin lacks the fine colour variation of a photograph, and mouths stay stiff while talking.
- Medieval fighters wear the same tights and mail in different colours.
- Fallen people can rest in stiff poses.
- No real GPU or phone has run any of this. All frames come from software Vulkan, so there are no frame rate numbers.
