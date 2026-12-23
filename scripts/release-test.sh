#!/usr/bin/env bash
# Tries what release.sh decides about versions and `latest`, with a pretended list of releases.
set -euo pipefail

release="$(cd "$(dirname "$0")" && pwd)/release.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export GH_REPO=someone/tumblefire GITHUB_STEP_SUMMARY="$work/summary.md" PATH="$work:$PATH"
printf '#!/bin/sh\ncat "%s/releases"\nexit "$(cat "%s/status")"\n' "$work" "$work" > "$work/gh"
chmod +x "$work/gh"
echo 0 > "$work/status"

# <draft?> <prerelease?> <tag>, one per argument.
given() {
  local entry draft prerelease tag
  : > "$work/releases"
  for entry in "$@"; do
    read -r draft prerelease tag <<< "$entry"
    printf '%s\t%s\tfalse\tsomeone\t%s\thttps://example.com\n' "$draft" "$prerelease" "$tag" \
      >> "$work/releases"
  done
}
failures=0
# <what> <expected> <command>...
expect() {
  local what="$1" expected="$2" got
  shift 2
  got="$("$release" "$@" 2> /dev/null)" || got="failed"
  if [[ "$got" == "$expected" ]]; then return; fi
  echo "$what: expected \"$expected\", got \"$got\"" >&2
  failures=$((failures + 1))
}

given
expect "a branch" "version=0.0.0-test.g1234567" plan branch main 123456789
expect "a tag" "version=0.2.0" plan tag v0.2.0 123456789
expect "not a version" "failed" plan tag 0.2 123456789
expect "the first release, not listed" "0.2.0 latest" image-tags v0.2.0

given "false false v0.2.0"
expect "the only release" "0.2.0 latest" image-tags v0.2.0
# The same question again, some time later.
given "false false v0.3.0" "false false v0.2.0"
expect "a late second attempt" "0.2.0" image-tags v0.2.0
expect "the newest" "0.3.0 latest" image-tags v0.3.0
given "false false v0.10.0" "false false v0.9.0"
expect "ten is more than nine" "0.10.0 latest" image-tags v0.10.0
expect "nine is less than ten" "0.9.0" image-tags v0.9.0

given "true false v0.4.0" "false true v0.3.0" "false false v0.4.0-rc.1" "false false v0.2.0"
expect "drafts and prereleases do not count" "0.2.0 latest" image-tags v0.2.0
expect "a prerelease by checkbox" "0.3.0" image-tags v0.3.0
expect "a prerelease by name" "0.4.0-rc.1" image-tags v0.4.0-rc.1

echo 1 > "$work/status"
expect "no answer from GitHub" "failed" image-tags v0.2.0

if [[ $failures -gt 0 ]]; then exit 1; fi
echo "release.sh decides as it should"
