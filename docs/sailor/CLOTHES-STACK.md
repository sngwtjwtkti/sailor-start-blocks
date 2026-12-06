# Sailor clothes stack: assemble, don't build

Decision doc. Goal: one clothing solution for every Sailor game (mobile, console, web, PC) made from existing libraries, with minimal custom code.

## The decision in one table

| Layer | Pick | License | Why |
|---|---|---|---|
| 1. Garment authoring (sewing patterns) | **GarmentCode / PyGarment** (ETH Zurich) | MIT | Programmatic, parametric sewing patterns; hierarchical panels/seams; retargets to body shapes |
| 2. Text/image to garment | **Design2GarmentCode** (Style3D, LLM tuned on GarmentCode) first; **ChatGarment** / **GarmentDiffusion** as alternates | research repos, check each | Prompt in, GarmentCode/pattern JSON out |
| 3. Body model | **Anny** (NAVER), MakeHuman-style fallback | Apache-2.0 (verify before ship) | Avoid SMPL/SMPL-X: non-commercial |
| 4. Fitting / draping (offline, server) | GarmentCode's own pipeline (NVIDIA Warp sim) | MIT (Warp: Apache-2.0) | Produces a draped, UV'd, seamed mesh once per garment |
| 5. Runtime cloth (all platforms) | **Jolt Physics soft bodies** | MIT | One engine on iOS, Android, consoles, Win/Linux/mac, and WebAssembly |
| 6. Low-end fallback | **Baked cloth** (offline sim to vertex animation / morph targets) | n/a | Zero runtime cost, works everywhere |
| 7. Look | Existing Sailor look system / PBR fabric materials | n/a | Cloth is geometry + materials, handled by the renderer |

Avoid: Seamly2D/Valentina (GPL, can't embed), SMPL/SMPL-X (non-commercial), Marvelous Designer/CLO as a dependency (commercial, no cheap runtime; fine as an artist tool only).

## Why Jolt is the runtime

- Soft bodies are built in: cloth via edge constraints, dihedral bend constraints, long-range attachment (tether) constraints, skinning constraints (cloth follows the animated character), vertex radius, and contact listeners for rigid-body interaction.
- Proven: used in Horizon Forbidden West and Death Stranding 2; Godot 4.6 made it the default physics engine.
- Same library everywhere: native C++ on mobile/console/desktop; official WebAssembly build on npm (`jolt-physics`, MIT) with a working cloth demo; Rust bindings (`joltc-sys`, `rolt`).
- One physics engine for cloth, characters, vehicles and props means interactions (cloth touching bodies and objects) come for free.

## Correction on Rapier

Earlier I said Rapier has no cloth. That was too strong. Rust Rapier's docs list "ropes, cloth, and deformable solids" as a feature and the repo already enables the `fem` feature. But I found no documented cloth solver or usage guide, and the JS/WASM wrappers do not expose soft bodies. Not a safe base for cross-platform cloth. Keep Rapier for rigid bodies if wanted; use Jolt for cloth.

## Pipeline

1. Player or creator describes a garment (text/image).
2. Design2GarmentCode (or ChatGarment) returns GarmentCode parameters / pattern JSON.
3. PyGarment builds 2D panels + seams, sized to the chosen Anny body.
4. Offline drape (Warp) gives a 3D mesh with UVs; cache the result.
5. Export GLB: garment mesh + skin weights + per-vertex pin weights (which vertices follow the body, which swing free).
6. Runtime per platform:
   - High/mid devices: Jolt soft body, skinned to the character (skinning constraints), collides with the body proxy capsules.
   - Low-end/mobile budget tier: baked cloth animation, or skinned-only (no sim) for tight clothes.
7. Interactions (wind, grab, tear): Jolt forces and constraint breaking on the same soft body.

## Platform matrix

| Platform | Authoring/drape | Runtime cloth | Fallback |
|---|---|---|---|
| Web | server | Jolt WASM (multithread build where available) | baked |
| Android/iOS | server | Jolt native, small vertex budget | baked / skinned-only |
| PC | server | Jolt native | n/a |
| Console | server | Jolt native (proven on console titles) | n/a |

## What is still glue code (honest)

- Nothing off the shelf does text to garment to simulation end to end. The glue is the exporter (pattern mesh to GLB with pin weights) and a thin runtime wrapper. Days, not months.
- Jolt Rust bindings are young: `rolt` is partial and `joltc-sys` is unsafe-level; soft-body coverage must be confirmed in the first spike. If gaps appear, call the C API (JoltC) directly.
- Jolt soft bodies run on the CPU: budget vertices per platform (mobile low hundreds per garment; desktop thousands).
- AI pattern models are research code: expect to pin versions, run on a GPU server, and add a validity check (GarmentCode keeps patterns valid by construction, which is why it is the target format).
- Unverified items to check before shipping: Anny license terms, licenses of ChatGarment/GarmentDiffusion/Design2GarmentCode weights, Jolt soft-body exposure in the Rust bindings.

## Replace vs keep

`sailor-engine/engine-core/src/cloth.rs` and `wardrobe.rs` (custom PBD panels, SDF-fitted procedural garments) become unnecessary once the spike passes. Keep them only until the Jolt path matches them.

## First spike (smallest proof)

1. Generate one hoodie via PyGarment on an Anny body, drape, export GLB.
2. Load in a web page with Jolt WASM, skin to a walking character, confirm cloth swings and collides.
3. Same GLB in the Rust engine through `joltc-sys`.
4. Measure frame time on a mid Android phone; set the vertex budget.
