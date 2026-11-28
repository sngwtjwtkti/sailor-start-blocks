#!/usr/bin/env python3
"""Headless Blender smoke test for Sailor SG-004 interchange artifacts.

Usage:
  blender --background --factory-startup --python validate_sailor_exports.py -- ARTIFACT_DIR

The script imports every generated skinned glTF, validates the armature/mesh
binding, round-trips it through GLB, and verifies the exported GLB can be
reimported into Blender without losing the skeleton or weighted mesh.
"""
from __future__ import annotations

import pathlib
import sys
import tempfile

import bpy


def reset_scene() -> None:
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    for datablocks in (bpy.data.meshes, bpy.data.armatures, bpy.data.actions):
        for block in list(datablocks):
            if block.users == 0:
                datablocks.remove(block)


def import_gltf(path: pathlib.Path) -> tuple[int, int, int]:
    reset_scene()
    result = bpy.ops.import_scene.gltf(filepath=str(path))
    if "FINISHED" not in result:
        raise RuntimeError(f"Blender did not finish importing {path.name}: {result}")
    armatures = [obj for obj in bpy.context.scene.objects if obj.type == "ARMATURE"]
    meshes = [obj for obj in bpy.context.scene.objects if obj.type == "MESH"]
    actions = list(bpy.data.actions)
    if not armatures:
        raise RuntimeError(f"{path.name}: no armature imported")
    if not meshes:
        raise RuntimeError(f"{path.name}: no skinned mesh imported")
    bone_count = sum(len(obj.data.bones) for obj in armatures)
    if bone_count == 0:
        raise RuntimeError(f"{path.name}: imported armature contains no bones")
    weighted_meshes = []
    for obj in meshes:
        if not obj.vertex_groups:
            continue
        if not any(len(vertex.groups) > 0 for vertex in obj.data.vertices):
            continue
        weighted_meshes.append(obj)
    if not weighted_meshes:
        raise RuntimeError(f"{path.name}: mesh has no vertex-group skin weights")
    if not actions:
        raise RuntimeError(f"{path.name}: expected the baked animation action")
    return len(armatures), len(meshes), bone_count


def round_trip(path: pathlib.Path, out_dir: pathlib.Path) -> None:
    armatures, meshes, bones = import_gltf(path)
    out = out_dir / f"{path.stem}.roundtrip.glb"
    result = bpy.ops.export_scene.gltf(
        filepath=str(out),
        export_format="GLB",
        use_selection=False,
        export_animations=True,
        export_skins=True,
    )
    if "FINISHED" not in result or not out.exists() or out.stat().st_size == 0:
        raise RuntimeError(f"{path.name}: Blender GLB export failed: {result}")
    again = import_gltf(out)
    if again[2] != bones or again[0] != armatures or again[1] != meshes:
        raise RuntimeError(
            f"{path.name}: round-trip topology changed "
            f"(before={armatures, meshes, bones}, after={again})"
        )
    print(
        f"BLENDER_OK {path.name}: {armatures} armature(s), {meshes} mesh(es), "
        f"{bones} bones; round-trip {out.name} ({out.stat().st_size} bytes)"
    )


def validate_rig_scripts(paths: list[pathlib.Path]) -> None:
    for path in paths:
        reset_scene()
        source = path.read_text(encoding="utf-8")
        exec(compile(source, str(path), "exec"), {"__name__": "__main__"})
        armatures = [obj for obj in bpy.context.scene.objects if obj.type == "ARMATURE"]
        if len(armatures) != 1 or len(armatures[0].data.bones) == 0:
            raise RuntimeError(f"{path.name}: generated Blender rig script did not create a valid armature")
        armature = armatures[0]
        constraints = sum(len(pb.constraints) for pb in armature.pose.bones)
        print(
            f"BLENDER_RIG_OK {path.name}: {len(armature.data.bones)} bones, "
            f"{constraints} constraints, {len(armature.pose.bones)} pose bones"
        )


def main() -> int:
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    if len(args) != 1:
        raise SystemExit("expected one artifact directory after --")
    root = pathlib.Path(args[0]).resolve()
    gltfs = sorted(root.glob("sg004-*.gltf"))
    rig_scripts = sorted(root.glob("sg004-*.py"))
    if len(gltfs) != 6 or len(rig_scripts) != 6:
        raise RuntimeError(
            f"expected six SG-004 glTF and Blender-script artifacts; "
            f"found {len(gltfs)} glTF and {len(rig_scripts)} scripts"
        )
    with tempfile.TemporaryDirectory(prefix="sailor-blender-roundtrip-") as tmp:
        out_dir = pathlib.Path(tmp)
        for gltf in gltfs:
            round_trip(gltf, out_dir)
    validate_rig_scripts(rig_scripts)
    print(f"BLENDER_DCC_SMOKE_OK {len(gltfs)} glTF round-trips and {len(rig_scripts)} rig scripts")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
