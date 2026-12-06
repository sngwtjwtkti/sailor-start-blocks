# Private Modal GPU wiring

The native engine has a private Modal SDK connection, not a public GPU endpoint. It preserves the app, accounts, credits, jobs, previews, all native characters and legacy playback. External character generation remains prohibited: only props, vehicles and environment assets are accepted by this optional model adapter. This is a manual asset tool, **not connected to the deployed creator build queue**; never invoke it there until metering/checkpoints are integrated.

## Native commands

From `sailor-engine/engine-core`:

```sh
cargo run -- --modal-gpu configure
cargo run -- --modal-gpu smoke
cargo run -- --modal-gpu generate --image /path/reference.png --out /path/new.glb --resolution 512 --seed 42 --asset-kind prop
```

- `configure` is offline, checks credential presence only, never allocates a GPU, and never claims a deployment or GPU run succeeded.
- `smoke` performs one paid, real CUDA allocation/computation/readback and reports actual GPU/VRAM/CUDA evidence.
- `generate` sends private reference bytes using authenticated class RPC, validates the returned GLB/checksum, exclusively creates a new output and returns its verified local path. No public image URLs or browser credentials. No automatic retry on a paid call.
- Generated GLBs feed the existing native `--look-render --glb` path. Arbitrary-mesh rigging/retopology and live game generation remain separate gates.

Without compiling the renderer:

```sh
printf '{"mode":"configure"}' | python3 sailor-engine/tools/trellis2/modal_worker.py
```

## Credential handoff and deployment

1. Set a Modal workspace GPU budget/spend alert before deploying or running any smoke test.
2. Supply MODAL_TOKEN_ID and MODAL_TOKEN_SECRET securely from Modal Settings → API tokens. Never paste tokens in chat, source files or command arguments.
3. For TRELLIS dependencies, supply HF_TOKEN from Hugging Face Settings → Access Tokens. The account needs approved access to the exact gated DINOv3/RMBG repositories; a token does not replace commercial-use licence approval.
4. Use the Hugging Face token in a Modal secret named `sailor-huggingface`, key HF_TOKEN. The native client uses only Modal tokens; Hugging Face credentials stay in the GPU service.
5. Create an isolated client with `python3 -m venv sailor-engine/tools/trellis2/.venv`, then install with `sailor-engine/tools/trellis2/.venv/bin/python -m pip install -r sailor-engine/tools/trellis2/requirements-modal.txt`. The native command automatically uses that interpreter when present.
6. First deploy only the private GPU connection: `sailor-engine/tools/trellis2/.venv/bin/python -m modal deploy sailor-engine/tools/trellis2/smoke_app.py`. It needs no Hugging Face token or model downloads. Deploy the separate TRELLIS service with the same interpreter and `-m modal deploy sailor-engine/tools/trellis2/modal_app.py` only after its rights/weight gate is cleared. CUDA image construction for TRELLIS can itself incur GPU charges.
7. Run `--modal-gpu smoke` and retain its actual output. Import-only tests and `configure` are not hardware proof.

## Rights and reproducibility gate

Source and primary model revisions are pinned. Generation remains deliberately disabled in manifest.json, as it was before this wiring:

- Review checkpoint/dependency commercial-inference rights, not only the MIT top-level repository.
- Pin and approve sparse-decoder, DINOv3 and RMBG dependency revisions.
- Record actual primary model file SHA-256 values in checkpoint_files_sha256 and its canonical-JSON inventory digest in checkpoint_digest.
- Only then set inference_rights_approved to true, execution to Ready, and redeploy the reviewed manifest.

The GPU verifies downloaded primary checkpoint bytes before loading; dependency snapshots use reviewed immutable revisions. The upstream installer still builds some dependency packages from its declared repositories; retain their exact source/wheel build evidence during first deployment before commercial certification.

## Spend and reliability

A100-80GB, zero minimum containers, one maximum container, the SDK's minimum two-second scaledown window, 900-second generation timeout, no retries. Weights use a persistent private volume. CUDA image builds, cold loading, downloads and scaledown time are not free. Outputs report timing, not invented prices. Hardcoded rates and silent resolution fallbacks have been removed. Wiring is not evidence of affordability or art quality.

## Tests

```sh
python3 -m unittest discover -s sailor-engine/tools/trellis2 -p 'test_*.py' -v
cargo test --manifest-path sailor-engine/engine-core/Cargo.toml modal_gpu::tests
bunx vitest run src/test/modal-gpu.test.ts --maxWorkers=2
```

External-service mocks verify blocked provider lookups, exact artifact/checksum handling, preservation of existing output and no retries. They do not claim a real deployment, TRELLIS generation or hardware GPU success.

## Verified connection

The separate private `sailor-gpu` service was deployed on 2 December 2026. A real call through `engine-core --modal-gpu smoke` returned NVIDIA A100-SXM4-80GB, CUDA 12.4 and a successful calculation/readback. Non-secret source-hashed evidence is in `docs/sailor/modal-gpu-evidence.json`. This establishes GPU connectivity/computation only, not native WGPU render quality or TRELLIS generation.