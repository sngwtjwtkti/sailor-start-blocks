# Sailor: rigging and animation research and plan

## What the research says (2025-2026)

**Rigging.** Learned auto-riggers now predict skeletons and skin weights for arbitrary meshes: UniRig (SIGGRAPH 2025, Tsinghua and Tripo; autoregressive skeleton tree plus bone-point cross-attention for weights, open code and checkpoints on Hugging Face), RigAnything (Adobe/UCSD, template-free, seconds per shape), Puppeteer (NeurIPS 2025 spotlight, ByteDance Seed; rigging plus video-guided animation), Anymate (230K rigged assets), and SkinTokens (unifies skeleton and skin into one sequence). The UniRig repo itself warns that results degrade a lot when the predicted skeleton is inaccurate. Takeaway: a learned model gives a candidate rig; something must check it.

**Skinning.** Linear blend skinning is still the industry default but collapses volume at twisting joints ("candy wrapper"). Dual quaternion skinning removes that but can bulge at bends. Heat diffusion (Pinocchio) and bounded biharmonic weights are the classical weight solvers; the repo already has a biharmonic refinement in `articulate/weights.rs`.

**Motion generation.** Text-to-motion diffusion models are fluent but produce foot skating, floating and ground penetration; even recent work spends most effort on contact correction. Takeaway: generated motion needs a contact-aware cleanup stage before it is usable.

**Retargeting.** Unreal's IK Retargeter (chain mapping plus IK goals, stride warping) is the practical standard; research (ReConForM, MeshRet, contact-aware retargeting) confirms that preserving foot and self contacts matters most for perceived quality. In games, motion matching (Ubisoft La Forge, Learned Motion Matching, used in Far Cry 6) is how studios turn mocap into responsive character movement.

## What Sailor builds from that

1. Judges first. A rig or clip is only as good as the check that can reject it. `motion_qa` measures skating, penetration, hovering, single-frame pops and loop seams. `skin_qa` checks weight sanity and measures local collapse and volume change under bend and twist for LBS vs DQS, then recommends one.
2. Automatic fixers that run after any generator: `motion_fix` (foot locking by IK, root lift out of the ground, pop removal, loop closing) and `retarget` (rotations transfer, root travel scales with leg length, contacts repaired).
3. A fitter for imported humanoids: `fit_humanoid` finds crotch, shoulders, arm span and hip width from a T-pose point cloud, builds the standard skeleton, and feeds the same judges.
4. Run it as a judge command: `engine-core --judge animation`.

## Measured so far (synthetic cases)

- Foot skating on a deliberately skating walk: 26% of hip height per second before, 0.04% after locking.
- A 0.4 m single-frame root pop: detected (42% of hip height) and removed.
- Loop seam 6.2x a normal step before closing, about 0 after.
- Retarget to 60% leg length: feet stay planted, stride scales by exactly the leg ratio.
- Twist 180 degrees on a test limb: linear blending collapses the cross-section (100% local thickness loss); dual quaternion changes it by under 1%.

## What is not done, and why

- No learned model has run: UniRig, Puppeteer and motion diffusion need a GPU and checkpoints. The next step is to run one on a rented GPU (waiting for the owner's "go") and push its output through these judges.
- Judges and fixers are verified on synthetic skeletons and a box-built person, not on real generated meshes or mocap.
- Arms, spine and fingers are not yet covered by foot-style contact repair; legs only.
- Facial rigs, cloth and hair secondary motion are separate work.
- Motion matching (`motion_match.rs`) is built and tested on synthetic walks (picks the clip for the requested speed, switches within 12 frames, lands on matching foot phase, no thrashing). It has not been run on real mocap, and it is not yet connected to `animctl.rs` or the renderer.

## Sources

- UniRig: https://arxiv.org/abs/2504.12451 and https://github.com/VAST-AI-Research/UniRig
- RigAnything: https://arxiv.org/abs/2502.09615
- Puppeteer: https://arxiv.org/abs/2508.10898
- Anymate: https://par.nsf.gov/servlets/purl/10612663
- Skin Tokens: https://arxiv.org/pdf/2602.04805
- Dual quaternion skinning (Kavan et al.): https://www.cs.utah.edu/~ladislav/kavan07skinning/kavan07skinning.pdf
- Pinocchio (heat diffusion weights): https://people.csail.mit.edu/ibaran/papers/2007-SIGGRAPH-Pinocchio.pdf
- Robust biharmonic skinning: https://arxiv.org/abs/2406.00238
- StableMoFusion (foot skating in diffusion motion): https://arxiv.org/abs/2405.05691
- Physical plausibility of generated motion: https://arxiv.org/pdf/2602.18199
- Contact-aware retargeting (ReConForM): https://arxiv.org/abs/2502.21207
- Unreal IK Retargeter: https://dev.epicgames.com/documentation/unreal-engine/ik-rig-animation-retargeting-in-unreal-engine
- Learned Motion Matching (Ubisoft La Forge): https://www.theorangeduck.com/media/uploads/other_stuff/Learned_Motion_Matching.pdf
