# Sailor Rust Engine — Current State and Boundary

## What it is

The current standalone Rust package is sailor-engine/engine-core. Cargo identifies it as an engine-core 0.1.0 binary using Rust 2021, wgpu 24, winit 0.30, glam, serde, gltf import, image/png and sha2.

Its main entry point describes itself as a window, input, fixed-step simulation and rendering application. cargo run opens a playable demo; a screenshot argument renders headless. It is not currently an HTTP service or a production creator-worker.

## Existing architecture evidence

### Character and canonical data
- canon/graph.rs defines SailorCharacterGraph with five typed domains: morphology, kinematic, deformation, control and motion.
- forge/plan.rs derives segments/chains for upright, horizontal and axial forms.
- forge/sdf.rs, mesher.rs, assemble.rs and normalize.rs produce geometry from procedural plans.
- character.rs builds parameterized faces, eyes, corneas, hair, strands, face controls and exports.
- character_anatomy.rs builds oral parts; character_face_rig.rs handles identity-bound sparse facial targets and per-part export.
- character_topology.rs provides validated quad cages and subdivision primitives, but its own module documentation says it is not a completed full-face anatomical retopologizer.

### DCC and retopology
- dcc/ contains half-edge mesh operations, editing operations, sculpting, remeshing, multires and boolean work.
- retopo/ contains edge-flow, remesh, repair, metrics, index and bake modules.
- roadmap.md explicitly leaves generator-to-DCC integration, exact booleans, rounded bevel profiles and UV unwrap open.

### Articulation and rig
- articulate/ contains skeleton, deformation, weights and SG-003 work.
- rig/ contains metarig, solver, evaluator, bake and export code.
- SG-004 reports 123/123 mechanical gates, with the limitations in RESEARCH_TRACEABILITY.md.

### Motion and simulation
- motion/ contains action, layers, rig mapping, procedural synth, physics helpers and prior-adapter slots.
- motion/priors.rs explicitly reports unavailable status for JCA, ARDY and GenRA.
- sim.rs is a fixed-step 60 Hz game-world simulation.
- cloth.rs implements a position-based pattern-panel/seam solver; this is not equivalent to complete soft-body/tissue/character dynamics.

### Appearance and renderer
- character_groom.rs and character.rs construct guide/strand hair.
- character_shading.rs, skin_micro.rs, subsurface.rs and WGSL files provide approximations and a screen-space diffusion implementation.
- material.rs, shader.wgsl, lighting.rs, renderer.rs and tonemap.wgsl provide the graphics foundation.
- CHARACTER-FOUNDATIONS.md and CHARACTER-HAIR-OPTICS.md explicitly state the remaining visual-quality gaps.

### Export and asset handling
- export.rs creates deterministic, checksummed bundles for desktop/web/mobile targets.
- rig/export.rs handles character interchange paths including glTF/USD-oriented exports.
- asset_loader.rs exists, but main.rs marks it allow(dead_code); its existence is not proof of a complete production asset ingestion pipeline.
- monetization.rs exists, but main.rs marks it allow(dead_code); it is not the Sailor platform commerce integration.

## What is not yet connected

1. No HTTP/server API or worker protocol in this Rust package.
2. An optional queue consumer now calls the isolated character-asset claim, heartbeat, completion and failure RPCs; it is default-off, untested against staging, and does not replace the existing game-build queue.
3. No canonical project adapter from the current creator app to a Rust scene/character job.
4. No creator-facing editor/preview flow connected to this executable.
5. No connected learned motion priors or in-engine external character-generation provider.
6. No production GPU/CI/device performance benchmark in the provided verification.
7. No automated Blender round-trip proof for the generated rig exports.
8. No complete versioned asset/appearance/simulation graph connecting all workstreams.

## Important implementation boundary

The Rust engine is the target technical foundation, but it is currently a standalone interactive demo/headless-render binary. The Node worker and platform queue still exist, but the branch adds a default-off guard that pauses new jobs before claim/metering. The old Studio generation source remains only as a test/migration fallback; it is not an active production path. The Rust worker now contains the opt-in character-asset queue adapter; the database migration remains unapplied and the creator app is not connected to it.

## Local verification status for this work session

The available execution container has Node.js but no cargo, rustc, nix, Blender or Godot binary. Therefore Rust tests/builds and real DCC/hardware rendering cannot be run in this session. Do not describe them as executed.
