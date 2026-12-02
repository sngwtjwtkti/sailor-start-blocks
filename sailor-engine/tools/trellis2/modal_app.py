"""Private pay-per-job Modal GPU service for Sailor's native long-tail assets.

No public web endpoint. Deployment identity is Modal's own token authentication.
Run the GPU smoke test first; generation stays behind the existing rights gate.
No paid build queue, billing, frontend, or hero-character path is changed here.
"""
import hashlib
import io
import json
import os
import tempfile
import time
from pathlib import Path
import modal
from config import (APP_NAME, GPU, MODEL, CODE_REVISION, MODEL_REVISION, PIPELINES,
                    MAX_IMAGE_BYTES, MAX_IMAGE_PIXELS, MAX_GLB_BYTES,
                    load_manifest, require_generation_approval, validate_glb, validate_request)

app = modal.App(APP_NAME)
weights = modal.Volume.from_name("sailor-trellis2-weights", create_if_missing=True)
base_image = (
    modal.Image.from_registry("nvidia/cuda:12.4.1-devel-ubuntu22.04", add_python="3.10")
    .apt_install("git", "wget", "build-essential", "ninja-build", "libgl1", "libglib2.0-0", "libjpeg-dev", "sudo")
    .pip_install("torch==2.6.0", "torchvision==0.21.0", index_url="https://download.pytorch.org/whl/cu124")
)
image = (
    base_image
    .run_commands(
        f"git clone https://github.com/microsoft/TRELLIS.2.git /opt/TRELLIS.2 && "
        f"git -C /opt/TRELLIS.2 checkout {CODE_REVISION} && git -C /opt/TRELLIS.2 submodule update --init --recursive"
    )
    # No --new-env: Modal already supplies Python. Official setup uses sudo during --basic.
    .run_commands(
        "cd /opt/TRELLIS.2 && bash -c 'source ./setup.sh --basic --flash-attn --nvdiffrast --nvdiffrec --cumesh --o-voxel --flexgemm'",
        gpu=GPU,
    )
    .env({"HF_HOME": "/weights/hf", "OPENCV_IO_ENABLE_OPENEXR": "1",
          "PYTORCH_CUDA_ALLOC_CONF": "expandable_segments:True", "PYTHONPATH": "/opt/TRELLIS.2:/root"})
    .add_local_file(Path(__file__).with_name("config.py"), "/root/config.py", copy=True)
    .add_local_file(Path(__file__).with_name("manifest.json"), "/root/manifest.json", copy=True)
)

@app.function(image=base_image, gpu=GPU, timeout=120, max_containers=1,
              min_containers=0, scaledown_window=2, retries=0)
def gpu_smoke() -> dict:
    """A real CUDA allocation/computation/readback, not a simulated availability flag."""
    import torch
    if not torch.cuda.is_available():
        raise RuntimeError("CUDA device unavailable")
    start = time.monotonic()
    a = torch.arange(1024, device="cuda", dtype=torch.float32)
    result = (a * 2 + 1).sum().item()
    torch.cuda.synchronize()
    if result != 1048576.0:
        raise RuntimeError("GPU computation/readback mismatch")
    return {"ok": True, "gpu_run_verified": True, "gpu_name": torch.cuda.get_device_name(0),
            "vram_bytes": torch.cuda.get_device_properties(0).total_memory,
            "cuda": torch.version.cuda, "seconds": round(time.monotonic()-start, 3)}

@app.cls(image=image, gpu=GPU, volumes={"/weights": weights},
         secrets=[modal.Secret.from_name("sailor-huggingface", required_keys=["HF_TOKEN"])],
         scaledown_window=2, min_containers=0, max_containers=1, timeout=900, retries=0)
