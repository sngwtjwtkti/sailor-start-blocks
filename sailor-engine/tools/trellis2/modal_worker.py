#!/usr/bin/env python3
"""Private authenticated Modal client; native JSON stdin/stdout, no public GPU endpoint.

Modes: configure (offline), smoke (one real GPU check), generate (rights-gated).
SDK diagnostics stay on stderr; stdout contains exactly one bounded JSON response.
"""
import contextlib
import json
import os
import sys
import time
from pathlib import Path
from config import (APP_NAME, GPU, MODEL, MAX_IMAGE_BYTES, MAX_GLB_BYTES, load_manifest,
                    require_credentials, require_generation_approval, validate_request, validate_glb)

def remote_class():
    import modal
    return modal.Cls.from_name(APP_NAME, "Trellis")()

def perform(request, remote_factory=remote_class, manifest=None):
    mode = request.get("mode", "configure")
    if mode == "configure":
        missing = [n for n in ("MODAL_TOKEN_ID", "MODAL_TOKEN_SECRET") if not os.environ.get(n)]
        review = manifest if manifest is not None else load_manifest()
        return {"ok": True, "wired": True, "app": APP_NAME, "smoke_app": "sailor-gpu", "gpu": GPU,
                "credentials_configured": not missing, "missing_credentials": missing,
                "generation_enabled": review.get("execution") == "Ready" and review.get("inference_rights_approved") is True,
                "deployed_verified": False, "gpu_run_verified": False}
    if mode not in ("smoke", "generate"):
        raise ValueError("mode must be configure, smoke, or generate")
    if mode == "generate":
        review = manifest if manifest is not None else load_manifest()
        require_generation_approval(review)
        resolution, seed = validate_request(request)
        image = Path(request.get("image", ""))
        output = Path(request.get("out_glb", ""))
        if not image.is_file() or not 0 < image.stat().st_size <= MAX_IMAGE_BYTES:
            raise ValueError("Reference image missing or too large")
        if output.suffix.lower() != ".glb" or output.exists() or not output.parent.is_dir():
            raise ValueError("Output must be a new .glb in an existing directory")
        data = image.read_bytes()
    require_credentials()  # before even resolving a remote class
    start = time.monotonic()
    if mode == "smoke":
        import modal
        response = modal.Function.from_name("sailor-gpu", "gpu_smoke").remote()
        if not isinstance(response, dict) or response.get("ok") is not True:
            raise ValueError("GPU smoke test did not pass")
        return response
    # No automatic retry: a network timeout must not silently buy another generation.
    response = remote_factory().generate.remote(data, resolution, seed)
    if not isinstance(response, dict) or response.get("ok") is not True or response.get("resolution") != resolution:
        raise ValueError("Modal returned an invalid generation response")
    glb = response.get("glb")
    checksum = validate_glb(glb)
    if response.get("sha256") != checksum or response.get("bytes") != len(glb):
        raise ValueError("Modal artifact checksum/size mismatch")
    # Exclusive creation protects existing paid output. Delete only this file on failed writes.
    created = False
    try:
        with output.open("xb") as file:
            created = True
            file.write(glb)
            file.flush()
            os.fsync(file.fileno())
    except BaseException:
        if created:
            output.unlink(missing_ok=True)
        raise
    return {"ok": True, "glb": str(output.resolve()), "model": MODEL, "backend": "modal",
            "resolution": resolution, "seed": seed, "sha256": checksum, "bytes": len(glb),
            "gpu_seconds": response.get("gpu_seconds"), "load_seconds": response.get("load_seconds"),
            "wall_seconds": round(time.monotonic()-start, 3), "metered_creator_build": False}

def main():
    try:
        raw = sys.stdin.buffer.read(65537)
        if len(raw) > 65536:
            raise ValueError("Request exceeds 64 KiB")
        request = json.loads(raw)
        if not isinstance(request, dict):
            raise ValueError("Request must be an object")
        with contextlib.redirect_stdout(sys.stderr):
            response = perform(request)
    except ValueError as error:
        response = {"ok": False, "error": str(error)}
    except Exception:
        # Provider errors can embed signed URLs or credentials: never echo raw SDK exceptions.
        response = {"ok": False, "error": "Modal request failed; check deployment, account permissions, and GPU budget"}
    print(json.dumps(response, separators=(",", ":")))
    return 0 if response.get("ok") else 1

if __name__ == "__main__":
    sys.exit(main())