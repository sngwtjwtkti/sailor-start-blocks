"""Contract tests mock only the external Modal transport, not the native worker logic."""
import hashlib
import json
import os
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from config import CODE_REVISION, MODEL_REVISION, require_generation_approval, validate_glb, validate_request
from modal_worker import perform

def glb_fixture():
    data=json.dumps({"asset":{"version":"2.0"},"meshes":[{"primitives":[]}]}).encode()
    data+=b" "*((-len(data))%4)
    return struct.pack("<4sII",b"glTF",2,20+len(data))+struct.pack("<I4s",len(data),b"JSON")+data

def approved_manifest():
    files={"pipeline.json":"0"*64}
    return {"execution":"Ready","inference_rights_approved":True,
            "code_revision":CODE_REVISION,"model_revision":MODEL_REVISION,
            "checkpoint_files_sha256":files,
            "checkpoint_digest":"sha256:"+hashlib.sha256(json.dumps(files,sort_keys=True,separators=(",",":")).encode()).hexdigest(),
            "model_dependencies":{repo:{"revision":"a"*40,"inference_rights_approved":True} for repo in
               ("microsoft/TRELLIS-image-large","facebook/dinov3-vitl16-pretrain-lvd1689m","briaai/RMBG-2.0")}}

class ModalWorkerTests(unittest.TestCase):
    def test_configuration_never_starts_gpu_or_claims_deployment(self):
        with patch.dict(os.environ,{},clear=True):
            result=perform({"mode":"configure"},remote_factory=lambda:self.fail("must not call GPU"),manifest={})
        self.assertTrue(result["wired"]);self.assertFalse(result["credentials_configured"])
        self.assertFalse(result["deployed_verified"]);self.assertFalse(result["gpu_run_verified"])

    def test_unreviewed_models_never_reach_modal(self):
        with self.assertRaisesRegex(ValueError,"disabled pending"):
            perform({"mode":"generate"},remote_factory=lambda:self.fail("must not call GPU"),manifest={})

    def test_missing_credentials_never_resolve_remote_class(self):
        with patch.dict(os.environ,{},clear=True),tempfile.TemporaryDirectory() as directory:
            image=Path(directory)/"image.png";image.write_bytes(b"reference")
            with self.assertRaisesRegex(ValueError,"credentials are not configured"):
                perform({"mode":"generate","image":str(image),"out_glb":str(Path(directory)/"new.glb")},remote_factory=lambda:self.fail("must not call GPU"),manifest=approved_manifest())

    def test_private_rpc_writes_exact_verified_artifact(self):
        from types import SimpleNamespace
        calls=[];glb=glb_fixture()
        def remote(data,resolution,seed):
            calls.append((data,resolution,seed))
            return {"ok":True,"glb":glb,"resolution":resolution,"sha256":hashlib.sha256(glb).hexdigest(),"bytes":len(glb)}
        factory=lambda:SimpleNamespace(generate=SimpleNamespace(remote=remote))
        with patch.dict(os.environ,{"MODAL_TOKEN_ID":"test-token","MODAL_TOKEN_SECRET":"test-secret"}),tempfile.TemporaryDirectory() as directory:
            image=Path(directory)/"ref.png";image.write_bytes(b"reference")
            output=Path(directory)/"new.glb"
            result=perform({"mode":"generate","image":str(image),"out_glb":str(output),"resolution":1024,"seed":17},factory,approved_manifest())
            self.assertEqual(output.read_bytes(),glb);self.assertEqual(result["resolution"],1024)
            self.assertEqual(calls,[(b"reference",1024,17)])

    def test_corrupted_provider_result_does_not_write_an_asset(self):
        from types import SimpleNamespace
        glb=glb_fixture();count=[]
        def remote(*args):
            count.append(1);return {"ok":True,"glb":glb,"resolution":512,"sha256":"bad","bytes":len(glb)}
        factory=lambda:SimpleNamespace(generate=SimpleNamespace(remote=remote))
        with patch.dict(os.environ,{"MODAL_TOKEN_ID":"test-token","MODAL_TOKEN_SECRET":"test-secret"}),tempfile.TemporaryDirectory() as directory:
            image=Path(directory)/"ref.png";image.write_bytes(b"reference");output=Path(directory)/"new.glb"
            with self.assertRaisesRegex(ValueError,"checksum"):
                perform({"mode":"generate","image":str(image),"out_glb":str(output)},factory,approved_manifest())
            self.assertFalse(output.exists());self.assertEqual(count,[1])

    def test_existing_paid_output_is_never_overwritten(self):
        with tempfile.TemporaryDirectory() as directory:
            image=Path(directory)/"ref.png";image.write_bytes(b"reference");output=Path(directory)/"existing.glb";output.write_bytes(b"paid")
            with self.assertRaisesRegex(ValueError,"new .glb"):
                perform({"mode":"generate","image":str(image),"out_glb":str(output)},lambda:self.fail("must not call GPU"),approved_manifest())
            self.assertEqual(output.read_bytes(),b"paid")

    def test_invalid_resolution_and_hero_character_are_rejected(self):
        for request in ({"resolution":513},{"resolution":True},{"seed":-1},{"asset_kind":"hero"},{"asset_kind":"creature"}):
            with self.subTest(request=request),self.assertRaises(ValueError):validate_request(request)

    def test_native_worker_blocks_external_characters_before_provider_lookup(self):
        with self.assertRaisesRegex(ValueError,"All characters"):
            perform({"mode":"generate","asset_kind":"creature"},lambda:self.fail("must not call GPU"),approved_manifest())

    def test_glb_external_resources_are_rejected(self):
        data=json.dumps({"asset":{"version":"2.0"},"meshes":[{}],"images":[{"uri":"https://example.org/private"}]}).encode();data+=b" "*((-len(data))%4)
        glb=struct.pack("<4sII",b"glTF",2,20+len(data))+struct.pack("<I4s",len(data),b"JSON")+data
        with self.assertRaisesRegex(ValueError,"external resources"):validate_glb(glb)

    def test_unpinned_dependency_is_rejected(self):
        manifest=approved_manifest();manifest["model_dependencies"]={}
        with self.assertRaisesRegex(ValueError,"dependency"):require_generation_approval(manifest)

    def test_provider_failure_is_not_automatically_retried(self):
        from types import SimpleNamespace
        calls=[]
        def remote(*args):calls.append(1);raise RuntimeError("provider timeout")
        factory=lambda:SimpleNamespace(generate=SimpleNamespace(remote=remote))
        with patch.dict(os.environ,{"MODAL_TOKEN_ID":"test-token","MODAL_TOKEN_SECRET":"test-secret"}),tempfile.TemporaryDirectory() as directory:
            image=Path(directory)/"ref.png";image.write_bytes(b"reference")
            with self.assertRaises(RuntimeError):perform({"mode":"generate","image":str(image),"out_glb":str(Path(directory)/"new.glb")},factory,approved_manifest())
            self.assertEqual(calls,[1])

if __name__ == "__main__":unittest.main()