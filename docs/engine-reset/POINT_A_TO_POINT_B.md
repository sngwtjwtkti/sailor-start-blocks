# Sailor — Point A to Point B

## Point A: verified current state

- A standalone Rust/wgpu/winit engine exists.
- The canonical character graph has five domains: morphology, kinematic, deformation, control and motion.
- Procedural generation, SDF geometry, DCC tools, retopology, articulation, a rig compiler, procedural motion, material/shader systems, screen-space skin diffusion, groom, garment geometry, cloth and renderer code exist.
- SG-001 through SG-005 have substantial mechanical coverage, with SG-002 incomplete and all five reports explicitly limited in what they prove.
- The Rust engine is not yet the platform's active build worker.
- The old Node worker and Studio/Sailor3D/Three.js source still exist for migration/testing but are disabled for new jobs; Godot playback compatibility is retained for historical published games.
- Visual acceptance remains open; hardware-GPU validation is not established.

## Point B: intended outcome

A creator can describe an original character and receive an editable, production-usable asset package that:
- preserves a coherent canonical identity and correspondence through anatomy, geometry, topology, UVs, appearance, groom, garments, rig, simulation and motion;
- has convincing primary anatomy and silhouette, not merely manifold/procedural geometry;
- includes production topology/UVs and reliable deformation;
- has convincing eyes, skin, hair and clothing under controlled professional lighting;
- has a useful animator-facing rig and natural motion;
- exports and round-trips through real DCC/runtime tools;
- is reproducible, versioned, inspectable and testable;
- can be generated through Sailor's real creator/build platform with transparent progress, metering, checkpoints and artifact delivery.

This is a product target, not a claim that all components can be guaranteed by one model or one renderer.

## Execution sequence

### 0. Reset and preserve
- Retire Godot from new build compilation/publishing.
- Keep already-published Godot game playback as compatibility only until game retention/migration is decided.
- Preserve accounts, games, game_versions, billing, credits, metering, domains, hosting and Storage.
- Mark the Node worker, GameProject/Studio adapter, Sailor3D sprite renderer and legacy HTML assembler as legacy migration infrastructure. Do not add new foundational features to them.
- Add architecture/traceability docs and a clean branch baseline.

**Gate:** build/test the web app and the remaining legacy compatibility paths. No production deployment in this phase.

### 1. Prove the Rust build and capture harness
- Pin Rust toolchain, dependencies, rendering backend and deterministic headless capture settings.
- Produce reproducible front/profile/three-quarter/head close-up/full-body views.
- Add a true fixture-driven test harness for identity, geometry, materials, groom and poses.
- Separate software-raster/render verification from physical GPU verification.

**Gate:** repeatable capture artifacts and clean Rust test suite on CI; hardware capture performed on named hardware before performance claims.

### 2. Close the canonical production graph
- Extend the canonical graph to model surface/appearance and simulation domains.
- Give every geometry, UV, texture, groom, garment, rig, motion clip and simulation cache a stable typed ID and version.
- Add explicit correspondence maps and invalidation rules when upstream anatomy changes.
- Define deterministic graph migrations and provenance.

**Gate:** graph validation rejects dangling IDs or incorrect domain references; modifying anatomy deterministically identifies dependent artifacts for rebuild.

### 3. Fix primary anatomy and identity
- Build facial/body landmarks and anatomical primitives/patches.
- Replace the limiting full-face polar/star-SDF-only workflow with an anatomy-aware hybrid surface construction that preserves stable feature loops and correspondences.
- Build eye/lid/nose/mouth/jaw/ear regions as coherent topology, not decorative overlapping pieces.
- Support identities and morphologies without relying on one narrow human parameter space.
- Use professional reference sets and multi-view fitting.

**Gate:** blind multi-view review of realistic and stylized hero characters; reviewers reject no obvious facial/body form errors; metrics for landmark, silhouette and volume consistency.

### 4. Production topology, UVs and sculpt/detail
- Finish lattice/field-guided or patch-based quad topology with explicit joint and facial loops.
- Create production UV unwrap/packing with seam and texel-density controls.
- Add sculpt/detail baking with cages/correspondence, displacement/normal/AO and seam validation.
- Preserve hard-surface features.

**Gate:** no open required loops; bounded non-manifold/pole/valence distribution; UV coverage/overlap/texel-density gate; measured bake error; actual DCC import.

### 5. Deformation and animator controls
- Fix shoulder/arm joint limits and joint-band folds.
- Build corrective shapes for facial and body ranges.
- Validate the full control rig in Blender with animator review, not just a text-generated script.
- Add toe joints and anatomical DOF/limit enforcement.
- Prove forward/backward evaluation and deterministic bake in an actual DCC.

**Gate:** pose sweep passes deformation limits; human animation review; Blender import/script execution and export round-trip tests.

### 6. Appearance and grooming
- Calibrate skin and eye appearance under multiple lighting environments.
- Improve skin transport and thickness, eye readability, wet lines, refraction and highlights.
- Improve groom authoring, density, silhouette, clumping, flyaways, self-shadowing and LOD.
- Connect wardrobe patterns, fit/ease and cloth simulation to the character graph.
- Add surface-state/material authoring and interoperable materials.

**Gate:** multi-view close-up and full-body reference review; no severe waxy skin, eye artifacts, visible coarse hair caps, garment intersections or unfit silhouettes.

### 7. Simulation and motion intelligence
- Move beyond kinematic profiles into a staged articulated dynamics/contact architecture.
- Integrate cloth, body, hair and secondary-motion solvers with stable caches and editability.
- Connect learned motion-prior adapters only when actual weights/runtime/licenses are present.
- Compare learned proposals with procedural fallback; validate the final motion through contact/deformation solvers.
- Add acting/performance timing and animator controls.

**Gate:** benchmark reports name the active route (learned or procedural); no fake AI status; contact, energy/penetration and visual acting gates; reproducible cache.

### 8. Rendering and hardware validation
- Improve lighting, environment, shadows, skin/hair response, temporal stability and tone mapping.
- Establish reference-calibrated lighting and camera presets.
- Run on physical GPUs and target devices with frame time, memory, thermal and stability capture.

**Gate:** captured, reviewable outputs meet visual targets; hardware matrix results are recorded; no substitution of lavapipe for GPU evidence.

### 9. Connect Rust to Sailor
- Define a Rust engine worker API and versioned job contract.
- Bridge the existing Supabase queue/billing/checkpoint protocol to a Rust service without exposing service-role credentials to clients.
- Support cancellation, progress, logs, idempotent jobs, artifact checksums and version pinning.
- Add character asset preview, artifact versions and DCC export to creator UI.
- Only after the Rust path passes end-to-end, remove the remaining legacy Node/Studio/Sailor3D generation path.

**Gate:** prompt → canonical character spec → Rust generation → visual review → editable export → creator preview → persisted artifact, with no old engine runtime in the new path.

## First vertical slice

Do not expand to every creature type or every simulation solver at once. First complete one realistic adult human hero character, with:
- front, profile and three-quarter shape acceptance;
- eye/nose/mouth/jaw/ear anatomy and facial expression;
- scalp/groom and one production hairstyle;
- body proportions and one fitted outfit;
- complete topology/UV/material/rig;
- idle, walk, turn, run, jump and a facial acting clip;
- Blender round-trip and GLTF export;
- multi-light renders on software and hardware paths.

Once that slice is genuinely good and repeatable, widen the morphology matrix to stylized, quadruped, winged and mechanical characters. The universal claim must be demonstrated across morphology families, not inferred from one human result.
