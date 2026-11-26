# Character foundations — implementation and acceptance

## Implemented
- Generated RGB curved-surface skin diffusion table from a normalized six-Gaussian profile. The diffuse lookup replaces Lambert plus additive wrap, rather than piling more light on top. Weighted broad/oil specular lobes replace the single skin lobe.
- Fibre-specific longitudinal R/TT/TRT approximation with azimuth dependence and pigment-dependent absorption; hair no longer receives a generic opaque GGX specular highlight underneath the fibre response.
- Validated arbitrary concentric quad ring cages, shared boundary caps, Catmull-Clark subdivision, and deterministic triangulation. The actual generated irises use this infrastructure.
- Concave iris geometry and recessed pupils, with a recessed sclera bed so the opaque globe does not hide them. Eye bones and named parts are preserved.
- Cubic, arc-length-resampled groom guides and continuous frizz instead of independent per-point jitter. Only strands render; hair volumes remain invisible guides.
- Fixed a debug-build overflow in ponytail strand seeding. The existing full-character debug regression exposed it; it was not a visual shading issue.
- No web-app, background, game worker, paid-provider, or platform integration changes.

## Verification
- Complete Rust release suite: **167 passed**, 0 failed (previous baseline: 158).
- New cases cover diffuse energy limits, red-channel diffusion at the terminator, repeatable lookup generation, closed nondegenerate subdivided optical cages, real iris depth in the rendering mesh and eye-bone ownership, stable guide endpoints, repeated-point safety, and arc-length spacing.
- Existing regressions still cover meshes, skinning, expressions, garments, exported parts/maps, simulation, shader validation, and GPU buffer layouts.
- Captured and visually inspected: stylized neutral portrait, realistic neutral portrait, seeded identity 7, stylized wink/gaze/smile, and full-body clothing.
- Captures use **Mesa llvmpipe software Vulkan**; this is not physical-GPU validation or a performance benchmark.

## Acceptance: not AAA yet
The renders remain substantially below the supplied studio references. The realistic-labelled preset is not photorealistic. Skin still looks waxy; eyelids and jaw are poorly shaped; hair bundles remain too coarse and the headband can sit above the groom. The wink moves but has an unnatural skin fold. The separate clothing survives the tested pose but is not production tailoring.

## What these changes do not implement
- The full head still uses polar SDF sampling. The new quad infrastructure is active on irises, **not** a complete anatomical quad-loop face replacement.
- No general creature/body-plan anatomy graph: the current identity parameter space is human-focused. Diverse seeded humans are not proof of “any imaginable character.”
- No screen-space diffusion, measured multilayer skin, full Marschner BSDF, true ray-refracted corneal image, global illumination, or production temporal anti-aliasing. The new scattering is a bounded approximation.
- No universal groom authoring, garment pattern solver, cloth simulation, complete facial action-unit system, teeth/tongue, or production animation export.
- Tests prove specific technical properties; passing them does not certify aesthetic quality.

## Required continuation
Replace the full-head polar sampler with welded anatomical eye/mouth/nose/jaw patches while retaining UVs, named parts, and morph ordering; then correct eyelid/jaw deformation and validate multiple identities from front, profile, and three-quarter views. Expand anatomy/body plans independently of style, add authored guide-field control and pattern garments, and validate light transport and performance on a real GPU. Keep the current visual rejection explicit until reference comparison actually passes.