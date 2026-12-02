"""Shared bounds and fail-closed gates for the private Modal/native boundary."""
import hashlib
import json
import os
import struct
from pathlib import Path

APP_NAME = "sailor-trellis2"
MODEL = "microsoft/TRELLIS.2-4B"
CODE_REVISION = "75fbf0183001ed9876c8dbb35de6b68552ee08bd"
MODEL_REVISION = "af44b45f2e35a493886929c6d786e563ec68364d"
GPU = "A100-80GB"
PIPELINES = {512: "512", 1024: "1024_cascade", 1536: "1536_cascade"}
MAX_IMAGE_BYTES = 20 * 1024 * 1024
MAX_GLB_BYTES = 128 * 1024 * 1024
MAX_IMAGE_PIXELS = 16_000_000
MANIFEST = Path(__file__).with_name("manifest.json")

def load_manifest(path=MANIFEST):
    with open(path, encoding="utf-8") as file:
        return json.load(file)

def require_credentials():
    # Check names only. Never include token values in an exception or diagnostic.
    missing = [name for name in ("MODAL_TOKEN_ID", "MODAL_TOKEN_SECRET") if not os.environ.get(name)]
    if missing:
        raise ValueError("Modal credentials are not configured: " + ", ".join(missing))

def require_generation_approval(manifest):
    if manifest.get("execution") != "Ready" or manifest.get("inference_rights_approved") is not True:
        raise ValueError("TRELLIS generation is disabled pending checkpoint pinning and dependency/model rights review")
    if manifest.get("code_revision") != CODE_REVISION or manifest.get("model_revision") != MODEL_REVISION:
        raise ValueError("Deployed source/model revision does not match the reviewed manifest")
    files = manifest.get("checkpoint_files_sha256")
    if not isinstance(files, dict) or not files:
        raise ValueError("Reviewed checkpoint file checksums are required")
    for name, digest in files.items():
        parts = Path(name).parts
        if Path(name).is_absolute() or ".." in parts or not isinstance(digest, str) or len(digest) != 64:
            raise ValueError("Invalid checkpoint checksum inventory")
        try:
            bytes.fromhex(digest)
        except ValueError:
            raise ValueError("Invalid checkpoint checksum inventory") from None
    inventory = hashlib.sha256(json.dumps(files, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    if manifest.get("checkpoint_digest") != "sha256:" + inventory:
        raise ValueError("Checkpoint inventory digest does not match")
    dependencies = manifest.get("model_dependencies", {})
    for repository in ("microsoft/TRELLIS-image-large", "facebook/dinov3-vitl16-pretrain-lvd1689m", "briaai/RMBG-2.0"):
        item = dependencies.get(repository, {})
        revision = item.get("revision", "")
        if item.get("inference_rights_approved") is not True or len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision):
            raise ValueError("A pinned and rights-approved model dependency is required: " + repository)

def validate_request(request):
    if not isinstance(request, dict):
        raise ValueError("Request must be an object")
    resolution = request.get("resolution", 512)
    seed = request.get("seed", 42)
    if type(resolution) is not int or resolution not in PIPELINES:
        raise ValueError("resolution must be 512, 1024, or 1536")
    if type(seed) is not int or not 0 <= seed <= 2**32 - 1:
        raise ValueError("seed must be an unsigned 32-bit integer")
    if request.get("asset_kind", "prop") not in ("prop", "vehicle", "creature", "environment"):
        raise ValueError("Hero characters must remain on Sailor's native character pipeline")
    return resolution, seed

def validate_glb(data):
    if not isinstance(data, bytes) or not 20 <= len(data) <= MAX_GLB_BYTES:
        raise ValueError("Invalid GLB size")
    magic, version, length = struct.unpack_from("<4sII", data)
    if magic != b"glTF" or version != 2 or length != len(data):
        raise ValueError("Invalid GLB header")
    offset = 12
    chunks = []
    while offset < len(data):
        if offset + 8 > len(data):
            raise ValueError("Truncated GLB chunk")
        size, kind = struct.unpack_from("<I4s", data, offset)
        offset += 8
        if size % 4 or offset + size > len(data):
            raise ValueError("Invalid GLB chunk bounds")
        chunks.append((kind, data[offset:offset+size]))
        offset += size
    if not chunks or chunks[0][0] != b"JSON" or len(chunks) > 2 or (len(chunks) == 2 and chunks[1][0] != b"BIN\x00"):
        raise ValueError("Invalid GLB chunk layout")
    model = json.loads(chunks[0][1])
    if model.get("asset", {}).get("version") != "2.0" or not model.get("meshes"):
        raise ValueError("GLB does not contain a generated mesh")
    # A private result must be self-contained; glTF consumers must not fetch arbitrary URLs.
    for section in ("buffers", "images"):
        if any("uri" in item for item in model.get(section, [])):
            raise ValueError("Generated GLB must not reference external resources")
    return hashlib.sha256(data).hexdigest()