# Sailor Engine — hair and optical transport implementation

## Status

Both phases now drive the actual Rust character renderer and exports, rather than existing only as disconnected helpers. **They are not complete to the requested animation-studio quality bar.** The captured characters still fall substantially below the supplied reference, and the realistic preset is not photorealistic.

No app, background, existing game worker, database, external character generator, paid AI service, or imported character asset was changed or used.

## Phase 3: implemented

- Stable primary guides, four deterministic secondary clumps per guide, then individual fibres with parent/child attraction. Strand density does not change the primary guide field.
- Parallel-transported guide frames prevent offsets from staying fixed in world space when a lock bends. Roots stay pinned; offsets converge toward the tips.
- Continuous curl and frizz, bounded flyaway share, per-clump/strand pigment, dark roots and lifted tips. Ponytail jitter is continuous rather than independent vertex noise.
- Strand-only geometry; no rendered scalp cap or hidden solid hair mesh. Existing hair-chain skinning and motion remain active.
- Separately shifted, normalized longitudinal R/TT/TRT lobes, azimuthal reflection/transmission response, and pigment-dependent absorption. This is a real-time cylinder approximation, **not** a complete measured Marschner/multiple-scattering solution.
- Seeded exports include the explicit character's 160 guides, selected groom settings, pigment and hair-chain joint metadata in `groom.json`, alongside the existing meshes/weights.

### Controls

`SAILOR_HAIR_STRANDS` remains the density budget (default 9,000). `SAILOR_GROOM_CLUMP`, `SAILOR_GROOM_FRIZZ`, `SAILOR_GROOM_CURL`, `SAILOR_GROOM_CURL_RADIUS` and `SAILOR_GROOM_FLYAWAYS` adjust construction without requiring a new character template. The guide field still comes from existing procedural hairstyle flow; a universal artist-grade groom authoring system is not implemented.

## Phase 4: implemented

- The opaque pass writes linear HDR colour, diffuse skin irradiance, and separate pigment/thickness data.
- Two depth/material/thickness-aware RGB diffusion passes use a six-Gaussian skin profile. Red spreads further than blue. Non-skin samples are rejected.
- Recomposition adds only the irradiance difference multiplied by the original pigment; specular highlights, freckles and painted albedo are not blurred.
- Configurable diffusion radius/strength, a low-cost curvature-LUT fallback, and procedural cartilage transmission. Anatomical thickness is estimated from procedural regions, **not measured from back-face depth**.
- Corneal rays use Snell refraction at IOR 1.376 and march against actual opaque eye depth. Only real iris/sclera/pupil hits are accepted. Offscreen, occluded and failed hits explicitly fall back to the unrefracted opaque pixel.
- The glass pass reads an immutable diffused opaque snapshot, never the active colour attachment. It depth-tests without writing depth. Fresnel reflectance uses the corneal IOR.
- Left/right corneas and tearlines have separate named meshes, pivots and eye/lid ownership in both live rendering and exports. Existing recessed iris geometry and wet meniscus are retained.
- All transport attachments and bind groups are rebuilt on resize; portrait and landscape character draws were executed after resizing.

### Controls

`SAILOR_SSS_RADIUS_MM` defaults to 3 mm; `SAILOR_SSS_STRENGTH` defaults to 0.8. `SAILOR_SSS=0` selects the curvature lookup fallback; `SAILOR_REFRACTION=0` supplies an optical comparison. These controls are engineering/quality settings, not new frontend options.

## Verification

- **205 release tests passed; 0 failed or ignored.** Existing geometry, deterministic generation, rigging, facial controls, hair motion, export, simulation, economy and shader checks remain passing.
- Actual Vulkan pipeline compilation and resize checks run in the suite, not just Naga parsing.
- A rendered/read-back synthetic fixture verifies RGB diffuse spread while keeping a specular spike and non-skin pixels unchanged.
- A full character was drawn after square, portrait and landscape resizes with graphics validation enabled.
- Inspected rendered stylized, realistic, seeded-identity and blink cases, plus isolated diffusion/refraction on/off captures. The system effects change rendered pixels; this establishes integration, not aesthetic acceptance.
- Seed 7 exported **172 files**, including 160 primary guides. Corneas use eye joints 18/19; tearlines use lower-lid joints 21/23.
- Captures use **Mesa llvmpipe software Vulkan**, with 2× linear-light supersampling for final portraits. No physical GPU or hardware performance was verified.
- A Mesa driver failure on nested dynamically indexed Gaussian arrays was reproduced and resolved by expressing the Gaussian sum explicitly. The actual pipeline/readback tests protect this path.

## Remaining limitations — not hidden as completed work

1. Hair still shows coarse/sparse lock boundaries and an uneven silhouette. Full multiple scattering, strand-level self-shadowing/deep opacity maps, collision-aware strand dynamics, and production groom LOD are not implemented here.
2. Optical transport is screen-space and one-interface: it cannot recover hidden/offscreen iris surfaces and is not a complete layered cornea/aqueous refraction solver. Catchlight/readability and eye placement still need visual refinement.
3. Skin diffusion is separable and thickness is procedural. It is not volumetric/path-traced multilayer skin, measured thickness, or global illumination.
4. Existing face proportions, eyelid puff, mouth-corner artifacts, garment fit, and the incomplete full blink remain visible. Those are unresolved Phase 1/2 anatomy/deformation issues, not cured by hair or SSS.
5. A diverse human parameter space does not demonstrate “any imaginable character.” Universal anatomy/groom authoring remains a separate unresolved scope.
6. Physical-GPU compatibility, frame-time/memory budgets, long-running animation, profile-angle acceptance, and final reference parity remain unverified.

The implemented systems are saved and tested; **full Phase 3/4 studio-quality acceptance is still open**.