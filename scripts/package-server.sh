#!/usr/bin/env bash
# Packs a server binary: dist/tumblefire-server-<version>-<platform>.{tar.gz,zip}
# Usage: scripts/package-server.sh <platform, e.g. linux-x86_64> <binary>
set -euo pipefail
platform="${1:?usage: package-server.sh <platform> <binary>}"
binary="$(realpath "${2:?usage: package-server.sh <platform> <binary>}")"
cd "$(dirname "$0")/.."
name="tumblefire-server-$(scripts/version.sh)-$platform"
dir="dist/$name"
rm -rf "$dir" "$dir".{tar.gz,zip}
mkdir -p "$dir"
cp "$binary" docs/server.md "$dir"
chmod +x "$dir/$(basename "$binary")"
python3 tools/package/crate_licenses.py > "$dir/licenses.txt"
cd dist
case "$platform" in
  windows*) zip -qr "$name.zip" "$name" ;;
  *) tar -czf "$name.tar.gz" --owner=0 --group=0 "$name" ;;
esac
