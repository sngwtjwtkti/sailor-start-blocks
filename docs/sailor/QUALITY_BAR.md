# Sailor Quality Bar

**Status date:** 7 December 2026
**Purpose:** one written, measurable definition of "done" for every field of the Sailor engine, so that nobody (human or Claude) can call something finished without passing its gate.

**Assumptions (labelled, change any number you disagree with):**
- Numbers below are proposed targets taken from what shipped AAA and top store games reach. They are not yet calibrated against measurements of those games.
- "Today" lines come from `ENGINE_GAP_AUDIT.md`, `roadmap.md` and the repo's own render captures (7 Dec 2026). Nothing here was re-measured.

## Rules that apply to every field

1. **Reference first.** Each field has a named reference (a real shipped game or film asset). Work starts by capturing the reference and ours side by side at the same framing, light and distance.
2. **A gate is a test, not an opinion.** A field passes only when its gate passes. "Looks better" is progress, not a pass.
3. **Real conditions.** Gates run in a real game scene (not a turntable), on a real GPU, and for rendering and speed, on a real mid-range phone. Software-Vulkan captures count as progress only.
4. **Three-distance rule.** Every visual gate is checked at far, medium and extreme close-up. The tiniest details are checked at close-up: a gate that only passes at far distance fails.
5. **No raw AI output.** Generated assets (TRELLIS or any model) only ship after they pass the field's gate. Anything that fails is rejected, not shown.
6. **Blind test.** Once a field's technical gate passes, 20 neutral people compare our capture with the reference without labels. Target: at least 40% pick ours at store tier, 45% at AAA tier.
7. **No new module in a field until the field's current gate result is recorded** in this file.

## 1. Character: body and proportions
- **Reference:** Horizon Forbidden West / Spider-Man 2 hero bodies (realistic); Fortnite / Pixar (stylized).
- **Gate:** hero body LOD0 at least 60k triangles with clean quad flow; shoulders, hips and knees deform with no volume loss or candy-wrapper at full range of motion (fold rate 2% or lower); no visible seams between parts at any distance.
- **Today:** gray mannequin-level in the latest captures. Fold rate 3.1–3.5% (target 2%). Retopology gates 74/88. No joint loops on most characters.

## 2. Character: face, skin and eyes
- **Reference:** Horizon / The Last of Us 2 faces.
- **Gate:** 4K skin maps with pores, micro-detail and per-region colour variation; subsurface scattering visible on ears and nose in backlight; eyes with wet layer, caustic, correct refraction and sclera vein detail; teeth, tongue and gums present when the mouth opens; no wax look in blind test.
- **Today:** the repo's own docs say skin is waxy, eyelids and jaw are poorly shaped, mouth opening does not expose a proper cavity. Not AAA.

## 3. Character: hair and fur
- **Reference:** Horizon hair; Pixar-grade fur for creatures.
- **Gate:** at least 80k strands for a hero head; clumping, flyaways, correct specular (two lobes plus scatter); physics that reacts to movement and wind without clipping through the body; fur for creatures with density and length variation.
- **Today:** about 3,600 fibres, coarse silhouette, sparse. Looks like noodles in the latest captures.

## 4. Character: clothing and cloth
- **Reference:** Marvel's Spider-Man cloth; Fortnite outfit variety.
- **Gate:** only pre-checked catalog garments reach characters; garments fit any body in the catalog with zero penetration at rest and under 2 mm penetration in motion; stable cloth sim at 60 fps on target hardware (libuipc or equivalent, adopted, not hand-written); outfits swap and layer (accessories, jackets) without re-rigging.
- **Today:** hand-written 82-line cloth rejected as unreliable; garment catalog and libuipc chosen but not yet delivering production results.

## 5. Rigging and skinning
- **Reference:** a production Maya/Blender rig (Mixamo-class body, ARKit-class face).
- **Gate:** every character has a full body rig including toes and fingers, joint limits enforced in IK, 52+ facial channels with correctives, and exports that open correctly in Blender and a glTF/USD viewer with weights intact.
- **Today:** toes missing on pilots; exports never opened in real Blender/USD; joint limits only recently added to the control rig.

## 6. Animation: body
- **Reference:** Horizon / God of War locomotion and transitions.
- **Gate:** motion matching with at least 1 hour of data per archetype, no foot sliding (under 1 cm per step), contact-aware transitions, stairs and slopes handled, and animation for any biped, quadruped, flyer or serpent without per-character hand work.
- **Today:** motion matching and foot lock just added; learned motion priors are placeholders; transitions do not re-plant feet; only the player rig animates from data.

## 7. Animation: face and acting
- **Reference:** The Last of Us 2 facial performance.
- **Gate:** speech visemes synced to audio, eye darts and blinks, emotion layers, all driven from the 52 channels with no popping.
- **Today:** channels exist; no data-driven facial animation.

