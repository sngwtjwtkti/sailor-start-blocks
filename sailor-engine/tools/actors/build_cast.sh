#!/usr/bin/env bash
# Rebuild every actor and the shared motion set. Needs: $MPFB (anny/src/anny/data/mpfb2), $MH (MakeHuman system assets, CC0), $DRAPES (cloth-N results), $CMU (BVH files), $PACKS (unpacked MakeHuman community packs: suits02).
set -e; cd "$(dirname "$0")"; OUT=../../engine-core/assets/actors
for r in ${@:-cast/*.json}; do python3 bake_actor.py "$r" --mpfb "${MPFB:-/tmp/anny/src/anny/data/mpfb2}" --assets "${MH:-/tmp/mhz/mh}" --drapes "${DRAPES:-/tmp/gr}" --packs "${PACKS:-/tmp/mhp/x}" --out "$OUT/$(basename "$r" .json).actor"; done
[ -d "${CMU:-/tmp/cmu/bvh}" ] && python3 bake_motion.py human_motion.json --bvh "${CMU:-/tmp/cmu/bvh}" --actor $OUT/ava.actor --out $OUT/human.motion
