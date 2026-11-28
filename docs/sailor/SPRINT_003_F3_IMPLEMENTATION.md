# Sprint 003 — F3 Universal Articulation & Deformation Intelligence

**Working branch:** \`feat/native-character-build-pipeline\`  
**Implementation status:** substantive deterministic F3 foundation integrated into the Rust character build path; frontier is **not fully solved**  
**Last implementation commit at time of writing:** \`a51fdd4d0602fadf0edeab6a2526f1a2f1c58a0b\`

## Executive result

F3 previously depended on the existing procedural skeleton compiler and the older skin-binding representation. This sprint adds a canonical, versioned articulation IR that represents more than a parented bone tree, derives an inspectable articulation hypothesis from the character's typed morphology, binds it back to the geometry bundle, adds separate constraint and continuum-deformation primitives, and persists pose/deformation validation evidence.

The new path is invoked by the existing \`articulate()\` stage. It does not replace the existing DQS/LBS runtime arrays; it stores the universal IR alongside them. Older geometry bundles remain deserializable because the new field is optional and defaults to \`None\`.

This is a real code integration, but it is not a claim that Sailor now discovers arbitrary anatomy from any raw mesh, or that a production neural rigging model / full-body physics solver is connected.

## Implemented

### 1. Canonical universal articulation IR

Added \`canon/articulation.rs\` and exposed it through \`canon/mod.rs\`.

The schema contains:
- articulated bodies and their semantic structure/geometry associations;
- one or more kinematic forests (one per independent root in the current compiler) and typed joints with axis units, limits, local frames and optional drives;
- a separate mechanical constraint graph for connections, welds, closed loops, gear/mimic relationships and other typed relationships;
- continuum systems for splines, curves, ribbons, cages, volumes and soft bodies;
- explicit movement capability state (supported, proposed, blocked or needs clarification);
- per-part deformation systems and explicit geometry-to-deformer bindings;
- selected and alternative articulation hypotheses with confidence, evidence and assumptions;
- inference/model provenance including checkpoint, code, data-rights and execution-state fields;
- validation metrics and per-pose, per-constraint and per-continuum evidence records.

IR validation checks identity/revision, finite transforms, unique IDs, exact kinematic root/joint coverage, graph/forest integrity, joint axes/units/limits, constraint references and frames, coupling references/axes, continuum indices and unique control-point IDs, deformation-system references, geometry bindings, capability references, hypothesis references, model rights provenance, and finite report/evidence metrics.

### 2. Geometry and graph integration

\`SailorCharacterGeometryBundle\` now has an optional \`articulation_ir\` field. Existing legacy articulation/skin arrays remain available to the renderer and exporters.

\`canon::cross_validate\` additionally verifies:
- matching character asset and graph revision hashes;
- geometry-source hash consistency after excluding the self-referential IR field;
- matching inference source hashes;
- joint names agree with the canonical character graph;
- body and geometry references resolve;
- geometry binding vertex indices are in range and cover the current production mesh;
- continuum and deformer geometry-part references resolve to bundle parts;
- each geometry binding references a deformer that explicitly declares that geometry part.

### 3. Deterministic articulation intelligence

Added \`articulate/intelligence.rs\`:
- analyzes semantic geometry parts (vertex/triangle counts, centroid, bounds and connected components), and emits pairwise AABB overlap/proximity/separation candidates linked back to articulated host structures;
- maps creator movement intent such as walking, flying, wing folding, grasping, slithering, tail flexion, jaw motion and swimming to typed movement-capability requests, requiring a minimum number of relevant joints before marking a capability supported;
- records selected and alternative articulation hypotheses rather than silently treating a guess as certainty;
- compiles the existing provisional skeleton into canonical articulated bodies, joints and kinematic forests;
- compiles mechanical connection/loop constraints separately from the kinematic parent forest, then projects generated rest-pose attachments and records per-constraint residuals;
- selects rigid, DQS, hybrid, spline, ribbon or prompt-conditioned XPBD tentacle deformation by semantic region;
- generates tail, wing and long-spine continuum control systems, plus an explicit soft-tentacle route when the prompt asks for tentacles/jellyfish/flexible appendages;
- binds semantic mesh-part vertices to their deformation systems;
- compiles separate kinematic forests for disconnected roots rather than treating a multi-root system as one parent chain;
- records joint sweep and continuum stress-pose measurements in the validation report.

The deterministic compiler currently uses Sailor's typed BodyPlan and provisional Skeleton as its primary articulation evidence. It is not yet an ML system that can infer all joints and constraints for an arbitrary unlabelled mesh.

### 4. Executable deformation and constraint primitives

Added \`articulate/continuum.rs\`:
- curve/polyline deformation with arc-length mapping and minimal tangent rotation, transporting surface offsets along a changing tail/spine/guide curve;
- a compliance-aware distance-chain solver with pinned/inverse-mass control points, intended for flexible guide systems.

Added \`articulate/constraints.rs\`:
- translation-level local-anchor projection for two-body connect/weld/closed-loop constraints;
- affine joint coupling evaluation with clamping to dependent-joint limits;
- residual and unsatisfied-hard-constraint reporting.

The mechanical solver is intentionally bounded: it does **not** implement full angular rigid-body constraint impulses, contact friction, inertial integration, or a general-purpose 6-DOF dynamics solver. The generated attachment and closed-loop constraints are projected from the compiled rest-pose body transforms, with a residual recorded for each supported constraint. AABB relationships are only candidates, not proof of surface connectivity. Residuals across animated motion, angular impulses and contact are not yet validated.

### 5. Learned-model adapter and rights gate

Added \`articulate/model_adapters.rs\`:
- a versioned JSON stdin/stdout process boundary for external specialist models;
- strict asset, graph-hash, geometry-hash and output-validation checks;
- provenance capture for provider, model version, checkpoint digest, code/checkpoint license, rights and execution;
- registry records for TokenRig, Anymate, UniRig, Puppeteer, Rigel3D, RigMo, ACT and AniGen.

No external model checkpoint has been downloaded or run. Registry entries with unknown rights or no pinned checkpoint remain non-executable. TokenRig's repository code license is not treated as proof of checkpoint or dataset rights. The deterministic Sailor baseline is not represented as a learned model.

### 6. SG-003 gates

The existing SG-003 score adds explicit F3 gates:
- universal articulation IR validity;
- body/mesh binding coverage;
- explicit state for requested movement capabilities;
- continuum deformation stress samples;
- separation of mechanical constraints from kinematic forest structure;
- uncertainty/alternative hypothesis preservation;
- learned-model rights enforcement;
- persisted F3 validation report.

Existing thresholds are not relaxed. Pose fold, DQS retention, volume, weight partition, binding and continuum checks are reported. Failed quality checks remain attached to the generated IR as actionable evidence rather than causing the generated character and its diagnostics to be discarded.

## Tests added

- universal IR creation and reference validation;
- semantic geometry binding and mesh coverage;
- wing ribbon continuum generation and sampled deformation;
- alternative hypothesis retention;
- explicit movement capability mapping for a flying/folding/walking winged creature;
- flexible tentacles map to soft-body / XPBD continuum rather than ordinary skeletal arm deformation;
- multiple independent roots compile into separate kinematic forests;
- external model adapter blocks an unapproved model before process launch;
- curve deformation transports a surface offset;
- XPBD-style chain solver handles a feasible pinned-endpoint case and rejects invalid input;
- closed-loop point projection and affine gear/mimic coupling behavior;
- invalid gear/mimic limits and non-finite source coordinates are rejected.

Existing articulation and SG-003 pilot tests remain in place.

## Validation status

A GitHub Actions workflow was added at \`.github/workflows/sailor-engine-rust.yml\`. It runs \`cargo check --all-targets\` and \`cargo test\` for this branch/PR.

At the time of this report the run was **in progress**. No green result is claimed here. No local \`cargo\` or \`rustc\` build was available in the authoring environment, so this change must not be described as compiled or test-passing until the remote run completes and any failures are fixed.

## Remaining F3 blockers — do not mark F3 complete yet

1. **Arbitrary mesh articulation discovery:** current inference is driven by Sailor BodyPlan and existing provisional Skeleton. Raw-mesh joint discovery and learned model comparison have not been executed.
2. **Production skin weights:** current weights are the existing distance/graph-diffusion method, not a validated volumetric heat or bounded-biharmonic solve. Learned skin predictors are not installed.
3. **Full mechanical simulation:** current point-constraint solver is translation-level and validates generated links at rest pose; no generalized 6-DOF rigid-body solver, frictional contact, inertial dynamics or closed-loop residual validation over full motion sequences.
4. **Full continuum simulation:** spline/ribbon deformation and a distance-chain constraint solver are implemented, but not a volumetric FEM/XPBD soft-body, muscle, cloth, hair or feather simulation system.
5. **Anatomical fidelity:** shoulder limits still need per-morphology calibration; procedural face targets and closed-surface mouth limitations from the previous SG-003 report remain.
6. **Animator and DCC review:** no Blender/other DCC round-trip, expert animator review, or visual deformation review has been performed for this new F3 path.
7. **Benchmark result:** the expanded SG-003 suite and all six pilot archetypes must execute on CI. Any newly failing gate must be debugged without lowering the existing thresholds.

## Completion rule

F3 can only be called complete after the code compiles, the expanded SG-003 benchmark passes for all required pilot morphologies (or failures are explicitly resolved under approved acceptance criteria), arbitrary-mesh/articulation discovery has been evaluated, the dynamic constraint and continuum solvers have measured residuals, and the resulting rigs/geometry are reviewed in actual DCC and animation workflows. The deterministic IR and initial solvers in this sprint are the foundation for those remaining tasks, not a substitute for them.
