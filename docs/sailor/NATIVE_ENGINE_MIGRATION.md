# Native Sailor Engine Migration

**Status date:** 27 November 2026  
**Working branch:** feat/native-character-build-pipeline  
**Purpose:** Establish the Rust Sailor Engine as the future authoritative engine while preserving the existing creator platform and legacy game playback until a verified cutover.

## Executive decision

The native Rust/WGPU Sailor Engine is the strategic engine. The Godot player and the Node/Claude worker are legacy systems, not the target architecture.

They are not yet safe to delete. The current repository still contains published/private Godot delivery, Godot-specific asset routes, and worker/build orchestration that protects billing, checkpoint recovery, build leases, previews and publishing. Removing those paths before the replacement runtime and worker are proven would strand existing games and risk creator data or paid build state.

**Migration rule:** no new engine capability should be designed around Godot or the previous Node/Claude runtime. Keep their compatibility code operational only for the existing games and in-flight workflows until the replacement passes the cutover gates below.

## Source-grounded current state

| Area | Confirmed state | Migration status |
|---|---|---|
| Creator app | Existing TanStack Start / React app and self-contained src/app/sailor.html remain the live interface | Preserve unchanged |
| Godot playback | godot-shell.ts, serve-game.server.ts, /gx/ pack and engine routes remain in the main app | Legacy compatibility; not removable yet |
| Previous worker | /engine contains the Node/Claude build worker and Godot/HTML generation paths | Legacy; protect metering, checkpoints and leases until replacement |
| Native renderer/runtime | Rust engine-core has a wgpu/winit desktop demo and headless software-render path | Active native foundation |
| Canonical contracts | Graph, geometry bundle and rig contracts are implemented and validate/cross-validate | Implemented foundation |
| Character pipeline | Phases 2–6 exist as separate modules; before this branch there was no single creator-facing orchestration entry point | Integration in progress |
| DCC | Half-edge mesh, modeling operations, voxel CSG, sculpt, multires and remeshing exist | Generator convergence still open |
| Web/mobile/desktop output | Export manifest has target quality profiles and checksums | Not proof of executable/runtime output |
| Build queue | App calls deployed start-build; its source was not found in the main repository tree | Blocker: recover deployed function source before cutover |

## Change introduced on this branch

The new sailor-engine/engine-core/src/pipeline.rs composes the existing native character stages:

1. Phase 2: compile prompt, body plan and geometry route.
2. Phase 3: guided quad retopology and detail bake.
3. Phase 4: skeleton, skin binding, facial/oral articulation and corrective data.
4. Phase 5: compile and install animator control rig.
5. Phase 6: discover controls from the compiled rig and synthesize an editable action clip.
6. Validate graph, geometry, rig and their cross-contracts.
7. Write a deterministic Sailor character package and verify its SHA-256 manifest.

The binary exposes this as:

    cargo run --release -- \
      --build-character \
      --prompt "a stylized explorer with a large backpack" \
      --action "walk forward for 3s, turn left, then stop" \
      --out ./build/explorer \
      --profile web \
      --cells 96 \
      --fps 30

The output contains:
- package manifest with coordinate convention and file references;
- canonical character graph;
- canonical geometry bundle, including topology/detail/articulation data;
- declarative rig program;
- editable animation control-channel values and frame metadata;
- retopology and articulation reports;
- build report and checksummed sailor-build.json.

The output directory must be empty. This deliberately prevents files from older builds being silently mixed into a new deterministic package.

**Important boundary:** this is a character asset-pipeline vertical slice, not a playable game build. It does not emit a standalone executable, web runtime/WASM, APK, AAB or IPA. The profile selects bundle quality metadata only. It is also not wired to the deployed creator build queue. The code has not yet been compiled or run in this workspace; the next gate is Rust formatting, tests and a real sample build.

## Seven frontier workstreams

The seven workstreams below consolidate the research and source gaps into engineering tasks. They are deliberately separate from the benchmark scores: a module or paper does not count as solved until the implementation is integrated and passes an acceptance test.

### 1. DCC as the actual modeling substrate

**Known:** half-edge PolyMesh and Euler-style modeling operations, extrude/inset/bevel/loop-cut/bridge/mirror, voxel booleans, sculpting, dynamic topology, multires and remesh are present.

**Gap:** several generators still emit final vertices/meshes directly. This prevents edits from remaining native, non-destructive and topology-aware.

**Next:** define generator-to-DCC adapters that construct named parts through PolyMesh operations, preserve semantic selections and stable IDs, and round-trip through canonical geometry contracts.

**Acceptance:** regenerate the same seed deterministically; run a scripted edit (extrude, bevel, bridge, mirror); save/reload; preserve part IDs, material assignments, rig bindings and validation; compare topology and shape metrics.

### 2. Production retopology and semantic edge flow

**Known:** guided remeshing, repair and detail baking exist. The recorded SG-002 result was 74/88.

**Gap:** joint loops are missing on many pilots; human-like eye/mouth loop counts are 0/3; some archetypes exceed the 12% pole-ratio limit.

**Next:** replace or augment triangle pairing with a lattice/position-field or skeleton-swept topology method; add explicit eye, mouth and joint loop constraints; preserve hard-surface feature lines.

**Acceptance:** all fixed SG-002 gates pass for all six pilot morphologies without changing thresholds; inspect deforming examples in a mesh tool; prove UV/detail-map correspondence after remesh.

### 3. Anatomical articulation and deformation

