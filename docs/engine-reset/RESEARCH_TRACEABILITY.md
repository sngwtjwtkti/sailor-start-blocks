# Research-to-Code Traceability

## Purpose and evidence rules

This document maps Sailor's character/engine research intentions to the source tree and benchmark reports currently available in the repository.

Status labels:
- **Implemented foundation** — source code exists and is called by at least one current engine path or test.
- **Implemented subsystem, incomplete integration** — meaningful code exists, but the full research workflow is not connected or generalized.
- **Prototype/approximation** — bounded approach exists; it is not the researched production capability.
- **Not connected / absent** — a named provider/model/tool or required capability is not available in the current Rust engine.
- **Not verified** — source or structural tests exist, but the real DCC, hardware, artist or production workflow was not executed.

A passing mechanical benchmark is evidence only for the gates it tests. It is not a visual-quality certificate.

## Sprint 002 — Character Production Graph, anatomy and geometry

**Research intent:** A persistent character-production representation connecting semantic morphology, anatomy, geometry, topology, sculpt/detail, deformation, rigging, appearance, simulation and motion. Identity and correspondence should survive conversion between representations.

**What exists:**
- canon/graph.rs defines SailorCharacterGraph with seven typed domains: morphology, kinematic, deformation, control, motion, appearance and simulation.
- canon/coords.rs, geometry_bundle.rs, ids.rs and rig_program.rs provide canonical support. The graph now carries additive appearance/surface and simulation subgraphs with independent content hashes; forge output populates surface nodes from actual triangle-part/material assignments and simulation nodes from actual dynamics bindings with typed kinematic anchors.
- forge/plan.rs supports upright, horizontal and axial layouts, segments, chains, morphologies and symmetry.
- forge/sdf.rs, mesher.rs, assemble.rs, normalize.rs and mesh_gen.rs provide procedural SDF/mesh construction.
- retopo/ contains edge-flow, remesh, repair, metrics, indexing and bake work.
- dcc/ contains half-edge mesh operations, editing, sculpting, remeshing, multires and boolean work.
- face_cage.rs, face_loops.rs and character_topology.rs provide bounded facial/quad-topology infrastructure. The forge now emits a head-local FaceTopology subasset for humanoid archetypes, including a base quad cage, closed eye/mouth rings, connected nasolabial/mandibular support paths, an explicit local origin and a canonical head-joint anchor. The bundle validator checks edge closure and index integrity. The base cage is kept distinct from the subdivided preview mesh so loop indices cannot silently point at the wrong vertex set.

**Remaining gap:**
- The graph now has first-class appearance/surface and simulation domains. Actual material assignments and existing rig-anchored dynamics populate those domains. A separate production correspondence graph links outputs by stable IDs and hashes. Persistent correspondence across true UV sets, groom, garments and baked solver caches remains incomplete.
- Current human character construction remains parameterized/procedural and SDF-led. It is not yet a complete anatomy-aware sculpt/patch system for arbitrary identities and morphologies.
- character_topology.rs explicitly says it is not a completed anatomical full-face retopologizer; its current quad infrastructure is used for bounded optical/iris structures.
- roadmap.md still says generators are not yet driven through DCC operations; exact booleans, multi-segment bevels and UV unwrap are open.
- The full face/body source shapes and their anatomy are not accepted at studio quality.

## SG-001 — Procedural structure generation

**Report:** 78/78 gates passed across six pilots: stylized humanoid, realistic human, quadruped, winged creature, robot mech and serpentine.

**What this proves:** the reported pilots pass structural checks such as canonical validity, watertightness, orientation, scale, part coverage, morphology counts, bilateral symmetry, rig solvability and face-bed presence.

**Explicit limitations:** gates do not test artistic quality/reference likeness; text-to-3D route A has no connected model; concept-image route B has no connected image generator; meshes are triangle isosurfaces rather than production quads; UVs are cylindrical-projection placeholders.

**Conclusion:** structural procedural generation exists; a professional prompt-to-production asset generator does not yet exist.

## SG-002 — Retopology and surface topology

**Report:** 74/88 gates passed; 14 gates did not pass.

The cited humanoid pilot reports 0/6 closed encircling joint loops and 0/3 closed eye/mouth guide rings. Source shapes remain Phase 2 mannequin forms. Detail baking uses a cage-less closest-point process on a per-quad tile atlas, not a packed artist UV unwrap. The benchmark measures closure, quads, poles, edge flow, density and bake error—not artistic quality.

**Conclusion:** substantial topology machinery exists; production face loops, joint topology, UVs and anatomy-aware deformation topology remain incomplete.

## SG-003 — Articulation, skinning and facial deformation

**Report:** 107/109 gates passed.

**What exists:** skeleton, deformation and weight systems; body/face skeleton construction and joint ownership; dual-quaternion skinning; facial channels, sparse targets, corrective combinations and per-part export.

