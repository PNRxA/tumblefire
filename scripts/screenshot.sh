#!/usr/bin/env bash
# Runs the client on a virtual display and saves a 1920x1080 screenshot.
# Usage: scripts/screenshot.sh <out.png> [client args...]
#   e.g. scripts/screenshot.sh /tmp/a.png --local --autoplay --shot-after=4
# Run scripts/build.sh first.
set -euo pipefail
out="$(realpath -m "${1:?usage: screenshot.sh <out.png> [client args...]}")"
shift
cd "$(dirname "$0")/.."
mkdir -p "$(dirname "$out")"
rm -f "$out"
timeout "${SHOT_TIMEOUT:-90}" xvfb-run -a -s "-screen 0 1920x1080x24" \
  "${GODOT:-godot}" --path godot --rendering-driver opengl3 --audio-driver Dummy \
  --resolution 1920x1080 -- --shot="$out" "$@"
if [[ ! -s "$out" ]]; then
  echo "no screenshot was produced" >&2
  exit 1
fi