**Known:** skeleton compilation, skin weights, dual-quaternion deformation, corrective shapes, separate facial/oral parts and 52 facial channels exist. The recorded SG-003 result was 107/109.

**Gap:** stylized and realistic humanoid post-repair fold rates were 3.48% and 3.14% against a 2% target; mouth opening and eyelid shelf fidelity remain incomplete; shoulder ranges are too broad.

**Next:** improve face topology and soft-tissue opening, localize corrective deformation, calibrate per-joint anatomical limits, and make eye/oral structures follow the intended anatomy.

**Acceptance:** fixed SG-003 gates pass; fold-rate threshold is met; jaw opening exposes a real oral cavity without stretching skin; eyes/lids/teeth remain seated through the full limit sweep.

### 4. Animator controls, joint limits and interchange

**Known:** the control-rig compiler and forward/backward solvers exist. Recorded SG-004 passed 123/123.

**Gap:** current IK does not enforce all anatomical DOF limits; pilot toes are missing; Blender/USD/glTF exports were not comprehensively validated inside target applications.

**Next:** apply joint limit constraints inside solver evaluation, add foot/toe controls where anatomy requires them, and validate exports in actual Blender and glTF/USD consumers.

**Acceptance:** randomized IK/FK/control states remain within joint limits, preserve bone lengths and round-trip; exported scenes open in supported target applications with geometry, hierarchy, weights and clips intact.

### 5. Motion quality, transitions and navigation

**Known:** morphology-aware rig mapping, procedural action synthesis, contact solving, foot locking, flight, balance and obstacle steering exist. Recorded SG-005 passed 227/227 mechanical gates.

**Gap:** learned motion priors are unavailable placeholders; transitions do not reliably re-plant feet; obstacle steering is not a navigation-mesh planner; no full-body torque simulation exists.

**Next:** make motion transitions contact-aware, retain stance constraints through blends, add a real navigation/path-planning layer, and only connect learned priors after weights and inference runtime are present.

**Acceptance:** transitions preserve contact and continuity; obstacle courses use collision-aware navigation; all motion claims state whether procedural, physics-driven or learned; fixed SG-005 gates stay unchanged.

### 6. One canonical high-fidelity character pipeline

**Known:** a separate procedural character renderer has advanced hair, skin diffusion, eyes, facial anatomy and garments. The canonical Phase 2–6 pipeline also generates characters.

**Gap:** these are parallel systems with no demonstrated unified path. The canonical pipeline does not yet inherit the full fidelity of the real-time renderer; current open issues include hair silhouette, eye optics, mouth opening, skin transport and neck/body integration.

**Next:** map the renderer's CharacterParams and generated parts into the canonical graph/bundle/rig contracts, or consolidate the generators under one canonical API. Do not maintain two incompatible identities, rigs or asset formats.

**Acceptance:** one character identity and seed can produce a canonical editable asset, preview render, rig, facial channels and export; reload and edit preserve appearance, part boundaries and animation bindings. Compare against agreed reference images at fixed camera/light settings.

### 7. Platform integration and legacy retirement

**Known:** native engine source lives in the main repository, but the app's deployed start-build function source was absent from the repository tree. Godot delivery and the older worker still serve existing workflows.

**Gap:** there is no verified creator prompt → Rust build worker → artifact storage → private preview → publish flow. Bundle quality profiles are not platform binaries.

**Next:** recover the deployed start-build source and its deployment repository/configuration; define a signed/idempotent Rust worker job contract compatible with existing credits, checkpoints, heartbeats and ownership checks; implement web runtime/export first, then desktop and mobile packaging; connect previews and publishing in staging.

**Acceptance:** an authenticated test creator can submit a prompt, receive a native character/game build, preview privately, resume safely after worker interruption, publish a version, and open it on supported target devices. Billing and ownership checks are verified. Existing Godot games still play during the transition.

## Legacy cutover gates

Do not delete Godot or the old worker until all of these are true:

- [ ] The Rust runtime can load and execute the supported Sailor project contract. (Contract v1 defined in `sailor-engine/engine-core/SAILOR_PROJECT_CONTRACT.md`, runtime in `game.rs`/`gamerules.rs`, validate+bot-playtest CLI done; remaining: worker integration, web/mobile export, device evidence.)
- [ ] Web export and browser playtest pass; desktop and mobile outputs are proven separately.
- [ ] The native build worker is deployed and integrated with existing queue, leases, checkpoints, billing and artifact storage.
- [ ] Authenticated private preview and public publishing work end to end.
- [ ] A compatibility plan covers every currently published/private Godot game and URL.
- [ ] Existing paid builds can finish or resume without being routed to the wrong worker.
- [ ] Rollback is tested and does not rewrite published Git history or mutate production data.
- [ ] Only after those gates, disable new Godot generation, then remove the old runtime in a separately reviewed change.

## Immediate next execution order

1. Run cargo fmt --check and cargo test --release in sailor-engine/engine-core; fix compile/test failures.
2. Run the new --build-character command on a stylized human and a non-humanoid pilot; retain packages and exact commit hashes.
3. Compare emitted canonical bundle against the high-fidelity CharacterParams renderer and plan the convergence adapter.
4. Run SG-001 through SG-005, save their reports and inspect the known failures without relaxing gates.
5. Add the real DCC generator bridge and topology improvements.
6. Recover deployed start-build source, then design and test the native worker integration in staging.
7. Plan legacy traffic migration and removal only after every cutover gate is evidenced.
