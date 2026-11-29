#!/bin/sh
# Usage: run-judge <game> [outdir]   -> writes <outdir>/<game>-verdict.json and replays; exit 1 if any check fails.
set -eu
game="${1:-platformer}"; out="${2:-/out}"
mkdir -p "$out"
exec sailor --judge "$game" --out "$out/$game-verdict.json" --replays "$out/replays"
