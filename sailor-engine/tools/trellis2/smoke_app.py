"""Deploy the private GPU connection independently of gated model inference.

This does not download TRELLIS/DINO/RMBG or require a Hugging Face token.
No minimum/idle GPU pool, one container, no retries, one small CUDA test.
"""
from pathlib import Path
import modal
from config import GPU

app = modal.App("sailor-gpu")
image = (
    modal.Image.from_registry("nvidia/cuda:12.4.1-runtime-ubuntu22.04", add_python="3.11")
    .pip_install("torch==2.6.0", index_url="https://download.pytorch.org/whl/cu124")
    .add_local_file(Path(__file__).with_name("config.py"), "/root/config.py", copy=True)
)

@app.function(image=image, gpu=GPU, timeout=120, max_containers=1,
              min_containers=0, scaledown_window=2, retries=0)
def gpu_smoke() -> dict:
    import time
    import torch
    if not torch.cuda.is_available():
        raise RuntimeError("CUDA device unavailable")
    start=time.monotonic()
    a=torch.arange(1024,device="cuda",dtype=torch.float32)
    result=(a*2+1).sum().item()
    torch.cuda.synchronize()
    if result != 1048576.0:
        raise RuntimeError("GPU computation/readback mismatch")
    return {"ok":True,"gpu_run_verified":True,"gpu_name":torch.cuda.get_device_name(0),
            "vram_bytes":torch.cuda.get_device_properties(0).total_memory,
            "cuda":torch.version.cuda,"seconds":round(time.monotonic()-start,3)}