#!/usr/bin/env bash
# The version lives in Cargo.toml ([workspace.package]); Godot's project settings repeat it for
# the exported apps.
#   scripts/version.sh               print it
#   scripts/version.sh --check [vX]  fail unless both agree (and match the tag vX)
#   scripts/version.sh 0.2.0         change it everywhere
set -euo pipefail
cd "$(dirname "$0")/.."

cargo_version() { sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml; }
godot_version() { sed -n 's/^config\/version="\(.*\)"/\1/p' godot/project.godot; }

case "${1:-}" in
  "") cargo_version ;;
  --check)
    want="${2:-v$(cargo_version)}"
    if [[ "v$(cargo_version)" != "$want" || "v$(godot_version)" != "$want" ]]; then
      echo "versions differ: Cargo.toml $(cargo_version), project.godot $(godot_version)," \
        "expected ${want#v}; run scripts/version.sh ${want#v}" >&2
      exit 1
    fi
    ;;
  [0-9]*.[0-9]*.[0-9]*)
    sed -i.bak '/^\[workspace\.package\]/,/^\[/s/^version = ".*"/version = "'"$1"'"/' Cargo.toml
    sed -i.bak 's/^config\/version=".*"/config\/version="'"$1"'"/' godot/project.godot
    rm Cargo.toml.bak godot/project.godot.bak
    cargo update --workspace --quiet # writes the new version to Cargo.lock
    ;;
  *) echo "usage: version.sh [--check [vX.Y.Z] | X.Y.Z]" >&2; exit 2 ;;
esac
