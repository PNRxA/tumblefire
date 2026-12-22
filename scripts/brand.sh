#!/usr/bin/env bash
# Paints the icons and the splash again, after a change of `crates/client/src/ui/brand.rs`.
# Usage: scripts/brand.sh
# Run scripts/build.sh first. Needs a display, or Xvfb, and Python with Pillow.
set -euo pipefail
cd "$(dirname "$0")/.."
pictures="$(mktemp -d)"
trap 'rm -rf "$pictures"' EXIT
run=()
if [[ -z "${DISPLAY:-}" ]]; then run=(xvfb-run -a -s "-screen 0 1920x1080x24"); fi
timeout 120 "${run[@]}" "${GODOT:-godot}" --path godot --rendering-driver opengl3 \
  --audio-driver Dummy -- --profile=brand --brand="$pictures" --quit-after=8
python3 tools/brand/pack.py "$pictures"
