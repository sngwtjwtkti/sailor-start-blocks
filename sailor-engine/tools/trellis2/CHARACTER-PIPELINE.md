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

## Added: acceptance suite
`char_accept.rs` + `engine-core --accept-character <file.json> [--tier hero|mobile]`: triangle and texture budgets, finite numbers, skin-weight validity, all 52 morphs present/non-trivial/bounded/left-right balanced, and 5 fixed lip-sync sentences (jaw opens, lips close on p/b/m at 30 fps, deformation bounded). It found and fixed two real lip-sync defects (closures missed at 30 fps, weak jaw on ee/sh). It cannot judge beauty.
## Reference policy
The supplied photos (another studio's watermarked work, resembling an existing game character) are NOT copied or fed to the generator. They set the quality bar only; the test character is an original adventurer.

## Added: mocap in, face autorig, wrinkles
- `mocap_import.rs`: BVH parser + retarget by joint name (alias table, root scale, reports missing/unmapped joints); loader for 52-channel ARKit curve JSON (GPU worker converts Audio2Face-3D output into this schema). No FBX; no IK/foot-contact retarget.
- `face_autorig.rs`: bakes all 52 morph targets on any head mesh from 5 landmarks (or a proportion-based estimate). Verified against `char_accept`; `tongueOut` is reported as needing inner-mouth geometry.
- `wrinkles.rs`: expression -> 9 wrinkle-region weights for the shader. Wrinkle textures themselves are not generated.
## Still NOT built
Audio2Face-3D and Kimodo inference calls (their runtime APIs were not verified, so no worker code was written), sculpted correctives data, hair, eyes, teeth/tongue meshes, cloth fitting, photoreal base, GPU run.

## Audio2Face-3D / Kimodo: what was verified (Dec 2 2026)
- Kimodo: verified CLI (`kimodo_gen`, `--bvh`, SOMA checkpoints, NVIDIA Open Model License, ~17 GB VRAM, gated Llama-3-8B text encoder). `kimodo_modal.py` wraps it (UNTESTED). fps and somaskel77 joint names were NOT in the docs: rely on the BVH's own `Frame Time` and let `mocap_import::retarget` report unmapped joints.
- Audio2Face-3D: SDK is C++/CUDA 12.8 + TensorRT 10.13 (MIT); models under NVIDIA Open Model License; Audio2Emotion is gated and licensed "with Audio2Face only". No documented Python inference API and no documented ARKit output were found, so NO worker code was written. Options: build the C++ SDK in a Modal image and write a small C++ driver, or use NVIDIA's NIM (separate commercial terms). Until then, `face_perf` (text-driven) is the lip-sync.

## Base head + body: licence-checked sources (Dec 2 2026)
- HEAD = ICT Face Model Light (USC ICT, repo licence MIT; verified LICENSE file in the clone). 26,719 verts, teeth, gums, eyeballs, eyelashes, 53 ARKit-named expression OBJs, 100 identity PCA modes. The "full" ICT model is under a separate USC licence: NOT used. Light has no textures and no tongueOut (tongueOut is a heuristic region push, `ict_import.rs`). Data (387 MB) is not vendored: clone github.com/ICT-VGL/ICT-FaceKit and run `engine-core --import-ict <FaceXModel dir> --out char.json`, then `--accept-character char.json`. VERIFIED: the real data passes all `char_accept` checks.
- BODY = Anny (NAVER LABS, Apache-2.0 code; mpfb2 + faceunits data CC0; "soma" topology Apache-2.0). Do NOT use its "smplx" topology (non-commercial). Clone verified; not yet imported.
- Excluded until verified: SOMA-X body assets (asset licence not stated), SMPL/SMPL-X/FLAME (non-commercial), MetaHuman (Unreal-only).
- Not legal advice: have a lawyer confirm before shipping, esp. scan-derived identity data in ICT.
