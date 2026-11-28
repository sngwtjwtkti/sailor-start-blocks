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


### 4.1 Generalized-coordinate kinematics and skinning

The deformation evaluator now accepts one coordinate per declared DOF:
- Slider coordinates translate along the declared axis in metres.
- Free joints use three translations followed by three rotations.
- Rotational coordinates are radians, limits are clamped and invalid coordinate arrays fail.
- Joint-limit sweeps and combined action-pose checks use the same generalized-coordinate evaluator rather than applying every DOF as a quaternion.

The universal IR also stores per-vertex skinning weights per semantic geometry binding. Cross-validation checks full mesh coverage, exact agreement with the geometry binding's vertex set, known joint references, maximum influence counts and partition of unity.

The organic skinning path now applies cotangent-weighted graph diffusion followed by a bounded, projected biharmonic-energy refinement. Energy and iteration counts are retained in the weight report and SG-003 acceptance gates. The solver preserves each vertex's candidate-joint support, keeps weights non-negative and projects each vertex back to a sum of one.

### 5. Executable deformation and constraint primitives

Added \`articulate/continuum.rs\`:
- curve/polyline deformation with arc-length mapping and minimal tangent rotation, transporting surface offsets along a changing tail/spine/guide curve;
- a compliance-aware distance-chain solver with pinned/inverse-mass control points, intended for flexible guide systems.

Added \`articulate/constraints.rs\`:
- translation-level local-anchor projection for two-body connect/weld/closed-loop constraints;
- affine joint coupling evaluation with clamping to dependent-joint limits;
- residual and unsatisfied-hard-constraint reporting.

The mechanical solver is intentionally bounded: it does **not** implement full angular rigid-body constraint impulses, contact friction, inertial integration, or a general-purpose 6-DOF dynamics solver. The generated attachment and closed-loop constraints are projected from the compiled rest-pose body transforms, with a residual recorded for each supported constraint. AABB relationships are only candidates, not proof of surface connectivity. Residuals across animated motion, angular impulses and contact are not yet validated.

### 5.1 Dynamic rigid-body and FEM simulation

Added `articulate/physics.rs` using Rapier 3D:
- canonical articulated bodies become dynamic rigid bodies;
- semantic geometry bounds create per-body collision proxies;
- fixed, revolute, prismatic, spherical and free joints compile into Rapier impulse joints when their local axes are representable;
- selected weld, closed-loop and distance constraints compile into dynamic joints;
- the fixed-step simulation returns body transforms, linear/angular velocities and contact-pair counts;
- unsupported joint/constraint IDs are returned explicitly.

Flexible curve systems now optionally carry a tetrahedral volume proxy and a skinned surface mapping back to the exact production mesh vertices. The continuum compiler generates a swept tetrahedral volume from its centerline and cross-section radii; Rapier's corotational FEM solver can simulate this volume while the original production mesh is used as the skinned surface.

Important boundaries:
- FEM is used only when the continuum has a valid, positively oriented tetrahedral mesh and a source geometry hash matching the bundle. A triangle-only surface is rejected as insufficient volume data.
- The current tetrahedralization is a deterministic swept-volume proxy for chains/tubes, not a general-purpose tetrahedralization of arbitrary closed meshes.
- Rapier does not compile every custom constraint type in this adapter yet. Gear/mimic couplings remain available in Sailor's affine coupling evaluator and unsupported dynamic coupling IDs are reported.
- Mechanical simulation currently returns body/contact state. Motion-sequence stability, muscle, self-collision quality and artist-approved deformation still require dedicated benchmarks and review.

### 6. Learned-model adapter and rights gate

Added \`articulate/model_adapters.rs\`:
- a versioned JSON stdin/stdout process boundary for external specialist models;
- strict asset, graph-hash, geometry-hash and output-validation checks;
- provenance capture for provider, model version, checkpoint digest, code/checkpoint license, rights and execution;
- registry records for TokenRig, Anymate, UniRig, Puppeteer, Rigel3D, RigMo, ACT and AniGen.

No external model checkpoint has been downloaded or run. Registry entries with unknown rights or no pinned checkpoint remain non-executable. TokenRig's repository code license is not treated as proof of checkpoint or dataset rights. The deterministic Sailor baseline is not represented as a learned model.

### 7. SG-003 and AT-001 gates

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

- raw-mesh principal-axis and constriction landmark extraction;
- cotangent adjacency symmetry/positivity and bounded biharmonic energy/simplex tests;
- slider and free-joint generalized-coordinate motion tests;
- Rapier rigid-body gravity simulation and dynamic body-state reporting;
- Rapier FEM step on a valid tetrahedron and rejection of surface-only continua;
- AT-001 twenty-category generated-morphology stress matrix;
- automated six-pilot Blender and OpenUSD interchange smoke checks (workflow result pending).


## Validation status

A GitHub Actions workflow was added at \`.github/workflows/sailor-engine-rust.yml\`. It runs \`cargo check --all-targets\` and \`cargo test\` for this branch/PR.

At the time of this report the run was **in progress**. No green result is claimed here. No local \`cargo\` or \`rustc\` build was available in the authoring environment, so this change must not be described as compiled or test-passing until the remote run completes and any failures are fixed.

## Remaining F3 blockers — do not mark F3 complete yet

1. **Generalized unseen-mesh function discovery:** raw mesh analysis now proposes constriction landmarks, principal axes and connected components. It does not infer correct motion semantics or a complete functional rig for arbitrary unlabelled anatomy without creator intent or observed motion.
2. **Learned models:** adapters, input contracts and candidate registry exist, but no external model checkpoint has been downloaded, licensed for this commercial use, pinned by digest or executed. The rights/runtime gates remain deliberate blockers.
3. **Dynamic constraint breadth:** Rapier now supplies rigid-body integration, contact and supported fixed/revolute/prismatic/spherical/free joints. Gear/mimic/tendon and some custom couplings are not yet compiled into dynamic joints; animated loop stability and actuation need benchmark coverage.
4. **General-purpose volume reconstruction:** eligible flexible chains receive a deterministic swept-tube tetrahedral proxy. Arbitrary closed mesh tetrahedralization, complex membrane/wing FEM, cloth, hair, feathers, muscle and validated anatomical soft-tissue parameters remain research/implementation work.
5. **Anatomical and facial fidelity:** shoulder limits still need per-morphology calibration; the existing procedural face targets and closed-surface mouth limitations remain.
6. **Human visual approval:** Blender and OpenUSD automated round-trip checks are now wired into CI, but expert animator/technical-artist review is not a software-only task and has not been recorded.
7. **Benchmark result:** the final AT-001 twenty-category matrix, all six SG-003 pilots, all six SG-004 exports and the DCC jobs must pass on the exact final commit. Keep all existing quality thresholds unchanged.

## Completion rule

F3 can only be called complete after the final integrated branch compiles, the expanded SG-003 and AT-001 suites pass, all six SG-004 exports round-trip through Blender and OpenUSD, dynamic constraint/FEM outputs are quantitatively evaluated across motion sequences, learned-model candidates are tested under cleared rights, and an animator/technical artist approves the resulting rigs and deformations. The remaining arbitrary-mesh functional inference and general volume reconstruction requirements must also be closed or formally scoped as explicit product limitations.
