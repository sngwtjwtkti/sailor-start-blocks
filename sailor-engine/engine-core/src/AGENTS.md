# Standalone engine rendering

- Generate deterministic, mipmapped albedo/normal/ORM arrays in memory; albedo is sRGB and other maps are linear — why: headless captures must not depend on downloads or asset paths.
- Evaluate parent-before-child inverse-bind palettes only during fixed simulation steps; a zero time scale freezes pose and physics — why: animation must respect pause and slow motion.
- Both the directional depth pass and HDR PBR pass use the same weighted GPU skinning function — why: shadows must match deformed meshes.
- Keep WGSL uniform offsets and vertex layouts covered by concrete Rust tests and validate both shaders with Naga — why: Rust compilation alone cannot catch GPU shader failures.
- Tone map the linear Rgba16Float scene with ACES before sRGB display encoding — why: metallic highlights need dynamic range without clipping.
- This stage uses a procedural weighted humanoid and analytic sky mip levels, not imported production assets or a fully convolved IBL pipeline — why: later stages must not mistake foundational demonstrations for finished character art.