**New implementation:** humanoid shoulder joints no longer inherit a symmetric ±2.6 rad ball range. They now use asymmetric flexion/extension, axial-rotation and abduction/adduction limits; the abduction axis is mirrored between left and right shoulders. The rig evaluator clamps local rotations against each skeleton joint's declared ordered DOF axes and angular limits, including world-transform composition. Tests cover mirrored shoulder ranges, the elbow's independent hinge contract, and single-/multi-axis rotation clamping.

**Limit source and modeling choice:** the configured shoulder envelope is an approximate adult rig design envelope informed by NASA OCHMO-STD-100.1A Appendix A (forward elevation 170°–180°, abduction 170°–180°, adduction 30°–40°, extension 50°–60°, axial rotation ranges vary with position) and population-based active-ROM measurements (mean flexion around 157°–162°, abduction around 148°–152°). The engine maps these motions onto its current three-axis joint representation; it does not model scapular motion separately. See https://www.nasa.gov/wp-content/uploads/2023/04/ochmo-std-100.1a.pdf and https://pmc.ncbi.nlm.nih.gov/articles/PMC7549223/.

**Remaining gap:** benchmark history still records 3.1–3.5% joint-band skin folding against a 2% gate. The new shoulder bounds are not yet benchmarked; rotation clamping does not itself preserve skin volume or replace a full pose sweep. Learned rig predictors are not connected. Facial shapes remain procedural rather than a complete authored/sculpted corrective library. Mechanical face controls do not prove production facial performance.

## Sprint 004 / SG-004 — Autonomous professional control-rig generation

**Research intent:** SailorControlRigIR/compiler, modular animator controls, FK/IK, pole vectors, foot roll, space switching, twist, spline/wing/tail components, facial controls, deterministic solving, baking and DCC/interchange export.

**What exists:** canon/rig_program.rs; rig/metarig.rs; rig/solve.rs; rig/eval.rs; rig/bake.rs; rig/export.rs. Compiler components include root, FK, limb IK/FK, spline, wing, twist, jaw, look, facial, loop and spring components.

**Report:** 123/123 mechanics gates passed.

**Remaining gap:** joint DOF limits are not enforced inside IK; toe joints are absent from pilot body plans; spline tip tracking is approximate; USD/Blender export was structurally checked as text, not executed in Blender; Rigify tags are reference metadata only; gates measure mechanics/interchange, not animator usability or control feel.

**Conclusion:** one of the strongest engineering foundations, but not yet a validated professional rigging product.

## Sprint 005 / SG-005 — Universal character animation intelligence

**Research intent:** SailorMotionIR, semantic action graphs, morphology-aware motion, learned motion priors, context/contact/environment awareness, layers, transitions, curve editing and editable exports.

**What exists:** motion/action.rs, synth.rs, layers.rs, rigmap.rs, physics.rs; rig evaluation; fixed-timestep simulation; curve reduction/editing; GLTF clip export. SG-005 reports 227/227 mechanical gates passed.

**Critical absence:** motion/priors.rs explicitly returns Unavailable for JCA, ARDY and GenRA because neither weights nor an inference runtime are connected. SG-005 reports the procedural synthesizer as the actual route. The benchmark describes physics as kinematic/ballistic rather than full-body torque simulation. Foot locks, root obstacle steering and crossfades do not constitute full navigation, full-body dynamics or professional acting. Gates measure mechanical plausibility and determinism, not acting quality, timing taste or appeal.

**Conclusion:** procedural action and rig-conditioned mechanics are implemented; researched learned motion intelligence is not integrated.

## Sprint 006 — Universal character dynamics and simulation

**Research intent:** a solver architecture for rigid bodies, articulated bodies, contact, soft tissue, cloth, hair/fur/feathers, collisions, caches and controllable simulation.

**What exists:** sim.rs contains a fixed 1/60 s simulation clock, game-world collision and simulation systems. motion/physics.rs contains centre-of-mass/support-polygon helpers. cloth.rs contains pattern panels, seams and a position-based cloth solver with stretch/shear/bend constraints, gravity and body-SDF collision. It now bakes fixed-rate, fixed-substep caches containing topology hashes, positions and velocities; canonical bundle validation and time interpolation preserve the vertex correspondence. wardrobe.rs constructs separate procedural garments over the body.

**Remaining gap:** this is a useful cloth solver and kinematic game simulation foundation, not a complete character-dynamics stack. The cache API is available but the main character forge does not yet generate fitted garments and bake their caches end-to-end. No evidence yet of full-body torque-driven dynamics, muscle/tissue FEM/VBD, production-scale robust self-collision, calibrated parameterization or universal hair dynamics. Relationship between cloth simulation, garment patterns, wardrobe geometry and character export needs end-to-end validation.

## Sprint 007 — Universal character appearance and surface intelligence

**Research intent:** Appearance IR, physically-based surface description, material/shader compilation, skin/eyes/hair/fur/scales/feathers/fabric specializations, texture generation and stateful appearance.

