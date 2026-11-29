#!/usr/bin/env bash
# Runs every automated check the evaluator relies on. Non-zero exit = a feature may not be marked passing.
set -euo pipefail
cd "$(dirname "$0")/../engine-core"
cargo test --offline -- feel:: script:: bot_qa:: telemetry::
