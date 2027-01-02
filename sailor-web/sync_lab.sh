#!/bin/sh
# Copies the sailor-web runtime into public/lab (the in-app Lab page). Run after any change in sailor-web/.
set -e; R="$(cd "$(dirname "$0")/.." && pwd)"; L="$R/public/lab"; mkdir -p "$L/kits/drive-arena" "$L/kits/runner"
cp "$R/engine/library/vendor/three.iife.js" "$L/three.iife.js"; cp "$R/sailor-web/chassis/postfx.js" "$R/sailor-web/chassis/models.js" "$L/"
for k in drive-arena runner; do cp "$R/sailor-web/kits/$k/shell.html" "$R/sailor-web/kits/$k/game.js" "$L/kits/$k/"; done
