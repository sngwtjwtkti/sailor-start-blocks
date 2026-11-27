# Seven Frontier Workstreams — implementation ledger

Date: 2026-11-27  
Authority: \`docs/engine-reset/RESEARCH_TRACEABILITY.md\`, \`docs/engine-reset/POINT_A_TO_POINT_B.md\`, \`roadmap.md\`, SG-001–SG-005 and the character quality reports.

This grouping consolidates the project’s seven frontier workstreams. It does not imply that research alone solved the engineering problems. Each row separates source code already present from capabilities that still lack implementation or proof.

| Frontier | Existing implementation | Still required for acceptance |
|---|---|---|
| 1. Canonical production graph and correspondence | Seven typed domains: morphology, kinematic, deformation, control, motion, appearance and simulation. Actual mesh triangle-to-part/material assignments populate surface nodes; real dynamics bindings populate simulation nodes with typed rig anchors. Independent hashes, plus a production-graph sidecar with stable artifact IDs, dependency edges, DAG validation, build order and invalidation. | Persistent correspondence across true UVs, groom, garments and solver caches; migration of graph extensions. The canonical bundle now supports validated topology-bound simulation caches, and the cloth solver can bake deterministic position/velocity samples. |
| 2. Anatomy, DCC construction and production topology | SDF-led procedural anatomy; half-edge DCC operations, sculpting, dynamic topology, multires, field remeshing, semantic edge-flow and detail baking. The forge now emits a head-local anatomical quad cage with explicit concentric eye/mouth loops and connected support paths, anchored to the canonical head joint; cage/loop indices are preserved separately from subdivision output. SG-001: 78/78. | This is an integrated head-local subasset, not yet welded into the body mesh or fully deformed with it. Drive generators through DCC ops; complete joint loops; preserve hard-surface features; exact booleans; real UV unwrap/packing; close SG-002's 14 failures (74/88). |
| 3. Deformation and animator-grade rigging | Skeleton, dual-quaternion weights, facial channels/correctives, modular FK/IK metarig, spline/tail/wing/jaw/look controls, baking and structural interchange exports. Added asymmetric, mirrored humanoid shoulder DOFs (−60° extension/+170° flexion, ±90° axial rotation, −40° adduction/+170° abduction), plus evaluator-level clamping and mirrored shoulder/elbow regression tests. SG-003: 107/109; SG-004: 123/123 mechanics. | Validate the new shoulder envelope in CI and full SG-003 pose sweeps; implement volume-preserving joint correctives if folds remain; add toes; reduce joint-band folding below the 2% gate; create authored facial/body correctives; execute Blender import/export round-trips and animator review. |
| 4. Motion intelligence | Typed action phases, rig mapping, procedural synthesis, layers, contact helpers, curve reduction and GLTF clip export. SG-005: 227/227 procedural mechanics. | JCA, ARDY and GenRA are not connected: no licensed weights or inference runtime. Add only with licensing, reproducible runtime, typed adapters, deterministic QA and procedural comparison; improve full-body contact, replanting, navigation and acting quality. |
| 5. Dynamics and simulation | Fixed-step simulation, kinematic/ballistic helpers, pattern-panel cloth with stretch/shear/bend and body-SDF collision, secondary spring controls, and a deterministic cloth-cache bake API. Cache frames preserve vertex order, topology hash, positions and velocities; canonical bundle validation and interpolation are implemented. | Articulated torque/contact dynamics, robust self-collision, tissue/soft-body, production cloth/hair dynamics, calibrated parameters and actual cache production/consumption in the main forge/creator workflow. |
| 6. Appearance, grooming and wardrobe | PBR/HDR foundation; screen-space skin diffusion; procedural thickness; corneal depth refraction; fibre-oriented hair response; guide/strand geometry; separate garments and cloth solver. The humanoid forge now emits a head-local canonical GroomSystem guide field with style, tone, anchor joint and validated groom settings. | Child-fibre generation in the canonical asset, production hair-strand rendering, stable scalp/strand attachment, strand self-shadowing/multiple scattering/LOD, artist-authored grooming, fitted pattern garments, interoperable materials and physical-GPU visual/performance validation. |
| 7. Artist workflow, runtime, platform and release | Headless character CLI; versioned character bundle; authenticated Axum service; opt-in queue adapter; isolated SQL migration source; software-Vulkan CI/capture. | Staging DB/RLS/advisor proof; deployed approved worker release; creator UI/preview/download/versions; real Blender round-trip; complete playable-game project/compiler/runtime/export; target-device/hardware QA; production integration and rollback plan. |

## Newly implemented on this branch

The Rust worker now has an optional queue consumer for the separate character-asset job domain. The canonical character graph now includes first-class appearance and simulation subgraphs populated from real material assignments and dynamics bindings. The character CLI also emits and validates a production correspondence graph that links canonical source graph, bundle, mesh, cage, face topology, detail maps, articulation, rig, procedural motion and exports by stable IDs and hashes, and marks missing systems explicitly. It supports topological rebuild ordering and downstream invalidation closure. It:
- upserts the worker identity/release heartbeat;
- uses the atomic claim RPC and shared generation semaphore;
- renews the job lease every 30 seconds and kills the engine child on cancellation;
- stops when lease ownership cannot be renewed;
- validates the versioned character bundle and hashes exact bytes with SHA-256;
- uploads to the private \`character-assets\` bucket without overwrite;
- verifies a pre-existing object hash before reusing it after a retry;
- calls the database completion/failure RPCs with measured engine time and an operator-configured infrastructure cost rate.

The queue remains disabled unless \`SAILOR_ENGINE_QUEUE_ENABLED\` is explicitly true. It requires a configured Supabase service-role key, approved release identifier and positive measured cost rate. The migration has not been applied, so there is no active queue against the live project. No customer pricing has been invented or activated.

## Hard blockers not fabricated by code

- No JCA, ARDY or GenRA model weights/runtime/license are in the source tree. A stub or procedural fallback must never be labelled learned AI.
- No physical GPU or target-device evidence has been recorded; lavapipe is software Vulkan.
- No staging Supabase schema is available in this branch's test environment; production schema has not been changed.
- There is no complete game compiler or creator-to-playable-game pipeline in the Rust core.
- SG-002 and SG-003 are not green; SG-004/005 are mechanics-only evidence, not artistic acceptance.

## ## G1–G9 acceptance registry

`canon/quality.rs` now defines the nine research gates—Geometry, Topology, Anatomy, Surface, Rigging, Deformation, Facial, Simulation and Interoperability—with required metric names. Evaluations require an approved benchmark profile to supply numeric thresholds and an explicit visual/artist review; the registry deliberately invents no threshold values. The production graph emits each gate as `NotRun` until measured evidence and review are supplied.

## Release rule

A frontier is accepted only when engineering correctness, an editable end-to-end production workflow, and artistic/target-platform review all pass independently. Research notes, interfaces, green unit tests, software renders, or a successful single CLI run are not substitutes for those gates.
