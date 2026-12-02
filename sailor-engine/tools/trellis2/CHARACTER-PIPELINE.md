# Photoreal character pipeline (one hero character)

Status: SPEC + worker scaffold. `modal_worker.py` has never been run. Nothing below is verified on a GPU yet.

## Audit result
The engine's own `CHARACTER-FOUNDATIONS.md` says "not AAA yet": waxy skin, polar-SDF head (no anatomical quad loops), no full FACS, no teeth/tongue, no cloth sim, no production animation export. So the existing character code is NOT the photoreal base. A new base is required.

## Rule
AI does not produce the final rig mesh. AI supplies likeness + textures; the rig comes from a clean-topology base.

## Stages
1. Concept: front/three-quarter reference images of the character (image model), neutral pose, flat light.
2. Likeness mesh: `modal_worker.py` (TRELLIS.2, MIT) image -> PBR GLB. Reference only.
3. Base: licence-verified clean-topology photoreal head+body (scan-based or commercial-safe). MetaHuman is Unreal-only; FLAME/SMPL-X are non-commercial, so they are excluded. Licence MUST be verified before use.
4. Fit + bake: wrap base to likeness mesh, project albedo/normal/roughness onto base UVs (4K, 8K for face).
5. Face rig: 52 FACS blendshapes + tongue + eyes, corrective shapes, wrinkle maps, blink/saccade layer, teeth and tongue meshes.
6. Body rig: skeleton, skin weights, IK foot contact.
7. Animation: body from text-to-motion or video mocap retargeted; face from speech visemes + emotion layer; hero shots from video face capture.
8. Export to the Rust engine (glTF + morph targets).

## Acceptance (pass/fail, automated where possible)
- Extreme-pose deformation tests (no collapse/candy-wrapper).
- All 52 FACS shapes side by side, each against its reference.
- Lip-sync on 5 fixed sentences.
- Turntable under 5 lighting setups.
- Budgets: polygons and texture memory per platform tier.
- Art-director score >= 8/10 and side-by-side with real reference photos.

## GPU
- Modal A100-80GB about $2.50/h billed per second, 5 s idle tail (his $30 free credit covers the build and tests). He creates the account and the `sailor-gpu` secret himself.
- Higgsfield L40S rental 71 credits/h (he has about 60): only with his go-ahead.

## Built in the Rust engine (tested)
- `face_perf.rs`: text -> visemes -> co-articulated mouth curves (lip closure enforced on p/b/m), emotion layer that yields the mouth to speech, seeded blinks and saccades, JSON bake. CLI: `engine-core --face-perf "text" --emotion sad --fps 30`.
- `rig_correctives.rs`: pose-space deformation (RBF corrective shapes per joint pose) and twist-bone distribution for forearm/upper arm.
- Existing: 52 ARKit controls (`facial_channels.rs`), two-bone IK/FABRIK, swing/twist, dual-quaternion skinning, motion matching.
## Still missing (honest)
Audio-driven lip-sync (forced aligner), video face capture solver, wrinkle-map blending, sculpted correctives data, mocap retarget from BVH/FBX, the photoreal base head/body, and any GPU run.
