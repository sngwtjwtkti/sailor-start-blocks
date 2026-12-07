# Sailor Animation Roadmap

**Status date:** 7 December 2026
**Goal:** any character (human, creature, robot) moves and acts at studio quality in real time, driven by game logic and by Sailor Horizon, with no hand animation by the user.

**Assumptions (labelled, change any you disagree with):**
- Time estimates are my guesses for one focused builder plus Claude; they are not measured.
- Licence facts were checked on 7 Dec 2026 from the public pages listed at the end. They are not legal advice; each source must be confirmed before shipping.

## What "solved" means (gates, all measured in a real game scene)

| Gate | Target |
|---|---|
| Foot slide | under 1 cm per step on flat ground, stairs and slopes |
| Transition pops | no velocity or rotation jump above a set threshold at any clip change |
| Joint limits | zero violations across a 10,000-frame randomised run |
| Self-penetration | hands and limbs never pass through the body in the standard action set |
| Retargeting | the same clip plays correctly on every body in the catalog (error under a set joint-angle threshold) |
| Phone budget | 30 animated characters at 60 fps on the named mid-range phone |
| Blind test | at least 40% prefer ours over a reference game clip at store tier, 45% at AAA tier |

## Where we are today
- Motion matching module exists but has no commercially usable data behind it.
- Foot lock and limited IK were just added; transitions do not re-plant feet.
- Learned motion priors are placeholders; only the player rig animates from data.
- Face: 52 channels exist, nothing drives them from audio or acting.
- Creatures: toy-level; no body-plan-aware locomotion.
- Nothing measured on a phone.

## The core decision: data
Good animation comes from good motion data, not from more code. The common free datasets are not usable for a commercial product: AMASS is licensed for non-commercial research and also forbids training models for commercial use. So the data plan is:
1. **Purchase or commission a commercially licensed mocap library** for the humanoid base set (locomotion, combat, interaction, emotes). Budget item to price in Phase 0.
2. **Generate the long tail offline with a licensed text-to-motion model** on the rented GPU, then clean and QA every clip before it enters the library. Candidates: NVIDIA Kimodo (code Apache-2.0; weights licensed per training source, so only use the weights whose licence permits commercial use) and Tencent HY-Motion 1.0 (free commercial use except very large platforms; check territory and usage terms).
3. **Creatures:** procedural gait generators first; add licensed animal mocap where it can be found. Research models for animals are not product-ready.
4. **Nothing raw reaches players.** Generated clips pass the gates above first.

## Phase 0: baseline and data (about 1 week)
- Run the existing motion QA on the current clips and record the real numbers against every gate.
- Price and choose the commercial mocap source; decide which text-to-motion weights are licence-safe.
- Define the canonical skeleton per body plan: humanoid, quadruped, winged, serpent, multi-leg, mech.
- **Pass:** baseline table recorded in this file; data source chosen.

## Phase 1: humanoid locomotion that looks right (about 4-6 weeks)
- Load the licensed locomotion set into motion matching: trajectory, foot position and velocity, hip velocity as features; accelerated nearest-neighbour search; inertialization for blends.
- Foot IK on terrain: ground rays, pelvis offset, contact flags from data, no sliding on stairs and slopes.
- Proportion-aware retargeting so one clip set drives every humanoid body.
- **Pass:** foot slide, transition-pop and retargeting gates green on the humanoid set.

## Phase 2: actions and reactions (about 4-6 weeks)
- Action vocabulary: combat, interaction, climbing, swimming, vehicles, ball handling, emotes; hand IK for grips, weapons and props.
- Active ragdoll for hit reactions, with blend-in, blend-out and get-up clips (physics already present).
- Secondary motion: cloth and hair respond to movement.
- **Pass:** standard action set plays with zero self-penetration and zero joint-limit violations; blind test run.

## Phase 3: face and speech (about 3-4 weeks)
- NVIDIA Audio2Face-3D drives faces from audio; its model is listed as ready for commercial use under the NVIDIA Open Model License. Map its output to our 52 channels and validate.
- Run it offline for scripted lines; use a lightweight viseme fallback on device.
- Add procedural blink, eye darts, gaze and emotion layers.
- **Pass:** lip sync and expression read correctly in close-up at three distances.

## Phase 4: creatures and non-human bodies (about 6-8 weeks)
- Procedural gait engines: walk, trot, canter and gallop with correct footfall patterns for quadrupeds; hexapod gaits; serpent undulation; wing flap cycles with IK.
- Same Phase 1 foot IK and gates apply.
- **Pass:** the six body-plan examples (humanoid, quadruped, winged, serpent, mech, stylized) pass the gates.

## Phase 5: generative long tail and cinematics (about 4-6 weeks)
- When Horizon needs an action the vocabulary lacks, it requests an offline generation job; the result is cleaned, retargeted, QA'd and added to the library.
- Cinematic sequencer: camera paths, character cues, dialogue timing.
- **Pass:** 50 test prompts across 10 genres get the animation they need with no manual step.

## Phase 6: performance and polish (ongoing)
- Curve-compressed clips, animation update-rate LOD by distance, skeleton LOD, crowd instancing.
- Verify on real GPUs and phones.
- **Pass:** phone budget gate.

## How Sailor Horizon uses it
Horizon writes a typed animation graph from the vocabulary (state, parameters, transitions) and the engine validates it. Horizon never writes raw keyframes. Missing actions become generation jobs, not hand work.

## Risks
- Data cost and licence terms may change the plan; Phase 0 exists to settle them.
- Facial runtime inference on low-end phones may force the offline-only path.
- Generated motion can contain foot-skate or jitter; the cleanup and QA step is mandatory.

## Sources checked
- AMASS licence: https://amass.is.tue.mpg.de/license.html
- NVIDIA Audio2Face-3D model card: https://huggingface.co/nvidia/Audio2Face-3D-v2.3-Mark/blob/main/README.md
- NVIDIA Kimodo release: https://rits.shanghai.nyu.edu/ai/nvidia-releases-kimodo-controllable-text-to-motion-for-characters-and-humanoid-robots/
- Tencent HY-Motion 1.0: https://cgworld.jp/flashnews/01-202601-HY-Motion.html
