# Sailor look system (CPU reference renderer)

`engine-core --look-render <out> [--pilots|--prompt "..."] [--style pixar|realistic|clay|cel_ink|gta_vector|painterly|all] [--face]`

- StyleProfile drives shading, eyes, outlines, SSS, halftone, painterly, proportions.
- Sculpted SDF head, strand hair, closed SDF garments, creature features, procedural materials.
- Renders in seconds, deterministic, no GPU needed.

## Honest limits
- Bodies are still capsule/SDF mannequins (thin limbs, simple hands/feet). AAA bodies need a topology-template + conform step (no external base meshes per repo rules).
- Faces, hair, creature bodies are improved but not final AAA.
