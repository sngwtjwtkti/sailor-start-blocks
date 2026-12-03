"""Sailor TRELLIS.2 on Modal.  STATUS: UNTESTED (never deployed; no GPU/network in the dev sandbox).

Pay-per-use by construction: scales to zero, GPU billed per second only while a job runs,
scaledown_window kept tiny so there is no idle tail. Weights live on a persistent Volume so they are
downloaded once, not on every cold start.

Run (on a machine with Python):
    pip install modal
    modal token set --token-id <id> --token-secret <secret>      # token comes from modal.com/settings
    modal run modal_app.py --images ref1.png,ref2.png            # benchmark: prints seconds + est. $ per run
    modal deploy modal_app.py                                    # only after the benchmark passes

Set a Workspace budget at modal.com/settings/usage BEFORE the first run. Never commit tokens.
Rates below are Modal's published per-second prices (verify at modal.com/pricing before trusting estimates).
"""
import io
import json
import os
import time

import modal

GPU = os.environ.get("SAILOR_GPU", "A100-80GB")  # TRELLIS.2 is only verified on A100/H100 by its authors
RATE_PER_SEC = {"A100-80GB": 0.000694, "H100": 0.001097}.get(GPU, 0.000694)
MODEL = "microsoft/TRELLIS.2-4B"

app = modal.App("sailor-trellis2")
weights = modal.Volume.from_name("sailor-trellis2-weights", create_if_missing=True)

image = (
    modal.Image.from_registry("nvidia/cuda:12.4.1-devel-ubuntu22.04", add_python="3.11")
    .apt_install("git", "wget", "build-essential", "ninja-build", "libgl1", "libglib2.0-0", "clang", "libjpeg-dev", "libeigen3-dev")
    .pip_install("torch==2.6.0", "torchvision==0.21.0", index_url="https://download.pytorch.org/whl/cu124")
    # setup.sh --basic did not leave these importable in the image (tqdm was missing at startup), so install them explicitly.
    .pip_install("imageio", "imageio-ffmpeg", "tqdm", "easydict", "opencv-python-headless", "ninja", "trimesh",
                 "transformers", "tensorboard", "pandas", "lpips", "zstandard", "kornia", "timm", "pillow", "numpy",
                 "huggingface_hub", "scipy", "einops", "safetensors")
    .run_commands("git clone -b main https://github.com/microsoft/TRELLIS.2.git --recursive /opt/TRELLIS.2")
    # setup.sh printed its usage text and installed nothing in the image (cumesh etc. were missing at startup),
    # so run the same install commands it contains, directly. Any failure fails the build.
    .env({"TORCH_CUDA_ARCH_LIST": "8.0;9.0", "MAX_JOBS": "8"})
    .run_commands(
        "mkdir -p /tmp/extensions",
        "pip install ninja packaging wheel setuptools",
        "pip install flash-attn==2.7.3 --no-build-isolation",
        "git clone -b v0.4.0 https://github.com/NVlabs/nvdiffrast.git /tmp/extensions/nvdiffrast && pip install /tmp/extensions/nvdiffrast --no-build-isolation",
        "git clone -b renderutils https://github.com/JeffreyXiang/nvdiffrec.git /tmp/extensions/nvdiffrec && pip install /tmp/extensions/nvdiffrec --no-build-isolation",
        "git clone https://github.com/JeffreyXiang/CuMesh.git /tmp/extensions/CuMesh --recursive && pip install /tmp/extensions/CuMesh --no-build-isolation",
        "git clone https://github.com/JeffreyXiang/FlexGEMM.git /tmp/extensions/FlexGEMM --recursive && pip install /tmp/extensions/FlexGEMM --no-build-isolation",
        "cp -r /opt/TRELLIS.2/o-voxel /tmp/extensions/o-voxel && pip install /tmp/extensions/o-voxel --no-build-isolation",
        "pip install git+https://github.com/EasternJournalist/utils3d.git",
        "python -c 'import cumesh, o_voxel, flex_gemm, nvdiffrast, flash_attn; print(\"extensions import ok\")'",
        gpu=GPU,
    )
    # The released pipeline.json asks for briaai/RMBG-2.0 as background remover: gated AND CC BY-NC (not usable commercially).
    # Use ZhengPeng7/BiRefNet (MIT, same architecture, the class default) instead. Last layer so earlier layers stay cached.
    .run_commands(
        r"""sed -i 's|model_name, trust_remote_code=True|"ZhengPeng7/BiRefNet", trust_remote_code=True, torch_dtype="float32"|' /opt/TRELLIS.2/trellis2/pipelines/rembg/BiRefNet.py""",
        r"""grep -q 'torch_dtype="float32"' /opt/TRELLIS.2/trellis2/pipelines/rembg/BiRefNet.py""",
    )
    # transformers 5.x restructured DINOv3ViTModel (no `.layer`); TRELLIS.2's DINOv3 wrapper expects the 4.x layout. Own layer so the CUDA builds stay cached.
    .pip_install("transformers>=4.56,<5")
    .env({
        "HF_HOME": "/weights/hf",
        "OPENCV_IO_ENABLE_OPENEXR": "1",
        "PYTORCH_CUDA_ALLOC_CONF": "expandable_segments:True",
        "PYTHONPATH": "/opt/TRELLIS.2",
    })
)


