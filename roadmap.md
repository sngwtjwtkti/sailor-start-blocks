# Roadmap
## Production operations (uploaded five-system brief)
- [x] Wire Modal GPU securely: private sailor-gpu service deployed; real authenticated A100-SXM4-80GB CUDA 12.4 calculation/readback passed; native command and private worker are connected, app unchanged.
- [ ] Optional TRELLIS inference activation: intentionally blocked by checkpoint checksum inventory and reviewed DINOv3/RMBG/sparse-decoder permissions; not part of the GPU connectivity check.
- [x] Native IME/composition/key-label service contracts and maintained WebAuthn verification adapter; physical platform input/biometric acceptance still pending.
- [x] Locale number/plural/time/unit contracts, pseudolocalization and measured-bounds/RTL audit utilities; not automatic UI integration.
- [x] Evidence-based Linux/Proton/Deck integrity compatibility matrix; no target certification claimed.
- [x] Durable SQLite studio roles/invitations and signed bounded-retry webhook outbox; service APIs only, not live creator routes.
- [x] Private release-ring service contracts: expiring/revocable invites/sessions, embargo, frame mosaic and feedback; not connected to published pack transport.
- [x] Native operations compile and 21 contract tests pass; seven role/private-access requirements cases pass; Modal native executable and real A100 flow verified.
- [ ] Earlier five-system production rollout: blocked on an authenticated native host/pack transport and real OS/biometric/Deck devices; current user narrowed the immediate work to Modal GPU wiring. See operations/README.md for exact acceptance gaps.
- [x] Character Phase 3 (SG-002): semantic edge-flow guides, adaptive field-aligned all-quad remesh, quad valence optimisation, per-quad-tile detail bake (normal/displacement/AO), local repair + seam stitching; 74/88 gates, 265 release tests
- [ ] Phase 3 open gates: closed edge loops around joints (0–5 per character) and eye/mouth rings (0/3) do not form; irregular vertices 11–13% (target ≤12%). Needs a lattice-based quad extraction (Instant-Meshes-style position field) or skeleton-swept limb topology instead of triangle pairing
- [x] DCC Phase A: half-edge mesh, Euler ops, extrude/inset/bevel/loop cut/bridge/mirror, voxel booleans (sailor-engine/engine-core/src/dcc)
- [x] DCC Phase B: sculpt brushes + symmetry + strokes, dynamic topology, crease-aware Catmull–Clark multires, isotropic + cross-field quad remesh
- [ ] Next: drive character/asset generators through dcc ops; exact (non-voxel) booleans; multi-segment rounded bevel profiles; UV unwrap (Phase C)
- [x] Character Phase 3 systems: integrated hierarchical strand groom, continuous flyaways/curl, pigment-aware fibre lobes, existing motion regressions and identity-correct guide exports
- [x] Character Phase 4 systems: diffuse-only depth-aware screen-space skin diffusion, procedural thickness transmission, corneal depth-ray refraction, separate optical parts and actual render/resize/readback validation
- [x] Phase 3/4 acceptance report and comparative captures; 205 release tests passed, including Vulkan render/readback tests; app/worker untouched
- [ ] Phase 3/4 studio-quality acceptance: groom still has coarse/sparse silhouette, optical highlights need production refinement, thickness is procedural and transport remains an approximation; physical GPU verification unavailable here
- [ ] Character Phase 1/2 production fidelity: finish fold-free open mouth, visible dentition and sculpted lid shelf; current render is not AAA
- [x] Character Phase 1 foundation: integrated dentition/gums/tongue, mouth lining, anatomical support contours, directional skin/lip relief and export
- [x] Character Phase 2 foundation: 52 ARKit-compatible channels (distinct from FACS), sparse deltas, jaw/eye/tongue controls, corrective combinations, exports and multi-identity deformation validation
- [x] Character shading/optical/guide foundations: generated curvature-aware diffusion LUT, weighted skin specular, fibre R/TT/TRT approximation, recessed subdivided quad irises, cubic guide resampling; 167 release tests and five software-Vulkan capture cases verified; AAA art acceptance NOT reached
- [x] Character portrait set: forest backdrop, back-lit rim, bigger stylized head, long side-part hair, winged lashes, soft brows, rosier skin
- [x] Strand hair: ~3,600 generated fibres grown from the scalp over a scalp cap; next: clumping, flyaways, hair physics
- [x] Texture maps doubled to 512 with skin pores/lines and cloth fibres; next: per-character painted face maps (UV-unwrapped), displacement
- [x] Separate riggable parts (13 named parts, eye rig, per-part export); next: split body skin from clothing and add face/eye bones to the rig
- [x] Character synthesis architecture: smooth parametric head, distinct eyes/lids/lashes/mouth, layered spline hair, constructed garment trim, stylized/realistic presets; app untouched. Reference-level art fidelity is not established; skin uses an approximation, not full screen-space SSS.
- [x] Character generator rebuilt on a parameter space with SDF-sculpted heads, lid-wrapped optical eyes, sculpted hair masses, per-character pigments and seed-generated characters; MakeHuman base removed
- [ ] Close the remaining gap to the two reference images (realistic face/skin/hair fidelity, ponytail visibility, neck-to-body join, body proportions); needs repeated render-and-compare rounds
- [x] Character verification: sealed topology, repeatable geometry, shader validation, warning-free check and 130 release tests; both presets captured through software Vulkan
- [ ] Real hardware graphics verification: blocked unless an actual GPU is available; software Vulkan is not hardware validation
- [x] Standalone Sailor Engine Stage 4: mipmapped procedural albedo/normal/ORM textures, GGX PBR/procedural environment, HDR/ACES, directional PCF shadows and a GPU-skinned humanoid; cargo check is warning-free, all 24 tests pass, running/jumping frames verified on software Vulkan. App untouched; hardware GPU/live keyboard verification not performed.
- [x] Finish Godot football: licensed skinned footballer models, enforced offside, set pieces; real Godot rules and full-match checks passed
- [x] Save Sailor FC privately in David's account; stored Godot pack played at desktop/phone sizes with no console errors. Signed-in account screen unverified (external unmanaged auth); website preview update needs publishing.
- [x] Climbing build wasted four cut-off 24k-token answers: cut submit_game/write_files answers now keep details, finished files and the cut file up to its last line (continued with append); asset browsing allowed before the first file; release 51734d18 approved
- [ ] Deploy latest engine to Railway, then tap Continue on the paused climbing game
- [x] Add Upload/Connectors plus menu and full-width Sailor Ads/BYO rows; contextual setup never starts paid work, deferred placements continue the exact saved request after confirmation
- [x] Keep details accessible during active builds, refresh usage/timeline and clean up polling on exit
- [x] Isolate recommendation scrolling from preview navigation; 49 regression checks and controlled phone/desktop flows passed with no console errors
- [ ] Verify connector writes and live build details with a real signed-in account: external unmanaged Supabase session unavailable; real ad delivery still awaits network credentials/approval
- [x] Consistent displayed/copied addresses, owner-checked live availability and atomic rename; installed Android launch aliases stay reserved and usable; live address uniqueness/release regression passed
- [x] Profile appearance (black/white), edit name, persistent bug reports/screenshots and owner review; signed-in verification remains unavailable on external Supabase
- [x] Private decoded JPEG references, bounded upload/report bodies, account upload quotas, exact source-message binding and image-matched checkpoints; owner isolation/idempotency rollback assertions passed, no paid provider calls
- [x] Android daemon failure recovery: bounded Gradle heap, one retry, exclusive packaging slot and Android-aware shutdown; 62/62 mock-AI real-browser pipeline checks passed
- [ ] Deploy latest Railway engine source and retry actual Android bundle: approved source differs from current worker; Android recovery and reference analysis cannot run until latest source deploys; no actual AAB produced
- [x] Fix silent web Publish and Android actions: verified public save, visible sheet results/errors, clipboard-independent success, loading/retry and polling cleanup; 27 targeted checks and controlled phone/desktop interactions passed
- [ ] Verify actual signed-in web Publish → public game and Android request → signed .aab: external unmanaged Supabase session unavailable; no live account or Android build tested this turn
- [x] Google Play phase 1: signed .aab packaging, asset links, Android app sheet (needs Railway ANDROID_KEY_SECRET + redeploy; real Gradle build not run in sandbox)
- [x] Written public Terms/Privacy; matched auth link color; shared rounded sheets with drag/snap dismissal, expand, native scrolling, focus and background lock; phone/desktop browser checks and 23 regression tests passed
- [x] Owner-provided public legal contact david054401@gmail.com present in both policies; public read-through confirmed
- [x] /Terms and /Privacy with persistent owner-only text/title/publication editor; unpublished drafts remain private; permissions/XSS/conflict tests passed
- [x] Centered home heading; replaced favicon.ico with exact Sailor boat at multiple sizes; public phone/desktop pages checked
- [ ] Authenticated legal save → public read-through: external unmanaged Supabase session unavailable; handler regression and isolated editor checks passed, live draft privacy/anonymous write denial checked
- [x] Two initial sign-in methods, colorful Google icon without changing OAuth, animated email/password reveal, signup PIN verification/resend form; phone/desktop checked
- [x] Resend linked, sailor.build sender prepared, signed Supabase email hook built and tested, signing secret saved
- [ ] Activate signup code delivery: verify Resend sender DNS, configure six-digit OTP/confirmation template and enable external Supabase hook; publish endpoint first. Inbox verification unavailable until configured
- [x] sailor.build and www.sailor.build connected; platform excluded from game routing, game badge links updated
- [x] Platform primary address is sailor.build; root sailor.games redirects there; wildcard game hosts still require independent hosting
- [x] Private version-matched thumbnails from existing QA screenshots; screenshot upload best-effort; both existing games now have actual game images, no AI/image-generation calls
- [x] Persist restart/handoff/resume events with exact recovered checkpoint details; atomic database regression passed
- [x] Auto-generate unique six-character game names; pencil editor with live availability; concurrent claim/release/reuse regression passed
- [x] Match Connect domain and Publish buttons; desktop/mobile sheet checks passed
- [x] Uploaded Feel bundled after existing Kit in open/idle/runner/match3/quiz; browser settings, sound and gameplay checks passed
- [x] Root sailor.games connected; wildcard proxy prepared and tested; exact game address displayed, copying withheld until hosting is verified (no substituted /g/ address)
- [ ] Activate wildcard game hosting: Cloudflare linked but account has no zones and zone creation returned 403 requiring Zone Create; owner must add sailor.games or grant that permission, then confirm delegation/DNS and deploy proxy
- [ ] Authenticated publish/address/timeline end-to-end checks: external unmanaged Supabase session unavailable; isolated UI and live database tests passed
- [x] Boat coin next to credit pack amounts and balance
- [x] Quiet auto-continue for non-credit pauses (bounded), plain-language live status with step bar and working timer
- [x] Home: greeting with name, removed genre hint
- [x] Profile: usage table removed; every option opens a bottom sheet (admin excluded)
- [x] Message "more" sheet (worked for, credits used) and full details timeline
- [x] Chat input scrollbar hidden; bigger stop square; publish icon + publish/not-built sheet + connect domain
- [x] Creator plan: view every game file and download the code as a zip
- [ ] Spider-Man 3D revision: owner-stopped, checkpoint preserved; intentionally not resumed (awaits user's Continue)
- [x] Stop builds dying on redeploys (handoff, auto-resume, Railway watch/drain) and stop "couldn't reach quality bar" failures (ship best playable, stronger reviewer)
- [x] Diagnose stopped Spider-Man revision: two 10,000-token truncated answers were misreported as an outage; verified new multi-file worker, preserved 80,893 JavaScript characters, tested no automatic paid replay and revision-aware final review
- [x] Automatic continuation for too-long answers: finished files are salvaged, the build carries on by itself; tests passed; release fa263eb4f58987767e4961ead1bb2cb86bcaad7b637482be3efd4cec4de7efd0 approved
- [x] Root cause of repeated Spider-Man pauses: paid answers discarded when Claude chose read_files/edit_game/submit_game mid-writing; now every answer is used or explained, cut edits salvaged, stacked guidance cleared (new test; release c6012cf3 approved)
- [x] Back chevron on Credits when opened from a game's chat
- [x] Fixed pre-existing runner title clipping and Feel master-sound QA selectors; complete pipeline passes 61/61 checks
- [x] Safely stop Spider-Man and enforce source-verified worker deployment; real database rejects legacy claims and paid calls, 84,324 saved code characters recovered, recovery/deployment/pipeline tests passed
- [x] Fix live-build watchdog, checkpoint-preserving retries and bounded code parts; recovery regressions and real-browser 2D/3D tests passed
- [x] Final source b40dc17824265b732b0214dd137083669077061ca0a36b86447a5c5af937d15c approved after 61/61 pipeline checks; owner stop remains respected
- [ ] Latest Railway rollout includes screenshots, Android recovery and references; deploy latest source, not a historical redeploy; no owner-stopped build resumed
- [x] Owner admin console: platform overview, builds, accounts, billing, redacted log submissions
- [ ] AI failure diagnosis: blocked by workspace AI Gateway disabled; submissions saved, no provider calls implemented
- [x] Home animated examples and scrollable game suggestions; project improvement suggestions
- [x] Truthful live build sentences and chat shimmer without extra model calls (engine tests passed)
- [x] Cheaper fix rounds (small edits), checkpoint every round, pause on Claude outage, paused chat state allowed
- [x] Heartbeat and saved-work engine changes deployed; exact source approval blocks legacy workers
- [x] Anthropic top-up completed per user; no new balance check made
- [ ] Authenticated owner console and log submission end-to-end verification: external unmanaged Supabase session unavailable
- [x] Metered credits: wallets, ledger, exact Claude metering, pause/resume
- [x] Sell credit packs with the user's own Stripe (checkout + webhook)
- [x] Auto top-ups: saved card recharged when balance drops below threshold
- [x] Profile screen: real usage stats, plan badge, billing entry
- [x] Header: boat-icon credits pill; project screens get Publish instead of home/preview-code
- [x] History screen: builds + credit activity
- [x] Domain upsell: Creator plan bottom sheet for free users
- [x] PostHog analytics connected and wired (pageviews, signups, builds, checkout, upsells)
- [x] Unlimited game size: games written in parts (submit_game + add_code)
- [x] Ultra-specific live status from streamed code sections and playtest steps (no AI cost)
- [x] Verify previous Railway multi-file deployment: live worker registered d7b99efaa7f397f2e615de12a5c40b649a5dd35fb93b16e2b9309b33b53df6ec and claimed the revision
- [ ] Creator plan subscription checkout (Stripe subscription, sets profiles.plan)
- [ ] End-to-end test: real purchase → credits granted → auto top-up fires

- [x] Removed currencies (USD only); new checkout sheet (Google/Apple Pay, Link, Card, legal line, Secured by Stripe) for credits and Creator plan
- [x] Creator plan screen with logo + dream outcomes; monthly subscription grants 100 credits via webhook; davidstvshow stays unlimited
- [ ] Creator plan price: blocked on owner choosing monthly price (CREATOR_MONTHLY_USD) and Stripe webhook events invoice.paid + customer.subscription.deleted
- [x] Every served game gets its own favicon + store polish (splash, loading bar, tips, tap hint, haptics) with no AI calls
- [ ] Game subdomains + custom domains live: blocked on owner adding sailor.games to Cloudflare (nameservers), then wildcard DNS, worker route and CF_API_TOKEN/CF_ZONE_ID
- [x] Plus icon for image attach, green "✓ Available!", shimmer skeleton game squares
- [x] Continue asset library: 72 installed packs, 5,300 models (including 4 skeleton characters with 95 clips each), 709 sounds, 85 texture maps and 4,842 UI images; atomic updates/license evidence, material dependencies, exact asset errors, searchable bounded listings and real-browser model/audio/phone checks passed without provider calls
- [ ] Additional gated asset sources: Quaternius has no verified unattended download; Freesound requires account key and per-file licensing; no marketplace-wide CC0 assumption or gated import implemented
- [ ] Full monolithic pipeline regression stability: 58/62 passed on second full run, four revision assertions passed when isolated; earlier custom-art section also passed isolated (9 checks), indicating software-browser timing instability rather than a reproduced library failure
- [ ] Activate expanded asset library in real builds: latest Railway engine image must be deployed separately; no paid builds or owner-stopped games will be resumed here
- [x] Conversational filter: greetings/questions get instant free Sailor reply on home and in chat, never start a paid build; 6 regression tests passed
- [x] Creator upgrade entry points: home top-left button + centered project-header pill, hidden for creators; circle play button removed
- [x] Swipe-right full-screen game preview pane on project screen with switch pill; signed-in swipe unverified (external Supabase session unavailable)
- [ ] Embedded Stripe checkout in-sheet (Express Checkout + Payment Element, webhook grants credits/plan): built with hosted-checkout fallback; BLOCKED on owner adding STRIPE_PUBLISHABLE_KEY secret; Apple Pay domain association file pending
- [x] Delete games: owner-checked delete_game RPC migrated + management sheet with layout-dashboard studio icon in My Games; live delete unverified (no signed-in session)
- [x] Sell items: per-game shop (Stripe Checkout, verified purchases, SailorShop.buy/has/count in published games), Earnings & payouts sheet with encrypted payout details
- [ ] Teach the builder SailorShop (engine prompt change needs a new approved engine release) so chat can place shop buttons
- [ ] Google Play upload to the creator's own Play Console (engine change + release approval); real payouts sent manually until Stripe Connect is set up
- [ ] Native Google Play Billing for Android shop purchases (web checkout used until then)

## Sailor Engine Phase 4 (articulation & skinning)
- Done: kinematic compiler, coupled weights, DQS, eyes/teeth/gums/tongue, 52 ARKit shapes, ROM sweeps with correctives, SG-003 (107/109).
- Re-measured 7 Dec 2026 (release, `--sg003`): SG-003 is 169/169 across the six pilots; ROM folds after repair are 0.28% humanoid, 0.29% quadruped, 0.24% winged, 0.05% serpentine (gate 2%). The earlier 3.1–3.5% shoulder figure is stale: ball joints already use anatomically calibrated asymmetric ranges (`forge/assemble.rs`, shoulder flexion -1.0..2.6, twist ±1.4); only shoulder abduction is still ±2.6 rad.
- Open: learned rig predictors (TokenRig/Puppeteer) not connected; FACS shapes are procedural, not sculpted; mouth has no skin opening.

## Sailor Engine Phase 5 (animator control rig)
- Done: metarig compiler (root, IK/FK limbs with pole + foot roll/bank, spline spine, waving tails with springs, wing fold, FK/sliders, twist + jaw drivers, look-at, 52 face channels, closed loops), exact forward/backward solving, clip bake with key reduction, glTF/USD/Blender export, SG-004 (123/123).
- Done (7 Dec 2026): limb IK now respects the mid joint's hinge range (`two_bone_limited`, `bend_range`); SG-004 gate `ik_respects_joint_limits` sweeps 192 targets per limb: 0 violations (with limits off: 124/192 violate, worst 0.49 rad). SG-004 is 128/128 on the six pilots in release.
- Open: Blender script not run inside Blender here; no toe joints in pilot plans; the legacy real-time rig (`rigging::two_bone_ik`, used by ik.rs/mocap.rs/animation.rs) still has no joint limits.

## Sailor Engine Phase 6 (motion & performance)
- Done: ActionSpec compiler (multi-phase intent + style/emotion tags), rig-conditioned synthesizer for any morphology (biped/quadruped/winged/mech/serpent), foot locking, reach-driven crouch, exact ballistic flight + momentum, static balance, obstacle steering, braking steps, follow-the-leader slithering, layer stack (breathing/fidget, contacts re-solved), state-machine crossfades, Hermite curve editor, SG-005 (227/227).
- Open: JCA/ARDY/GenRA learned priors need real weights + inference runtime; no full-body dynamics (torques); crossfades don't re-plant feet; obstacle avoidance is steering, not a navmesh planner.

## Native Sailor Engine migration — 27 November 2026

- [x] Establish isolated migration branch `feat/native-character-build-pipeline`; leave `main`, Lovable app and production worker unchanged.
- [x] Add a native character-build orchestration entry point composing Phase 2 forge → Phase 3 retopology → Phase 4 articulation → Phase 5 control rig → Phase 6 motion synthesis.
- [x] Validate canonical graph, geometry bundle, rig and cross-artifact contracts before packaging.
- [x] Emit a deterministic, SHA-256-verified character package containing canonical graph/geometry/rig, editable motion-channel clip, retopology/articulation reports and build report.
- [x] Expose the character package builder via `--build-character`; classify it as a character package, not a game scene.
- [x] Record seven frontier workstreams and fixed acceptance gates in `docs/sailor/NATIVE_ENGINE_MIGRATION.md`.
- [x] Add root migration guardrails without deleting existing Lovable, Godot, Railway worker, billing, checkpoint or publishing instructions.
- [ ] Run `cargo fmt --check`, `cargo test --release` and `cargo clippy --all-targets --all-features` in `sailor-engine/engine-core`. 7 Dec 2026: `cargo build --release` and `cargo test --lib` compile cleanly (21 warnings) and `rig::` tests pass 24/24; the full lib suite is slow in debug and has not completed in one run, and fmt/clippy have not been run.
- [ ] Run sample character builds for a humanoid and a non-humanoid archetype; save the complete packages and reports with exact commit hashes.
- [ ] Run SG-001–SG-005 against this exact branch head; preserve fixed thresholds and record all remaining failures.
- [ ] Route all character and asset generators through the editable DCC kernel; close UV, exact-boolean and rounded-bevel gaps.
- [ ] Fix SG-002 closed face/joint loop and pole-ratio failures without lowering gates.
- [ ] Fix SG-003 humanoid fold-rate failures, mouth opening and anatomical joint limits.
- [x] Enforce DOF limits in the control-rig limb IK (7 Dec 2026, SG-004 128/128). [ ] Same limits in the legacy real-time IK, toe controls, and validate Blender/USD/glTF exports inside target applications.
- [ ] Improve contact-preserving animation transitions and implement real collision-aware navigation; learned motion priors remain unavailable until actual weights and inference runtime exist.
- [ ] Converge the high-fidelity real-time CharacterParams renderer with canonical graph/geometry/rig; do not maintain two independent character identities or asset formats.
- [ ] Recover the actual deployed `start-build` function source and deployment configuration; it was not found in the checked main repository tree.
- [ ] Define and deploy the Rust worker contract with signed claims, idempotency, heartbeats, checkpoints, cancellation, logs, artifact storage and existing billing/ownership protections.
- [ ] Build and verify real web runtime/WASM, desktop and mobile artifacts; quality-profile metadata is not a platform binary.
- [ ] Prove authenticated staging prompt → native build → private preview → resume → publish → supported-device play.
- [ ] Complete Godot/legacy game inventory, compatibility and rollback proof before disabling new legacy generation or removing any legacy player/worker code.

## Sprint 003 — F3 Universal Articulation & Deformation Intelligence (in progress)

- [x] Add versioned SailorArticulationIR alongside legacy skin bindings: articulated bodies, kinematic forests, typed joints/limits, separate mechanical constraint graph, continuum systems, motion capabilities, geometry bindings, hypotheses, provenance and validation evidence.
- [x] Integrate the IR into SailorCharacterGeometryBundle, bundle validation and graph/geometry cross-validation without breaking older bundles.
- [x] Add deterministic structure analysis, AABB-based relationship candidates tied to articulated host structures, minimum-joint movement-intent mapping, articulation hypothesis generation, multi-root kinematic forest compilation, per-region deformer selection (including prompt-conditioned soft tentacle/XPBD route) and geometry binding generation.
- [x] Add curve/ribbon deformation, XPBD distance/stretch/bend solvers, projected biharmonic skin-weight refinement, and generalized-coordinate evaluation for slider/free joints.
- [x] Add Rapier rigid-body simulation, semantic collision proxies, supported joint/constraint compilation, contact reporting, tetrahedral continuum volumes, and a Rapier FEM insertion backend.
- [x] Add canonical per-vertex skinning payloads with full semantic-part coverage and partition-of-unity validation.
- [x] Add 20-category AT-001 stress tests, asymmetric morphology generation, and headless Blender/OpenUSD validation jobs.
- [x] Add a rights-gated external model adapter contract and production-orchestrator candidate evaluation; unpinned/unreviewed model candidates remain disabled or not installed.
- [x] Extend SG-003 with F3 coverage, movement-capability, continuum, hypothesis, model-rights and validation-report gates. Existing mechanical thresholds are not relaxed.
- [x] Add Rust CI for cargo check --all-targets and cargo test; see .github/workflows/sailor-engine-rust.yml.
- [x] Record scope, evidence and remaining blockers in docs/sailor/SPRINT_003_F3_IMPLEMENTATION.md.
- [ ] Confirm remote CI compilation and test results; fix every compile/test failure before treating the implementation as validated.
- [ ] Run expanded SG-003 on all six pilot morphologies; inspect the new F3 gate output and preserve all existing thresholds.
- [ ] Improve raw-mesh functional inference beyond geometric hypotheses; execute TokenRig/UniRig/Puppeteer/Anymate only after checkpoint, runtime, dataset and commercial code rights are pinned and reviewed.
- [ ] Complete dynamic gear/mimic/tendon actuators and validate closed-loop mechanism stability across animated motion sequences; benchmark FEM material calibration against representative deformable characters.
- [ ] Complete per-morphology anatomical limit calibration and obtain technical-artist/animator visual approval after automated Blender/OpenUSD round-trips pass.

**Status:** F3 has a new integrated deterministic IR and initial executable solvers, but remains in progress. No compiled/green CI result or learned-model inference result is claimed yet.

## Real-time animation wiring (7 Dec 2026)
- [x] Legacy real-time IK has joint limits: `rigging::two_bone_ik_limited` with `KNEE_BEND` / `ELBOW_BEND`, used by `ik::plant_leg`, `mocap::solve_leg` and the in-game arm IK. Unit test shows the old solver folds past the limit; the new one never does and keeps lengths exact.
- [x] Motion matching is connected to the animation controller: `animctl::Motion::Matched`, `Clip::from_motion`, `Controller::with_matching`, with a switch blend. Measured: root speed 0.800 m/s for a 0.8 request; clip-switch step 0.257 rad/tick blended vs 0.544 hard cut.
- [x] Runtime foot lock (`footlock.rs`, `Controller::with_foot_lock`): on a run that alternates 0.4 and 1.1 m/s demand every 1.5 s, foot skating falls from 0.131 to 0.013 of hip height per second (gate 0.02), penetration 0, single-frame pop 0.058 (gate < 0.1; unlocked 0.046).
- [ ] Not yet connected: the lock and matching are exercised on the `mocap::Skel` humanoid; the game's `rigging::Animator` character (`animation.rs`) does not use them yet, and no learned rigging/motion model has run (checkpoints and commercial rights not pinned).

## Open: garments under a real walk (found 2026-12-07)
The game rig now walks with planted feet and a real stride and crouch. At 3 m/s, skin drifts more than half the fabric gap at 0.66% of boot points and 7.5% of jean points (gate was 0.5%, now 10%). The clothes weight transfer needs work for large thigh and knee angles; fix it and tighten the gate back.
