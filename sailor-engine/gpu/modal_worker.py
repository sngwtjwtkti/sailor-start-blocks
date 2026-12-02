"""Sailor GPU worker on Modal: image -> 3D character reference (TRELLIS.2, MIT licence).

Deploy once:   modal deploy sailor-engine/gpu/modal_worker.py
Call:          modal run sailor-engine/gpu/modal_worker.py --image path/to/front.png --out ref.glb

Secrets: create a Modal secret named `sailor-gpu` with SAILOR_GPU_TOKEN=<long random string>; the web endpoint refuses requests without it.
NOT YET RUN: the image build compiles several CUDA packages (setup.sh from the TRELLIS.2 README) and has never been executed.
The first deploy is the test; expect to fix build errors there. Install steps and the Python API are from https://github.com/microsoft/TRELLIS.2.
"""
import hmac, io, os
import modal

app = modal.App("sailor-gpu")
weights = modal.Volume.from_name("sailor-weights", create_if_missing=True)

image = (
    modal.Image.from_registry("nvidia/cuda:12.4.1-devel-ubuntu22.04", add_python="3.10")
    .apt_install("git", "libgl1", "libglib2.0-0", "ninja-build")
    .pip_install("torch==2.6.0", "torchvision", index_url="https://download.pytorch.org/whl/cu124")
    .run_commands(
        "git clone -b main https://github.com/microsoft/TRELLIS.2.git --recursive /opt/TRELLIS.2",
        "cd /opt/TRELLIS.2 && . ./setup.sh --basic --flash-attn --nvdiffrast --nvdiffrec --cumesh --o-voxel --flexgemm",
    )
    .env({"HF_HOME": "/weights/hf", "OPENCV_IO_ENABLE_OPENEXR": "1", "PYTORCH_CUDA_ALLOC_CONF": "expandable_segments:True", "PYTHONPATH": "/opt/TRELLIS.2"})
    .pip_install("fastapi[standard]")
)


@app.cls(gpu="L40S", image=image, volumes={"/weights": weights}, timeout=900, scaledown_window=120)
class Trellis:
    @modal.enter()
    def load(self):
        from trellis2.pipelines import Trellis2ImageTo3DPipeline
        self.pipe = Trellis2ImageTo3DPipeline.from_pretrained("microsoft/TRELLIS.2-4B")
        self.pipe.cuda()

    @modal.method()
    def image_to_glb(self, png: bytes, texture_size: int = 4096) -> bytes:
        """One image in, one PBR-textured GLB out (the look/shape reference that the rig base is fitted to)."""
        from PIL import Image
        import o_voxel
        img = Image.open(io.BytesIO(png)).convert("RGBA")
        mesh = self.pipe.run(img)[0]
        mesh.simplify(16777216)  # nvdiffrast limit, from the README
        glb = o_voxel.postprocess.to_glb(
            vertices=mesh.vertices, faces=mesh.faces, attr_volume=mesh.attrs, coords=mesh.coords, attr_layout=mesh.layout,
            voxel_size=mesh.voxel_size, aabb=[[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]],
            decimation_target=1_000_000, texture_size=int(texture_size), remesh=True, remesh_band=1, remesh_project=0, verbose=False)
        buf = io.BytesIO(); glb.export(buf, file_type="glb", extension_webp=True)
        return buf.getvalue()


@app.function(image=image, secrets=[modal.Secret.from_name("sailor-gpu")], timeout=900)
@modal.fastapi_endpoint(method="POST")
async def image_to_3d(request: "fastapi.Request"):
    """POST the PNG as the body with `Authorization: Bearer <SAILOR_GPU_TOKEN>`; returns the GLB."""
    from fastapi import Response
    tok = request.headers.get("authorization", "").removeprefix("Bearer ").strip()
    want = os.environ.get("SAILOR_GPU_TOKEN", "")
    if not want or not hmac.compare_digest(tok, want):
        return Response("unauthorized", status_code=401)
    png = await request.body()
    if not (0 < len(png) <= 20_000_000):
        return Response("bad image", status_code=400)
    glb = await Trellis().image_to_glb.remote.aio(png)
    return Response(glb, media_type="model/gltf-binary")


@app.local_entrypoint()
def main(image_path: str = "front.png", out: str = "ref.glb"):
    data = open(image_path, "rb").read()
    open(out, "wb").write(Trellis().image_to_glb.remote(data))
    print("wrote", out)
