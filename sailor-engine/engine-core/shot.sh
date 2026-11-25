#!/usr/bin/env bash
# Headless frame capture: renders the demo through Mesa's software Vulkan driver (no screen/GPU needed).
set -e
cd "$(dirname "$0")"
M=$(nix build --no-link --print-out-paths nixpkgs#mesa | head -1)
V=$(nix build --no-link --print-out-paths nixpkgs#vulkan-loader | head -1)
cargo build -q
LD_LIBRARY_PATH=$V/lib VK_ICD_FILENAMES=$M/share/vulkan/icd.d/lvp_icd.x86_64.json ./target/debug/engine-core --screenshot "${1:-/tmp/sailor-shot.png}" "${@:2}"
