#!/usr/bin/env bash
# Exports the game and zips it: dist/tumblefire-<version>-<platform>.zip
# Usage: scripts/export.sh [linux] [windows] [macos]      (default: linux)
#
# Needs Godot 4.7 with its export templates, `zip`, `python3`, and the release library of each
# platform in godot/bin/release/. The one for this machine is built if it is missing; the others
# have to come from elsewhere (see .github/workflows/release.yml).
set -euo pipefail
cd "$(dirname "$0")/.."

godot="${GODOT:-godot}"
version="$(scripts/version.sh)"
scripts/version.sh --check
platforms=("$@")
[[ $# -gt 0 ]] || platforms=(linux)

case "$(uname -s)" in
  Linux) host_lib=libtumblefire_client.so ;;
  Darwin) host_lib=libtumblefire_client.dylib ;;
  *) host_lib=tumblefire_client.dll ;;
esac
[[ -f "godot/bin/release/$host_lib" ]] || scripts/build.sh --release
# The exporter is an editor, and editors load the debug library; any build of it will do.
if [[ ! -f "godot/bin/debug/$host_lib" ]]; then
  mkdir -p godot/bin/debug
  cp "godot/bin/release/$host_lib" godot/bin/debug/
fi
# See build.sh: Godot 4.7 crashes if it has to discover the extension by itself.
mkdir -p godot/.godot
echo "res://tumblefire.gdextension" > godot/.godot/extension_list.cfg
"$godot" --headless --path godot --import

mkdir -p dist
tools/package/licenses.sh dist/licenses

# Every archive gets the same extras.
extras() { # <directory> <how to start>
  sed -e "s/@VERSION@/$version/" -e "s|@START@|$2|" tools/package/README.txt > "$1/README.txt"
  cp -r dist/licenses "$1/licenses"
}
export_preset() { # <preset> <file>
  rm -rf "$(dirname "$2")"
  mkdir -p "$(dirname "$2")"
  "$godot" --headless --path godot --export-release "$1" "$PWD/$2" 2>&1 | tee "dist/$1.log"
  # Godot reports some failures only in its output.
  if [[ ! -s "$2" ]] || grep -E '^(ERROR|SCRIPT ERROR)|Export .*failed' "dist/$1.log"; then
    echo "exporting $1 failed" >&2
    exit 1
  fi
}
must_have() {
  for f in "$@"; do
    [[ -s "$f" ]] || { echo "missing from the export: $f" >&2; exit 1; }
  done
}

for platform in "${platforms[@]}"; do
  case "$platform" in
    linux) name="tumblefire-$version-linux-x86_64" preset=Linux file=tumblefire.x86_64 ;;
    windows) name="tumblefire-$version-windows-x86_64" preset=Windows file=tumblefire.exe ;;
    macos) name="tumblefire-$version-macos-universal" preset=macOS file=app.zip ;;
    *) echo "unknown platform: $platform" >&2; exit 2 ;;
  esac
  dir="dist/$name"
  export_preset "$preset" "$dir/$file"
  case "$platform" in
    linux)
      must_have "$dir"/{tumblefire.x86_64,tumblefire.pck,libtumblefire_client.so}
      extras "$dir" "run ./tumblefire.x86_64"
      ;;
    windows)
      must_have "$dir"/{tumblefire.exe,tumblefire.pck,tumblefire_client.dll}
      extras "$dir" "run tumblefire.exe"
      sed -i.bak 's/$/\r/' "$dir/README.txt" && rm "$dir/README.txt.bak"
      ;;
    macos)
      (cd "$dir" && unzip -q app.zip && rm app.zip)
      app="$dir/Tumblefire.app/Contents"
      must_have "$app"/{MacOS/Tumblefire,Resources/Tumblefire.pck,Frameworks/libtumblefire_client.dylib}
      extras "$dir" "see below"
      ;;
  esac
  rm -f "dist/$name.zip"
  (cd dist && zip -qry "$name.zip" "$name")
done
ls -l dist/*.zip
