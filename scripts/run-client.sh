#!/usr/bin/env bash
# Usage: scripts/run-client.sh [--connect=ws://127.0.0.1:7777 | --local] [--name=...] ...
# Run scripts/build.sh first.
set -euo pipefail
cd "$(dirname "$0")/.."
exec "${GODOT:-godot}" --path godot -- "$@"
