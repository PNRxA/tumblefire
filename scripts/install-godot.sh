#!/usr/bin/env bash
# Installs Godot and the export templates that scripts/export.sh needs, for Linux x86_64 build
# machines. Downloads are checked against the checksums below.
# Usage: scripts/install-godot.sh <directory for the `godot` binary>
set -euo pipefail
version=4.7
base="https://github.com/godotengine/godot/releases/download/$version-stable"
# From SHA512-SUMS.txt of that release.
editor_sha=b639ca9c1ddea39bb3df89bd5283a51ca6047467abe6b25e9436566f2b2082ede633025073989ecf39c7d5d3c2493d80ea13e3af6dd5e261bbf89e462d6d2214
templates_sha=1035dfde4edcc2472bb0c0b9610ce3ee9302642c2b9957e9066372f9f6bb759ab250c8887551a66f0bc5f51bbd9a58bb45e33a0f29844e97615a9b1138c1120e

bin="${1:?usage: install-godot.sh <bin directory>}"
templates="${XDG_DATA_HOME:-$HOME/.local/share}/godot/export_templates/$version.stable"
mkdir -p "$bin" "$templates"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fetch() { # <file> <sha512>
  curl -fsSL --retry 5 --retry-all-errors -o "$tmp/$1" "$base/$1"
  echo "$2  $tmp/$1" | sha512sum --check --quiet
}

if [[ ! -x "$bin/godot" ]]; then
  fetch "Godot_v$version-stable_linux.x86_64.zip" "$editor_sha"
  unzip -qo "$tmp/Godot_v$version-stable_linux.x86_64.zip" -d "$tmp"
  install -m 755 "$tmp/Godot_v$version-stable_linux.x86_64" "$bin/godot"
fi
if [[ ! -f "$templates/macos.zip" ]]; then
  fetch "Godot_v$version-stable_export_templates.tpz" "$templates_sha"
  # Of more than a gigabyte, only these are needed.
  unzip -qjo "$tmp/Godot_v$version-stable_export_templates.tpz" templates/version.txt \
    'templates/linux_*.x86_64' 'templates/windows_*_x86_64*.exe' templates/macos.zip -d "$templates"
fi
"$bin/godot" --version