## 8. Creatures and non-human characters
- **Reference:** Horizon machines, Monster Hunter creatures.
- **Gate:** any body plan (quadruped, winged, serpent, multi-leg, mech) gets a rig, skin and locomotion that pass gates 1, 5 and 6 without human cleanup.
- **Today:** body-plan graph is human-centred; the winged, quadruped and serpent examples are toy-level.

## 9. Environment: terrain and ground
- **Reference:** Horizon Forbidden West terrain; GTA V city ground.
- **Gate:** layered terrain with erosion, rock, soil, snow and sand blending without visible tiling at 3 distances; scanned PBR materials with height and parallax; roads, paths and sidewalks as splines; no popping streaming at sprint speed.
- **Today:** terrain LOD and splat exist; 16 CC0 scan materials just wired; no roads/splines or city generation.

## 10. Environment: vegetation
- **Reference:** Horizon / Far Cry foliage.
- **Gate:** grass, bushes and trees with wind, per-instance variation, ecological placement rules (slope, moisture, altitude), thousands of instances at 60 fps on target.
- **Today:** GPU compute grass exists; ecological scatter rules do not.

## 11. Environment: water
- **Reference:** Sea of Thieves (stylized), Uncharted 4 / GTA V (realistic).
- **Gate:** one water system from a puddle to an ocean with the same look everywhere and no visible quality tiers; foam, shoreline, refraction, caustics, buoyancy, wakes; automatic match to device capability.
- **Today:** waves, wakes, flow, buoyancy exist; water plan WP1–WP12 not complete.

## 12. Environment: sky, weather, light
- **Reference:** Red Dead Redemption 2 / Horizon atmosphere.
- **Gate:** time-of-day with volumetric clouds and fog, god rays, rain/snow with wet surfaces, bounce lighting, reflection probes, more than 8 dynamic lights with shadows.
- **Today:** atmosphere, time of day and probe-grid GI exist; no volumetrics, reflection probes or clustered lights; light cap is 8.

## 13. Props, vehicles and hard-surface assets
- **Reference:** Unreal Engine Quixel/Megascans-quality props.
- **Gate:** every asset has LODs, clean UVs, PBR textures, collision and metadata; style matches the rest of the game; wear and damage variation; nothing looks procedurally generic at close-up.
- **Today:** 72 packs / about 5,300 models exist but are not converted to one engine format; TRELLIS generation is disabled pending checkpoint review.

## 14. Materials and textures
- **Reference:** Megascans-grade surfaces.
- **Gate:** every surface has albedo, normal, roughness/metal and height; no visible texture repetition; trim-sheet and decal usage for variation; consistent texel density across assets.
- **Today:** 1024 textures with height channel and 16 scanned layers; density and variation not yet measured.

## 15. Rendering and performance
- **Reference:** Fortnite on a mid-range Android phone; a current console title on PC.
- **Gate:** 60 fps on a named mid-range phone and 120 fps on desktop; hardware-GPU verification passed (`--require-hardware`); no visible quality tiers; golden-image test for every render pass.
- **Today:** everything verified only on software Vulkan; no render graph, no golden-image tests, no phone measurements.

## 16. Audio
- **Reference:** Horizon / Fortnite mix.
- **Gate:** real device output, spatial occlusion, footsteps by surface, music states, ducking, no clicks or clipping.
- **Today:** null and capture sinks only; no device output.

## 17. Game feel and VFX
- **Reference:** Astro Bot / Fortnite responsiveness.
- **Gate:** input-to-motion latency under 100 ms on target; hit-stop, camera shake, impact VFX and sound on every hit; particles, decals, trails and screen effects consistent with the art style.
- **Today:** particle and feel systems exist; no measurements.

## 18. Gameplay kits
- **Reference:** one named game per kit (GTA driving, Horizon combat, FIFA ball control, Rocket League physics, match-3 puzzle).
- **Gate:** for each kit, a playable test level that three testers rate as "feels like the reference" in a blind comparison; bots clear it.
- **Today:** movement, camera, vehicles, AI/nav partial; combat, ball sports, quests, cinematics none in Rust.

## 19. UI and HUD
- **Reference:** Fortnite / Genshin HUD polish.
- **Gate:** layouts verified at five aspect ratios; animated, localized, accessible text; touch targets over 44 px.
- **Today:** widgets and text exist; aspect ratios not checked on devices.

## 20. Publishing
- **Reference:** a store-listed game.
- **Gate:** from a prompt to a published, installable Android app through Play Console with no manual step; the iOS path defined, with Mac runner and signing; in-app purchases and ads working in the shipped build.
- **Today:** no web player for the Rust engine; no Android package of a Rust game; iOS and console not started.

## 21. Horizon reliability (prompt to game)
- **Reference:** Lovable-level reliability for apps.
- **Gate:** a fixed set of 50 prompts across 10 genres; at least 90% produce a game that boots, is winnable, and passes the relevant kit gates, with a recorded cost per build.
- **Today:** not measured.

## How this file is used
- Before work starts in a field, record the current gate result here.
- After work, record the new result and attach the side-by-side capture.
- A field turns green only when its gate passes under rules 3 and 4 above.