**What exists:** material.rs and shader.wgsl implement the material/PBR foundation; character_shading.rs provides a curvature/diffusion lookup approximation; subsurface.rs and subsurface.wgsl implement depth/material-aware screen-space diffusion; skin_micro.rs supplies micro-relief; character.rs and character_groom.rs generate guide/strand geometry and groom controls; hair uses fibre-oriented R/TT/TRT approximations; corneal/iris geometry/refraction work is present; wardrobe.rs generates fitted garments and cloth.rs supplies a separate panel/seam solver. The humanoid forge now emits the same deterministic head-local groom guide curves used by groom.json into a versioned GroomSystem subasset, including anchor joint, local origin, style, tone and settings; child-fibre geometry and rendered strand integration remain separate.

**Remaining gap:** skin transport is approximate and procedural-thickness-based, not measured multilayer/path-traced skin. Hair still has coarse/sparse clump boundaries; no complete production strand self-shadowing/multiple scattering, collision-aware dynamics and groom LOD is accepted. Eye placement/highlights/refraction remain unfinished. No universal artist-grade groom authoring, production garment pattern/fit workflow or validated MaterialX/OpenPBR interoperability pipeline is demonstrated. The visual docs explicitly say realistic-labelled output is not photorealistic and remains below studio references.

## Rendering / presentation workstream

**What exists:** wgpu renderer, GGX PBR foundation, procedural environment lighting, HDR/ACES, directional PCF shadows, GPU skinning, SSAO, bloom/tone mapping and software-Vulkan screenshot path.

**Remaining gap:** current evidence uses Mesa lavapipe software Vulkan; physical GPU compatibility/performance, frame-time, memory, thermal behavior, temporal stability and professional lookdev are not accepted. The Rust executable is an interactive winit demo/headless capture tool, not a renderer service exposed to Sailor creators.

## Research-derived acceptance gates

`canon/quality.rs` encodes G1 Geometry, G2 Topology, G3 Anatomy, G4 Surface, G5 Rigging, G6 Deformation, G7 Facial, G8 Simulation and G9 Interoperability. Each gate lists the required metric families and requires visual/artist review. Numeric limits are intentionally not hardcoded because the recovered research specified that thresholds must be explicit and benchmark-specific but did not provide validated numeric values. A gate can only be accepted when every required metric has an approved-profile threshold, the observation is in bounds, and visual review is approved. The production graph currently marks all nine gates NotRun until such evidence is attached.

## What benchmark numbers mean

| Benchmark | Result | What it proves | What it does not prove |
|---|---:|---|---|
| SG-001 | 78/78 | Structural procedural pilot generation | Text-to-3D, concept-to-3D, anatomy or artistic fidelity |
| SG-002 | 74/88 | Significant remesh/topology/bake capability | Correct anatomy, completed loops, production UVs or animation-ready topology |
| SG-003 | 107/109 | Most tested articulation/deformation gates | Full clean deformation for all poses/identities |
| SG-004 | 123/123 | Rig compiler mechanics and structural exports | Actual Blender import, animator usability or acting quality |
| SG-005 | 227/227 | Procedural motion mechanics and export checks | Learned motion models, full-body dynamics, navigation or performance quality |

The reported green gates must not be combined into a claim that the full character pipeline is complete.

## Highest-impact remaining blockers

1. Complete the canonical production graph with appearance/surface and simulation domains plus durable typed correspondence for meshes, UVs, groom, garments, solver caches, rigs and motion.
2. Improve primary anatomy before downstream detail work; mannequin/SDF face limitations propagate through the pipeline.
3. Complete anatomical topology and UVs: real eye/mouth/joint loops, production unwrap/packing, feature preservation and sculpt/detail transfer.
4. Fix deformation correctness: anatomical joint limits, muscle/volume preservation, facial correctives and DCC round-trip.
5. Improve reference-matched skin, eyes, groom, clothing and garment fit.
6. Integrate full-body dynamics and reliable garment/hair/tissue solvers.
7. Connect licensed learned models/inference runtimes to typed IRs with editable/deterministic validation.
8. Build the artist-facing inspection/edit/iteration/DCC/versioning workflow.
9. Verify on hardware GPUs and target platforms.
10. Integrate a Rust worker/API with Sailor's queue, progress, billing, storage, preview and publishing.

## Evidence sources

Repository roadmap.md and AGENTS.md; SG-001 through SG-005 reports supplied 27 November 2026; CHARACTER-FOUNDATIONS.md; CHARACTER-HAIR-OPTICS.md; and Rust source under canon/, forge/, dcc/, retopo/, articulate/, rig/, motion/, character*, wardrobe.rs, cloth.rs, material.rs, subsurface.rs, renderer.rs, sim.rs and export.rs.

The full original research dossiers are not all present as standalone source documents in this repository snapshot. Where this matrix restates earlier research intent, it preserves the sprint definitions available in the project research history. It is not a fresh revalidation of every cited paper or model.