class Trellis:
    def _load(self):
        if hasattr(self, "pipe"):
            return
        from huggingface_hub import snapshot_download
        from trellis2.pipelines import Trellis2ImageTo3DPipeline
        manifest = load_manifest()
        require_generation_approval(manifest)
        start = time.monotonic()
        root = Path(snapshot_download(MODEL, revision=MODEL_REVISION))
        # Verify the reviewed SHA-256 inventory against the actual model bytes before loading.
        for name, expected in manifest["checkpoint_files_sha256"].items():
            file = root / name
            with file.open("rb") as source:
                accumulator = hashlib.sha256()
                for chunk in iter(lambda: source.read(1024 * 1024), b""):
                    accumulator.update(chunk)
                digest = accumulator.hexdigest()
            if digest != expected:
                raise RuntimeError("Downloaded checkpoint checksum mismatch")
        config = json.loads((root/"pipeline.json").read_text())
        for key, value in config["args"]["models"].items():
            if value.startswith("microsoft/TRELLIS-image-large/"):
                repo = "microsoft/TRELLIS-image-large"
                dep = manifest["model_dependencies"][repo]
                dep_root = snapshot_download(repo, revision=dep["revision"])
                config["args"]["models"][key] = str(Path(dep_root)/value.removeprefix(repo+"/"))
        for name in ("image_cond_model", "rembg_model"):
            repo = config["args"][name]["args"]["model_name"]
            dep = manifest["model_dependencies"][repo]
            config["args"][name]["args"]["model_name"] = snapshot_download(repo, revision=dep["revision"])
        # The original snapshot is immutable; edited local config is a separate temporary copy.
        with tempfile.NamedTemporaryFile(mode="w", suffix=".json", dir=root, delete=False) as file:
            json.dump(config,file); config_name=Path(file.name).name
        try:
            self.pipe = Trellis2ImageTo3DPipeline.from_pretrained(str(root), config_file=config_name).cuda()
        finally:
            (root/config_name).unlink(missing_ok=True)
        weights.commit()
        self.load_seconds = round(time.monotonic()-start, 3)

    @modal.method()
    def generate(self, image_bytes: bytes, resolution: int = 512, seed: int = 42) -> dict:
        from PIL import Image
        import torch
        import o_voxel
        require_generation_approval(load_manifest())
        validate_request({"resolution": resolution, "seed": seed})
        if not isinstance(image_bytes, bytes) or not 0 < len(image_bytes) <= MAX_IMAGE_BYTES:
            raise ValueError("Reference image size is invalid")
        Image.MAX_IMAGE_PIXELS = MAX_IMAGE_PIXELS
        with Image.open(io.BytesIO(image_bytes)) as source:
            if source.width*source.height > MAX_IMAGE_PIXELS or source.format not in ("PNG", "JPEG", "WEBP"):
                raise ValueError("Reference image dimensions/format are invalid")
            source.load()
            reference = source.convert("RGBA")
        self._load()
        start = time.monotonic()
        with torch.inference_mode():
            mesh = self.pipe.run(reference, seed=seed, pipeline_type=PIPELINES[resolution])[0]
            mesh.simplify(16777216)
            glb = o_voxel.postprocess.to_glb(
                vertices=mesh.vertices, faces=mesh.faces, attr_volume=mesh.attrs, coords=mesh.coords,
                attr_layout=mesh.layout, voxel_size=mesh.voxel_size,
                aabb=[[-0.5,-0.5,-0.5],[0.5,0.5,0.5]],
                decimation_target=1_000_000, texture_size=4096,
                remesh=True, remesh_band=1, remesh_project=0, verbose=False,
            )
            with tempfile.TemporaryDirectory(prefix="sailor-glb-") as directory:
                path=Path(directory)/"asset.glb"
                glb.export(str(path), extension_webp=True)
                if path.stat().st_size > MAX_GLB_BYTES:
                    raise ValueError("Generated asset exceeds the native offline size budget")
                data=path.read_bytes()
        checksum=validate_glb(data)
        torch.cuda.synchronize()
        return {"ok": True, "glb": data, "resolution": resolution, "seed": seed,
                "sha256": checksum, "bytes": len(data), "gpu_seconds": round(time.monotonic()-start,3),
                "load_seconds": self.load_seconds}

@app.local_entrypoint()
def main(smoke: bool = False):
    if not smoke:
        raise ValueError("Use --smoke for a GPU check; use the native JSON worker for approved asset generation")
    print(json.dumps(gpu_smoke.remote()))