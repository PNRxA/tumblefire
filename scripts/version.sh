#!/usr/bin/env bash
# The version lives in Cargo.toml ([workspace.package]); Cargo.lock and Godot's project settings
# (for the exported apps) repeat it. A release takes its version from its tag instead: the release
# workflow writes it into its own checkout with this script.
#   scripts/version.sh             print it
#   scripts/version.sh --check     fail unless they all agree
#   scripts/version.sh --valid X   fail unless X could be a version: 0.2.0, 0.2.0-rc.1
#   scripts/version.sh 0.2.0       change it everywhere
set -euo pipefail
cd "$(dirname "$0")/.."

cargo_version() { sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\([^"]*\)".*/\1/p' Cargo.toml; }
godot_version() { sed -n 's/^config\/version="\([^"]*\)".*/\1/p' godot/project.godot; }
# One line, unless the crates disagree.
lock_version() { sed -n '/^name = "tumblefire-/{n;s/^version = "\([^"]*\)".*/\1/p;}' Cargo.lock | sort -u; }

# Cargo's idea of a version, without build metadata (+...), which container tags cannot have.
valid() {
  local n='(0|[1-9][0-9]*)' id='(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)'
  [[ "$1" =~ ^$n\.$n\.$n(-$id(\.$id)*)?$ ]]
}

check() {
  local cargo godot lock
  cargo="$(cargo_version)" godot="$(godot_version)" lock="$(lock_version)"
  if [[ -z "$cargo" || "$godot" != "$cargo" || "$lock" != "$cargo" ]]; then
    echo "versions differ: Cargo.toml $cargo, project.godot $godot, Cargo.lock ${lock//$'\n'/ }" \
      "- run scripts/version.sh X.Y.Z" >&2
    return 1
  fi
}

case "${1:-}" in
  "") cargo_version ;;
  --check) check ;;
  --valid) valid "${2:-}" ;;
  *)
    if ! valid "$1"; then
      echo "usage: version.sh [--check | --valid X.Y.Z[-pre] | X.Y.Z[-pre]]" >&2
      exit 2
    fi
    # Without cargo, as not every job that needs this has it.
    sed -i.bak '/^\[workspace\.package\]/,/^\[/s/^version = "[^"]*"/version = "'"$1"'"/' Cargo.toml
    sed -i.bak '/^name = "tumblefire-/{n;s/^version = "[^"]*"/version = "'"$1"'"/;}' Cargo.lock
    sed -i.bak 's/^config\/version="[^"]*"/config\/version="'"$1"'"/' godot/project.godot
    rm Cargo.toml.bak Cargo.lock.bak godot/project.godot.bak
    check
    ;;
esac