@app.cls(
    image=image,
    gpu=GPU,
    volumes={"/weights": weights},
    # TRELLIS.2 loads Meta DINOv3 (gated on Hugging Face). Modal secret `hf-token` must hold HF_TOKEN from an account that accepted the licence.
    secrets=[modal.Secret.from_name("hf-token")],
    scaledown_window=5,  # default is 60 s of billed idle; we keep 5 s
    timeout=900,
    max_containers=2,    # hard ceiling on parallel spend
)
class Trellis:
    @modal.enter()
    def load(self):
        t0 = time.time()
        from trellis2.pipelines import Trellis2ImageTo3DPipeline  # per README

        self.pipe = Trellis2ImageTo3DPipeline.from_pretrained(MODEL)
        self.pipe.cuda()  # moves in place and returns None in this codebase; do not chain
        weights.commit()  # persist downloaded weights for the next cold start
        self.load_seconds = round(time.time() - t0, 1)

    @modal.method()
    def generate(self, image_bytes: bytes, resolution: int = 512, triangles: int = 150_000) -> dict:
        import o_voxel
        from PIL import Image

        t0 = time.time()
        img = Image.open(io.BytesIO(image_bytes)).convert("RGBA")
        # Resolution selection: the README lists 512/1024/1536 pipelines; the exact selector is not
        # confirmed here. Try the documented-style kwarg, else fall back to the default pipeline and say so.
        note = ""
        try:
            mesh = self.pipe.run(img, pipeline_type=str(resolution))[0]
        except TypeError:
            mesh = self.pipe.run(img)[0]
            note = "pipeline_type kwarg rejected; ran default pipeline (resolution NOT applied)"
        t_gen = time.time() - t0
        mesh.simplify(16777216)  # nvdiffrast limit, per README
        glb = o_voxel.postprocess.to_glb(
            vertices=mesh.vertices, faces=mesh.faces, attr_volume=mesh.attrs, coords=mesh.coords,
            attr_layout=mesh.layout, voxel_size=mesh.voxel_size,
            aabb=[[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]],
            decimation_target=triangles, texture_size=4096,
            remesh=True, remesh_band=1, remesh_project=0, verbose=False,
        )
        out = "/tmp/out.glb"
        glb.export(out, extension_webp=False)  # plain PNG textures: readable by the Rust engine's glTF loader
        t_total = time.time() - t0
        with open(out, "rb") as f:
            data = f.read()
        return {
            "glb": data, "resolution": resolution, "note": note,
            "gen_seconds": round(t_gen, 1), "total_seconds": round(t_total, 1),
            "load_seconds": self.load_seconds,
        }


# The token-gated web endpoint needs the Modal secret `sailor-gpu` (SAILOR_GPU_TOKEN). It is only registered when SAILOR_DEPLOY_ENDPOINT=1,
# so benchmarks run without creating any secret in your Modal account.
if os.environ.get("SAILOR_DEPLOY_ENDPOINT") == "1":
    @app.function(image=modal.Image.debian_slim(python_version="3.11").pip_install("fastapi[standard]"),
                  secrets=[modal.Secret.from_name("sailor-gpu")], timeout=900)
    @modal.fastapi_endpoint(method="POST")
    async def image_to_3d(request: "fastapi.Request", resolution: int = 512):
        """POST PNG bytes with `Authorization: Bearer <SAILOR_GPU_TOKEN>`; returns the GLB. Needs Modal secret `sailor-gpu`."""
        import hmac
        from fastapi import Response
        tok = request.headers.get("authorization", "").removeprefix("Bearer ").strip()
        want = os.environ.get("SAILOR_GPU_TOKEN", "")
        if not want or not hmac.compare_digest(tok, want):
            return Response("unauthorized", status_code=401)
        png = await request.body()
        if not (0 < len(png) <= 20_000_000) or resolution not in (512, 1024, 1536):
            return Response("bad request", status_code=400)
        r = await Trellis().generate.remote.aio(png, resolution)
        return Response(r["glb"], media_type="model/gltf-binary",
                        headers={"x-gen-seconds": str(r["gen_seconds"]), "x-total-seconds": str(r["total_seconds"])})


@app.local_entrypoint()
def main(images: str, out_dir: str = "bench_out"):
    """Benchmark: for each reference image run a 512 draft and a 1024 final, report real seconds and est. cost."""
    os.makedirs(out_dir, exist_ok=True)
    t = Trellis()
    rows = []
    for path in images.split(","):
        data = open(path, "rb").read()
        for res in (512, 1024):
            w0 = time.time()
            r = t.generate.remote(data, res)  # wall time here includes any cold start
            wall = round(time.time() - w0, 1)
            name = os.path.join(out_dir, f"{os.path.basename(path)}.{res}.glb")
            open(name, "wb").write(r.pop("glb"))
            r.update(image=path, wall_seconds=wall, est_usd_compute_only=round(r["total_seconds"] * RATE_PER_SEC, 4))
            rows.append(r)
            print(json.dumps(r))
    print("\nTARGETS: draft <= $0.02, final <= $0.05. est_usd_compute_only excludes cold-start load_seconds;")
    print("add load_seconds * rate when a job hits a cold container:", RATE_PER_SEC, "USD/s on", GPU)
