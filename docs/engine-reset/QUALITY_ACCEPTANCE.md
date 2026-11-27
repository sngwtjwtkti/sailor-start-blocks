# Sailor Character Quality Acceptance

## Rule

A subsystem is not complete because a Rust module exists or a benchmark gate passes. Completion requires three separate evidence layers:

1. **Engineering correctness** — deterministic, validated algorithms and data structures.
2. **Production workflow** — editable outputs, stable DCC/runtime interchange, provenance, versioning and repeatable generation.
3. **Artistic acceptance** — human review against explicit visual/animation references.

All three must pass for a system to be labeled production-ready.

## Hero-character evaluation set

Each candidate identity must be captured under fixed camera/lens/framing at:
- front orthographic;
- left and right profile;
- three-quarter views from both sides;
- close-up eyes/nose/mouth;
- full-body neutral pose;
- shoulder/arm deformation poses;
- facial expressions (blink, smile, jaw open, brow motion);
- groom silhouette from front/profile/back;
- garment fit in neutral, arms-raised, seated and locomotion poses;
- neutral, warm key, cool key, rim/backlight and soft studio lighting.

Use identical resolution, exposure, color transform, background and camera settings across candidate builds.

## Visual scoring dimensions

Score each 1–10 with written evidence and a reference crop:
- silhouette and proportion;
- skull/face shape and landmark relationships;
- eyelids, eye placement, iris/sclera readability and corneal highlights;
- nose, lips, jaw, ears and neck transitions;
- anatomical structure at shoulders, torso, hands, hips, knees and feet;
- skin response, fine detail, color variation and subsurface appearance;
- groom silhouette, density, strand/clump scale and lighting;
- garment construction, fit, fabric response and intersections;
- deformation through tested poses;
- motion timing, weight, contact, appeal and emotional/acting intent;
- lighting, shadow, composition and temporal stability.

A score without image/video evidence and a reviewer note is not a gate.

## Technical/production gates

- Graph integrity: no dangling IDs or incorrect domain references.
- Geometry: finite coordinates, manifold/valid surfaces where required, stable normals, required loops, controlled poles and explicit feature preservation.
- UV: valid coordinates, no unintended overlap, coverage, seam policy and consistent texel density.
- Bake: known source cage/correspondence, bounded normal/displacement/AO error and seam continuity.
- Deformation: pose sweeps, joint-limit validation, volume/penetration/intersection metrics and corrective coverage.
- Rig: named controls, useful spaces, FK/IK, limits, snapping/matching, deterministic baking, actual Blender execution and round-trip.
- Motion: action phases, contact, root trajectory, foot/hand plant, penetration, acceleration/jerk, crossfade continuity and human acting review.
- Appearance: shader validation, reference response, no unacceptable waxy skin/black eyes/coarse hair/garment intersections.
- Simulation: fixed-step stability, solver convergence, collision/self-collision, cache integrity and reproducibility.
- Export: actual GLB/USD/Blender import; no structural-text-only acceptance.
- Runtime: physical GPU, actual frame time, memory, shader compilation, temporal stability and device-loss behavior.
- Provenance: all external models, textures, weights, tools and generated source have recorded license, version and hashes.

## Suggested release bar

For a first hero-character vertical slice:
- No critical anatomy or silhouette defect visible in front/profile/three-quarter views.
- No obvious eye/mouth/neck artifacts at close-up.
- No severe skin/hair shading defect under the lighting set.
- No garment intersection in the required pose set.
- No failed required topology/UV/deformation/rig/export gate.
- At least two independent reviewers accept the character for the defined target style.
- All source assets and editable outputs are available; no rendered image is substituted for the character asset.

For the broader universal claim, repeat the acceptance set on at least a stylized humanoid, realistic humanoid, quadruped, winged creature, serpentine morphology and a mechanical character. A human-only success must not be generalized to arbitrary morphology.
