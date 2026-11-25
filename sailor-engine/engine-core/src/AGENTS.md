# Standalone engine rendering

- Generate deterministic, mipmapped albedo/normal/ORM arrays in memory; albedo is sRGB and other maps are linear — why: headless captures must not depend on downloads or asset paths.
- Evaluate parent-before-child inverse-bind palettes only during fixed simulation steps; a zero time scale freezes pose and physics — why: animation must respect pause and slow motion.
- Both the directional depth pass and HDR PBR pass use the same weighted GPU skinning function — why: shadows must match deformed meshes.
- Keep WGSL uniform offsets and vertex layouts covered by concrete Rust tests and validate both shaders with Naga — why: Rust compilation alone cannot catch GPU shader failures.
- Tone map the linear Rgba16Float scene with ACES before sRGB display encoding — why: metallic highlights need dynamic range without clipping.
- This stage uses a procedural weighted humanoid and analytic sky mip levels, not imported production assets or a fully convolved IBL pipeline — why: later stages must not mistake foundational demonstrations for finished character art.- World snapshots are versioned JSON (scene.rs) written in entity-slot order; rigs are rebuilt from a flag, not serialized — why: byte-identical re-saves and deterministic replay after load.
- Streamed entities carry a ChunkCoord and are parked (no sim, no draw) outside the streamer radius; unchunked entities are always live — why: big worlds without the core arena popping out.
- glTF imports always pass validate + tangent synthesis + sanitize, and any load failure falls back to a built-in mesh — why: tests and headless captures never fail or NaN on a missing/bad asset.

- All mesh index buffers are u32; built-in u16 meshes are widened at upload — why: imported models above 65,535 vertices must not fall back to a cube.
- The imported .glb's maps (resampled to material SIZE, glTF factors baked in) are material array layer 4 / material 4, with neutral 4×4 fallbacks — why: one bind group and shader path for procedural and imported materials.
- Audio is event-driven (GameEvent → synthesized cue → Mixer → Sink); no device dependency, NullSink live, CaptureSink + `--audio-out` WAV headless — why: CI and the sandbox have no audio device.
- The HUD is derived from Sim each frame (hud.rs) and drawn as alpha-blended NDC quads after tone mapping — why: game state is visible on screen and in screenshots, not only logs.
- bot_qa.rs plays the demo deterministically and checks invariants every step — why: regressions in physics, scoring or determinism fail tests, not playtests.
- Imported .glb materials map (first-use order) to IMPORTED_SLOTS array layers; each slot is a submesh drawn with its own instance run, extras share the last slot; node transforms are baked except on skinned nodes — why: multi-material models render correctly without new bind groups or shader paths.
- Export bundles (export.rs) are deterministic: sorted safe relative paths, SHA-256 per file plus a bundle fingerprint, no timestamps, engine_royalty_bps always 0, and verify() re-hashes every file — why: reproducible, tamper-evident builds.
- Economy (monetization.rs) is server-authoritative: coins come only from verifier-accepted receipts or one-time reward tokens, purchases are all-or-nothing with no negative balances, the ledger replays to every wallet, and ENGINE_ROYALTY_BPS is 0 — why: clients can't forge currency and creators keep all revenue after store fees.
- Material layer index is rounded (`i32(round(params.w))`) in the fragment shader — why: truncating interpolated floats (3.9999→3) sampled the wrong layer per pixel and caused the truck speckle.
- The sky is procedural, drawn in the tonemap pass where scene alpha is 0 (scene clears to alpha 0, geometry writes alpha ≥ 0.01); `renderer::sky_radiance` mirrors the WGSL `sky()` for tests — why: one sky source for background, sun disc and bloom without an extra pass.
- Bloom is a thresholded ring gather inside the ACES pass, before HUD — why: highlights glow with no extra render targets.
