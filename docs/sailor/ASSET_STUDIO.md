# Sailor asset studio: how every asset is made, kept and reused

Goal: a prompt becomes a game in any visual style. Nobody rebuilds a skateboard: the library has one skateboard, and the style decides how it looks.
Rule: nothing enters a game that did not pass through this studio.

## 1. What the industry does (research summary)
- Modular kits: a few dozen reusable pieces on a snap grid, built from a blockout that checks scale first, then textured with tileable materials and trim sheets.
- One master material per surface family, with many instances that only change parameters. Kits ship with a skin/material-assignment system so the same mesh takes different materials.
- Placement is rules, not hand work: Horizon Zero Dawn places its world on the GPU from artist-written rules; Epic's City Sample takes a Houdini layout (street curves + zones for building type and height) and a rule processor places the assets.
- Art direction is itself a rule set: parameters that describe the space of allowed looks (EA SEED).
- Stylised and realistic share a physical material model; toon is a shading ramp or post-process on top. Style inconsistency is the biggest risk, solved with a style guide and master materials.
- Parametric materials (Substance-style) are tiny graphs that generate unlimited variants from a seed. CC0 PBR libraries (ambientCG) exist and tile seamlessly.

## 2. Sailor's pipeline: five layers

### Layer A: Asset (style-agnostic)
An asset is data, never a finished look:
- Geometry recipe with real-world size in metres and a pivot on the ground.
- Parts, each with a material ROLE (`deck`, `grip_tape`, `wheel_urethane`, `truck_metal`), never a concrete material.
- Sockets and snap points (where wheels attach, where a rail connects, door-frame openings).
- Collision shape and surface type (footstep, friction, sound).
- Lights and animated parts (glow roles, moving parts, wind response).
- Tags and meaning (`skate`, `street`, `sport`), variation knobs (length, wear, age), LOD levels, budgets.
- Version, author (which studio role made it), licence.

### Layer B: Material library
- Procedural material graphs: brick, concrete, asphalt, wood grain, painted metal, tile, fabric, leather, rubber, plaster, stone, bark, leaf, snow, ice, sand, mud, moss, rust, grime, wet. Each takes parameters (colour set, age, wetness, scale, seed) and outputs albedo, normal, height, roughness, metal, occlusion.
- Detail added in the shader, not stored: parallax depth, triplanar projection, anti-repeat blending, edge wear from curvature, dirt in crevices, wetness and snow from surface direction.
- Each material exists in a PHYSICAL version and a STYLISED version (same graph, different output stage).
- Third-party scans enter only through the asset kit, CC0 or compatible licence.

### Layer C: Style pack
A style maps every role to a material and chooses the look rules:
- shading model (physical, toon ramp, painterly, pixel), outline, palette, saturation, light bands;
- shape rules (proportion exaggeration, edge bevel size, detail density);
- lighting and atmosphere mood, post effects.
Swapping the style pack re-skins every asset in a game without touching geometry. Styles: realistic, stylised PBR, cartoon cel, painterly, low-poly flat, pixel-3D, noir, neon.

### Layer D: Kits and generators
- Kits: modular sets (street facade, park, forest, dungeon, ice, harbour) with snapping rules.
- Generators: terrain from landform recipes (ridge, canyon, dunes, terraces) with material layers and scattered rocks, debris and plants, so ground is never a coloured square; roads, rivers, city blocks, rooms and interiors from grammars.
- The model writes the world bible (theme vocabulary: what a place contains, density, zones). Generators place assets from the library by role and tag.

### Layer E: Renderer and quality gates
Lighting from every light source, reflections, volumetric atmosphere, weather, bloom and grading, plus automatic quality gates (section 4).

## 3. The studio workflow for every new asset
Each stage has a gate. A failed gate sends the asset back; nothing skips ahead.
1. Brief: purpose, real-world size, parts and roles, how it is used, which styles must work.
2. Blockout: primitives only; scale check against a human, a door, a car; silhouette read at 5 m, 20 m, 100 m.
3. Primary / secondary / tertiary forms: big shape, then structure and trim, then fine detail (screws, seams, wear).
4. Roles and UV or triplanar setup; every surface has a role.
5. Variation: knobs produce visibly different versions (age, damage, size, colourway); seeds are deterministic.
6. Technical: watertight mesh, LODs, collision, triangle budget by device, socket test.
7. Turntable review: render under 3 lights (sun, overcast, night with neon) in 3 styles (realistic, cartoon, low-poly).
8. Publish: versioned, tagged, searchable, with a preview sheet; the registry rejects duplicates.

## 4. Quality without a reference image
No reference exists for 99% of prompts, so the judge is reference-free:
- Measures on every render: black or blown-out area, contrast and value spread, edge density by depth band (near, mid, far), flat colour area, repeated pattern detection, palette harmony, lights and emissives present at night, silhouette readability of the player and objectives.
- Golden renders per asset category and style stored in the library; a change that makes a golden worse is rejected.
- The judge names the worst failure and the studio role responsible (layout, material, lighting, asset), and the fix runs there.
- A reference image, when a user gives one, is just one more input to the same judge.

## 5. Studio roles (how Claude works, in order)
Art director (world bible, style, palette) → level designer (layout, flow) → modeller (recipes) → material artist (graphs) → technical artist (LODs, budgets, shaders) → lighting artist (lights, atmosphere) → QA (gates, judge) → librarian (publish, tags, dedupe).

## 6. First vertical slice (proof of the whole idea)
Skate game, two styles from the same assets: skateboard (deck, grip, trucks, wheels), ramp, quarter pipe, rail, bench, bin, kerb, plus a skate park built by a layout grammar. Render realistic and cartoon from one asset set, with the ground made from landform + material layers, no flat colour. Then add one new asset family and prove it costs one asset, not one game.

## 7. Build order
1. Asset format with roles, sockets, collision, LOD; registry on disk.
2. Per-part material roles in the renderer (it already draws parts of one mesh with different materials).
3. Material graphs (10 first), physical + stylised outputs; toon shading ramp path.
4. Style packs and the style resolver.
5. Skate slice in two styles.
6. Light-from-emissives, reflections, atmosphere (renderer).
7. Terrain landforms with material layers, scatter and debris.
8. Reference-free judge, wired into every publish.
9. Kits and layout grammars, then the world bible from the model.
