"""Sailor text->body-motion on Modal using NVIDIA Kimodo (SOMA checkpoint, NVIDIA Open Model License, Apache-2.0 code).
STATUS: UNTESTED (never deployed). Facts below come from the Kimodo docs: `kimodo_gen "<prompt>" --model Kimodo-SOMA-RP-v1 --duration N
--seed S --output <stem> --bvh [--bvh_standard_tpose]`, ~17 GB VRAM, and the text encoder is the GATED meta-llama/Meta-Llama-3-8B-Instruct.

One-time setup (you, not chat):
  1. Request access to meta-llama/Meta-Llama-3-8B-Instruct on huggingface.co with your account, make a READ token.
  2. modal secret create hf-token HF_TOKEN=<that token>
  3. modal secret create sailor-gpu SAILOR_GPU_TOKEN=<long random string>     (same secret the TRELLIS endpoint uses)
Run:    modal run kimodo_modal.py --prompt "A person walks forward." --duration 4
Deploy: modal deploy kimodo_modal.py      (then POST JSON {"prompt","duration","seed"} with `Authorization: Bearer <SAILOR_GPU_TOKEN>`)
The BVH is in centimetres on the somaskel77 skeleton: load it with engine-core mocap_import::parse_bvh and retarget (the importer reports
any joint names that do not map; fix the alias table from that report rather than guessing).
"""
import os
import subprocess
import tempfile

import modal

GPU = os.environ.get("SAILOR_GPU_KIMODO", "L40S")
MODEL = "Kimodo-SOMA-RP-v1"
app = modal.App("sailor-kimodo")
cache = modal.Volume.from_name("sailor-kimodo-cache", create_if_missing=True)

image = (
    modal.Image.debian_slim(python_version="3.10")
    .apt_install("git")
    .pip_install("torch==2.6.0", "torchvision==0.21.0", index_url="https://download.pytorch.org/whl/cu124")
    .pip_install("git+https://github.com/nv-tlabs/kimodo.git", "fastapi[standard]")
    .env({"HF_HOME": "/cache/hf"})
)


@app.cls(image=image, gpu=GPU, volumes={"/cache": cache}, secrets=[modal.Secret.from_name("hf-token")],
         scaledown_window=5, timeout=900, max_containers=2)
class Kimodo:
    @modal.method()
    def generate(self, prompt: str, duration: float = 4.0, seed: int = 1, tpose: bool = True) -> dict:
        if not (0.5 <= duration <= 20.0) or not prompt.strip() or len(prompt) > 400:
            raise ValueError("duration must be 0.5-20 s and prompt 1-400 chars")
        with tempfile.TemporaryDirectory() as d:
            stem = os.path.join(d, "out")
            cmd = ["kimodo_gen", prompt, "--model", MODEL, "--duration", str(duration), "--seed", str(int(seed)),
                   "--num_samples", "1", "--output", stem, "--bvh"] + (["--bvh_standard_tpose"] if tpose else [])
            r = subprocess.run(cmd, capture_output=True, text=True, cwd=d)
            if r.returncode != 0:
                raise RuntimeError("kimodo_gen failed: " + (r.stderr or r.stdout)[-1500:])
            bvh, npz = stem + ".bvh", stem + ".npz"
            if not os.path.exists(bvh):
                raise RuntimeError("no BVH produced; files: " + ",".join(os.listdir(d)))
            cache.commit()  # keep downloaded weights for the next cold start
            return {"bvh": open(bvh, "rb").read(), "npz": open(npz, "rb").read() if os.path.exists(npz) else b"", "model": MODEL}


@app.function(image=image, secrets=[modal.Secret.from_name("sailor-gpu")], timeout=900)
@modal.fastapi_endpoint(method="POST")
async def text_to_motion(body: dict, request: "fastapi.Request"):
    import hmac
    from fastapi import Response
    tok = request.headers.get("authorization", "").removeprefix("Bearer ").strip()
    want = os.environ.get("SAILOR_GPU_TOKEN", "")
    if not want or not hmac.compare_digest(tok, want):
        return Response("unauthorized", status_code=401)
    try:
        r = await Kimodo().generate.remote.aio(str(body.get("prompt", "")), float(body.get("duration", 4.0)), int(body.get("seed", 1)))
    except Exception as e:  # noqa: BLE001 - surface validation/generation errors to the caller
        return Response(str(e)[:1500], status_code=400)
    return Response(r["bvh"], media_type="text/plain", headers={"x-model": r["model"]})


@app.local_entrypoint()
def main(prompt: str = "A person walks forward.", duration: float = 4.0, out: str = "motion.bvh"):
    r = Kimodo().generate.remote(prompt, duration, 1)
    open(out, "wb").write(r["bvh"])
    print("wrote", out, len(r["bvh"]), "bytes")
