#!/usr/bin/env python3
"""TRELLIS.2 long-tail character worker (Sailor).  STATUS: UNTESTED SKELETON.

Needs: Linux, NVIDIA GPU >= 24 GB, CUDA 12.4, TRELLIS.2 installed per its README
(https://github.com/microsoft/TRELLIS.2). Cannot run in the Sailor dev sandbox (no GPU, no network).

Contract (stdin JSON -> stdout JSON), same process boundary as articulate/model_adapters.rs:
  in : {"image": "/path/front_reference.png", "out_glb": "/path/out.glb", "resolution": 1024}
  out: {"ok": true, "glb": "/path/out.glb", "model": "microsoft/TRELLIS.2-4B", "seconds": 17.2}
Input must be a clean single-subject reference image (neutral A/T-pose, plain background).
Workflow follows the official README example: load pipeline -> run on image -> mesh.simplify(16777216)
-> o_voxel.postprocess.to_glb(...). Copy the exact to_glb call from the pinned repo's example script.
"""
import json, os, sys, time
os.environ.setdefault("OPENCV_IO_ENABLE_OPENEXR", "1")
os.environ.setdefault("PYTORCH_CUDA_ALLOC_CONF", "expandable_segments:True")

def main():
    req = json.load(sys.stdin)
    t0 = time.time()
    from PIL import Image
    from trellis2.pipelines import Trellis2ImageTo3DPipeline  # per README
    pipe = Trellis2ImageTo3DPipeline.from_pretrained("microsoft/TRELLIS.2-4B").cuda()
    mesh = pipe.run(Image.open(req["image"]))[0]
    mesh.simplify(16777216)  # nvdiffrast limit, per README
    # TODO(pin): export with o_voxel.postprocess.to_glb exactly as in the pinned example
    # (decimation_target ~1_000_000, texture_size 4096, remesh=True), writing req["out_glb"].
    raise NotImplementedError("copy to_glb export from the pinned TRELLIS.2 example before first run")
    print(json.dumps({"ok": True, "glb": req["out_glb"], "model": "microsoft/TRELLIS.2-4B", "seconds": round(time.time() - t0, 1)}))

if __name__ == "__main__":
    try: main()
    except Exception as e:
        print(json.dumps({"ok": False, "error": str(e)})); sys.exit(1)
