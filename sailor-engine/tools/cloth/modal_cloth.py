"""Run uipc_drape.py (libuipc, Apache-2.0) on a Modal GPU. Called from .github/workflows/sailor-cloth.yml.
modal run sailor-engine/tools/cloth/modal_cloth.py --scene out/scene --out out/draped"""
import os
import pathlib

import modal

app = modal.App("sailor-cloth")
here = pathlib.Path(__file__).parent
image = (modal.Image.debian_slim(python_version="3.11")
         .pip_install("pyuipc", "numpy", "scipy")
         .add_local_file(here / "uipc_drape.py", "/root/uipc_drape.py"))


@app.function(image=image, gpu=os.environ.get("SAILOR_GPU_CLOTH", "L4"), timeout=3000)
def drape(files: dict) -> dict:
    import sys
    import tempfile
    sys.path.insert(0, "/root")
    import uipc_drape
    d, o = tempfile.mkdtemp(), tempfile.mkdtemp()
    for k, v in files.items():
        open(os.path.join(d, k), "wb").write(v)
    logs = []

    def log(m):
        print(m, flush=True)
        logs.append(str(m))
    try:
        uipc_drape.run(d, o, log=log)
    except Exception as e:  # noqa: BLE001 - return what we have plus the error
        import traceback
        log("ERROR " + repr(e))
        log(traceback.format_exc())
    res = {k: open(os.path.join(o, k), "rb").read() for k in os.listdir(o) if os.path.isfile(os.path.join(o, k))}
    res["uipc.log"] = "\n".join(logs).encode()
    return res


@app.local_entrypoint()
def main(scene: str, out: str):
    files = {p.name: p.read_bytes() for p in pathlib.Path(scene).iterdir() if p.is_file()}
    res = drape.remote(files)
    os.makedirs(out, exist_ok=True)
    for k, v in res.items():
        pathlib.Path(out, k).write_bytes(v)
    print("wrote", sorted(res))
