#!/usr/bin/env bash
# Collects the notices of everything that ships with the game.
# Usage: tools/package/licenses.sh <directory>
set -euo pipefail
out="$(mkdir -p "$1" && cd "$1" && pwd)"
cd "$(dirname "$0")/../.."
cp godot/assets/fonts/*-OFL.txt "$out"
python3 tools/package/crate_licenses.py > "$out/rust-crates.txt"
"${GODOT:-godot}" --headless --path tools/package --script godot_licenses.gd -- "$out/godot.txt"
[[ -s "$out/godot.txt" ]]
