#!/usr/bin/env python3
"""Validate Sailor's generated USD skeleton, mesh skinning and animation prims.

Usage:
  python tools/usd/validate_sailor_usda.py ARTIFACT_DIR

Requires the official Pixar OpenUSD Python package (usd-core).
"""
from __future__ import annotations

import pathlib
import sys

from pxr import Usd, UsdGeom, UsdSkel, Sdf


def fail(path: pathlib.Path, message: str) -> None:
    raise RuntimeError(f"{path.name}: {message}")


def validate(path: pathlib.Path) -> tuple[int, int, int]:
    stage = Usd.Stage.Open(str(path))
    if stage is None:
        fail(path, "Usd.Stage.Open failed")

    skeleton_prim = stage.GetPrimAtPath("/Character/Skeleton")
    if not skeleton_prim or not skeleton_prim.IsValid():
        fail(path, "missing /Character/Skeleton prim")
    skeleton = UsdSkel.Skeleton(skeleton_prim)
    if not skeleton:
        fail(path, "/Character/Skeleton is not a UsdSkel.Skeleton")

    joints = list(skeleton.GetJointsAttr().Get() or [])
    if not joints:
        fail(path, "skeleton joint token array is empty")
    bind = list(skeleton.GetBindTransformsAttr().Get() or [])
    rest = list(skeleton.GetRestTransformsAttr().Get() or [])
    if len(bind) != len(joints) or len(rest) != len(joints):
        fail(path, f"joint/bind/rest cardinalities differ ({len(joints)}, {len(bind)}, {len(rest)})")

    mesh_prim = stage.GetPrimAtPath("/Character/Body")
    if not mesh_prim or not mesh_prim.IsValid():
        fail(path, "missing /Character/Body mesh")
    mesh = UsdGeom.Mesh(mesh_prim)
    if not mesh:
        fail(path, "/Character/Body is not a UsdGeom.Mesh")
    points = list(mesh.GetPointsAttr().Get() or [])
    face_counts = list(mesh.GetFaceVertexCountsAttr().Get() or [])
    face_indices = list(mesh.GetFaceVertexIndicesAttr().Get() or [])
    if not points or not face_counts or not face_indices:
        fail(path, "mesh has no points or faces")
    if sum(face_counts) != len(face_indices):
        fail(path, "faceVertexCounts does not sum to faceVertexIndices length")
    if any(index < 0 or index >= len(points) for index in face_indices):
        fail(path, "mesh contains out-of-range face indices")

    api = UsdGeom.PrimvarsAPI(mesh)
    joint_indices = api.GetPrimvar("skel:jointIndices")
    joint_weights = api.GetPrimvar("skel:jointWeights")
    if not joint_indices or not joint_indices.IsDefined():
        fail(path, "missing skel:jointIndices primvar")
    if not joint_weights or not joint_weights.IsDefined():
        fail(path, "missing skel:jointWeights primvar")
    if joint_indices.GetInterpolation() != UsdGeom.Tokens.vertex:
        fail(path, "jointIndices interpolation must be vertex")
    if joint_weights.GetInterpolation() != UsdGeom.Tokens.vertex:
        fail(path, "jointWeights interpolation must be vertex")
    if joint_indices.GetElementSize() != 4 or joint_weights.GetElementSize() != 4:
        fail(path, "joint indices/weights must both have elementSize=4")

    indices = list(joint_indices.Get() or [])
    weights = list(joint_weights.Get() or [])
    if len(indices) != len(points) * 4 or len(weights) != len(points) * 4:
        fail(path, "per-vertex skin arrays must have four entries per mesh vertex")
    max_error = 0.0
    for vertex in range(len(points)):
        ix = indices[vertex * 4 : vertex * 4 + 4]
        ws = [float(x) for x in weights[vertex * 4 : vertex * 4 + 4]]
        if any(index < 0 or index >= len(joints) for index in ix):
            fail(path, f"vertex {vertex} references an out-of-range skeleton joint")
        if any(not (weight >= 0.0 and weight < float("inf")) for weight in ws):
            fail(path, f"vertex {vertex} contains an invalid skin weight")
        max_error = max(max_error, abs(sum(ws) - 1.0))
    if max_error > 1e-4:
        fail(path, f"skin weights violate partition of unity (max error {max_error:.3e})")

    # The exporter emits a SkelAnimation below the Skeleton when a clip is
    # present. Validate its joint correspondence and time-sampled channels.
    animation_prim = stage.GetPrimAtPath("/Character/Skeleton/Anim")
    animation_count = 0
    if animation_prim and animation_prim.IsValid():
        animation = UsdSkel.Animation(animation_prim)
        if not animation:
            fail(path, "Anim prim exists but is not a UsdSkel.Animation")
        animation_joints = list(animation.GetJointsAttr().Get() or [])
        if animation_joints != joints:
            fail(path, "animation joint order differs from skeleton joint order")
        rotations = animation.GetRotationsAttr()
        translations = animation.GetTranslationsAttr()
        if not rotations.GetTimeSamples() or not translations.GetTimeSamples():
            fail(path, "animation must contain time-sampled rotations and translations")
        animation_count = len(rotations.GetTimeSamples())

    # Mesh-to-skeleton binding is checked at relationship level as well as in
    # the primvars. This catches a visually plausible but unbound mesh.
    relationship = mesh_prim.GetRelationship("skel:skeleton")
    if not relationship or not relationship.GetTargets():
        fail(path, "mesh has no skel:skeleton relationship")
    if relationship.GetTargets()[0] != Sdf.Path("/Character/Skeleton"):
        fail(path, "mesh skel:skeleton relationship targets an unexpected prim")

    return len(joints), len(points), animation_count


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit("usage: validate_sailor_usda.py ARTIFACT_DIR")
    root = pathlib.Path(sys.argv[1]).resolve()
    files = sorted(root.glob("sg004-*.usda"))
    if len(files) != 6:
        raise RuntimeError(f"expected six SG-004 USDA files, found {len(files)}")
    for path in files:
        bones, vertices, animation_samples = validate(path)
        print(
            f"USD_OK {path.name}: {bones} joints, {vertices} vertices, "
            f"{animation_samples} animation samples"
        )
    print(f"USD_DCC_SMOKE_OK {len(files)} SG-004 skeletal USD files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
