# ADR: TRELLIS.2 as the long-tail generator (not the hero path)

Decision (Nov 29 2026): add Microsoft TRELLIS.2 (MIT) as an optional, rights-gated generator for shapes the hero templates cannot cover (odd creatures, props, vehicles).

- Hero humanoid/quadruped characters stay on Sailor's own forge/template/rig/face pipeline.
- Boundary: same JSON stdin/stdout process boundary and rights gate as `articulate/model_adapters.rs`. Disabled until a checkpoint digest is pinned and the NVIDIA dependency licences are reviewed (`sailor-engine/tools/trellis2/manifest.json`).
- Flow: text -> clean reference image -> TRELLIS.2 -> GLB -> `--look-render --glb` (any Sailor style) -> rig (UniRig/own) -> game.
- TRELLIS.2 needs a >=24 GB NVIDIA GPU. It cannot run in the dev sandbox; the worker is an untested skeleton.
- Done and tested: GLB ingest into the look renderer (textures, PBR factors, all six styles).
- Not done: real TRELLIS output has never been rendered here; auto-rig and retopo of its meshes; face/body quality of generated humans is unknown until measured.
