#!/usr/bin/env bash
# Builds everything and installs the client library into the Godot project.
# Usage: scripts/build.sh [--release]
#
# An editor or `godot --path godot` always loads the debug library; the release one is used by
# exported release builds.
set -euo pipefail
cd "$(dirname "$0")/.."

profile=debug
if [[ "${1:-}" == "--release" ]]; then profile=release; fi

if [[ $profile == release ]]; then
  cargo build --workspace --release
else
  cargo build --workspace
fi

target="${CARGO_TARGET_DIR:-target}"
mkdir -p "godot/bin/$profile"
for lib in libtumblefire_client.so libtumblefire_client.dylib tumblefire_client.dll; do
  if [[ -f "$target/$profile/$lib" ]]; then
    # Replace by renaming, so that a running game keeps its old copy.
    cp "$target/$profile/$lib" "godot/bin/$profile/.$lib.new"
    mv "godot/bin/$profile/.$lib.new" "godot/bin/$profile/$lib"
  fi
done

# Registers the extension and imports assets. Needs the debug library.
if [[ $profile == debug ]]; then
  # Godot 4.7 crashes on exit from an import that discovers an extension for the first time.
  # Listing the extension up front makes it load at startup instead.
  mkdir -p godot/.godot
  echo "res://tumblefire.gdextension" > godot/.godot/extension_list.cfg
  "${GODOT:-godot}" --headless --path godot --import
fi
