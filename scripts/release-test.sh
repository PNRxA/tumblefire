#!/usr/bin/env bash
# Tries what release.sh decides about versions, releases and `latest`, against a pretended GitHub.
set -euo pipefail

release="$(cd "$(dirname "$0")" && pwd)/release.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export GH_REPO=someone/tumblefire GITHUB_RUN_ID=77 GITHUB_STEP_SUMMARY="$work/summary.md"
export PATH="$work/bin:$PATH" work

# The stand-in for `gh`. Keeps releases.json and tags.json as GitHub would, notes in `calls` what
# changes something, and fails at what `trouble` says.
mkdir "$work/bin"
cat > "$work/bin/gh" << 'END'
#!/usr/bin/env bash
set -euo pipefail
cd "$work"
change() { jq "${@:2}" "$1" > new.json; mv new.json "$1"; }
trouble="$(cat trouble)"
if [[ "$1" == api && "$2" == --paginate ]]; then
  case "$3" in
    repos/someone/tumblefire/releases*) list=releases ;;
    repos/someone/tumblefire/git/matching-refs/tags/*) list=tags ;;
  esac
  if [[ "$trouble" == "$list" ]]; then echo '{"message": "Not Found", "status": "404"}'; exit 1; fi
  if [[ $list == releases ]]; then
    jq -r "$5" releases.json
  else
    jq --arg like "refs/tags/${3##*/}" '[.[] | select(.ref | startswith($like))]' tags.json | jq -r "$5"
  fi
  exit
fi
echo "$*" >> calls
case "$1 $2" in
  "api --method") change releases.json --arg id "${4##*/}" 'map(select("\(.id)" != $id))' ;;
  "release create")
    tag="$3" target="" notes="" prerelease=false; shift 3
    while [[ $# -gt 0 ]]; do
      case "$1" in
        --target) target="$2"; shift ;;
        --notes) notes="$2"; shift ;;
        --title) shift ;;
        --prerelease) prerelease=true ;;
      esac
      shift
    done
    if [[ "$trouble" == nothing-made ]]; then exit 1; fi
    if [[ "$trouble" != only-tag ]]; then
      change releases.json --arg tag "$tag" --arg notes "$notes" --argjson prerelease "$prerelease" \
        --argjson draft "$([[ "$trouble" == only-draft ]] && echo true || echo false)" \
        '. + [{id: 500, tag_name: $tag, $draft, $prerelease, body: "\($notes)\n## What is new",
          author: {login: "github-actions[bot]"}}]'
    fi
    if [[ -n "$target" && "$trouble" != only-draft ]]; then
      change tags.json --arg ref "refs/tags/$tag" --arg sha "$target" \
        'if any(.ref == $ref) then . else . + [{$ref, object: {$sha}}] end'
    fi
    [[ -z "$trouble" ]] || exit 1
    ;;
esac
END
chmod +x "$work/bin/gh"

# What there is: "release|draft|prerelease <tag> [<author> [<run that made it>]]", or
# "tag <tag> <commit>".
given() {
  local entry kind tag by run
  echo '[]' | tee "$work/releases.json" > "$work/tags.json"
  : > "$work/calls"
  : > "$work/trouble"
  for entry in "$@"; do
    read -r kind tag by run <<< "$entry"
    if [[ $kind == tag ]]; then
      jq --arg ref "refs/tags/$tag" --arg sha "$by" '. + [{$ref, object: {$sha}}]' "$work/tags.json"
    else
      jq --arg kind "$kind" --arg tag "$tag" --arg by "${by:-someone}" --arg run "$run" \
        '. + [{id: (length + 1), tag_name: $tag, draft: ($kind == "draft"),
          prerelease: ($kind == "prerelease"), author: {login: $by},
          body: (if $run == "" then null else "<!-- made by run \($run) -->\nNews" end)}]' \
        "$work/releases.json"
    fi > "$work/new.json"
    if [[ $kind == tag ]]; then kind=tags; else kind=releases; fi
    mv "$work/new.json" "$work/$kind.json"
  done
}
trouble() { echo "$1" > "$work/trouble"; }

failures=0
same() { # <what> <expected> <got>
  if [[ "$2" == "$3" ]]; then return; fi
  printf '%s: expected "%s", got "%s"\n' "$@" >&2
  failures=$((failures + 1))
}
# <what> <expected output, or "failed"> <command>...
expect() {
  local what="$1" expected="$2" got
  shift 2
  got="$("$release" "$@" 2> /dev/null)" || got="failed"
  same "$what" "$expected" "$got"
}
# <what> <words that the explanation must have> <command>...
refuses() {
  local what="$1" words="$2"
  shift 2
  : > "$GITHUB_STEP_SUMMARY"
  expect "$what" "failed" "$@"
  if ! grep -qF -- "$words" "$GITHUB_STEP_SUMMARY"; then
    same "$what" "an explanation with $words" "$(cat "$GITHUB_STEP_SUMMARY")"
  fi
}
# <what> <expected calls that change something> <command>...
changes() {
  local what="$1" expected="$2"
  shift 2
  : > "$work/calls"
  "$release" "$@" > /dev/null 2>&1 || echo "failed" >> "$work/calls"
  same "$what" "$expected" "$(cat "$work/calls")"
}
planned() { printf '%s\n' "publish=$1" "version=$2" "tag=v$2"; }

here=1234567890123456789012345678901234567890
elsewhere=9999999999999999999999999999999999999999
bot="github-actions[bot]"
main=refs/heads/main
click=(plan workflow_dispatch "$main" "$here" true)

# ---------------------------------------------------------------- what a run is for

trial="$(planned false 0.0.0-test.g1234567)"
given
expect "a push to release-test" "$trial" plan push refs/heads/release-test "$here" "" ""
expect "by hand" "$trial" plan workflow_dispatch "$main" "$here" false ""
expect "by hand, with a version but without publish" "$trial" \
  plan workflow_dispatch "$main" "$here" false 0.2.0
expect "by hand, on another branch" "$trial" plan workflow_dispatch refs/heads/other "$here" false ""
expect "by hand, with a tag selected" "$trial" plan workflow_dispatch refs/tags/v0.2.0 "$here" false ""
expect "a pushed tag" "$(planned true 0.2.0)" plan push refs/tags/v0.2.0 "$here" "" ""
refuses "a tag that is not a version" "is not a version" plan push refs/tags/0.2 "$here" "" ""
given "release v0.2.0" "tag v0.2.0 $here"
expect "a release made on GitHub" "$(planned true 0.2.0)" plan push refs/tags/v0.2.0 "$here" "" ""

given
expect "one click" "$(planned true 0.2.0)" "${click[@]}" 0.2.0
expect "with a v" "$(planned true 0.2.0)" "${click[@]}" v0.2.0
expect "a prerelease" "$(planned true 0.2.0-rc.1)" "${click[@]}" 0.2.0-rc.1
refuses "no version" "Which version?" "${click[@]}" ""
refuses "nothing but a v" "Which version?" "${click[@]}" v
# shellcheck disable=SC2016 # Such a version must not be run.
for bad in 0.2 0.2.0.1 01.2.0 vv0.2.0 V0.2.0 0.2.0- 0.2.0+build "0.2.0 " latest '$(id)' '0.2.0"; id' \
  $'0.2.0\npublish=true' ; do
  refuses "the version $bad" "not a version" "${click[@]}" "$bad"
done
for ref in refs/heads/other refs/heads/release-test refs/tags/v0.1.0 refs/tags/main; do
  refuses "one click on $ref" "made from main" plan workflow_dispatch "$ref" "$here" true 0.2.0
done

given "release v0.1.0" "tag v0.1.0 $elsewhere" "tag v0.2.0-rc.1 $elsewhere" "tag v0.2.01 $here"
expect "others of a similar name" "$(planned true 0.2.0)" "${click[@]}" 0.2.0
given "tag v0.2.0 $elsewhere"
refuses "a tag elsewhere" "a tag v0.2.0 already" "${click[@]}" 0.2.0
given "tag v0.2.0 $here"
refuses "a tag right here" "a tag v0.2.0 already" "${click[@]}" 0.2.0
for by in someone "$bot" "$bot 76" "someone 77"; do
  given "release v0.2.0 $by" "tag v0.2.0 $here"
  refuses "a release by $by" "a release v0.2.0 already" "${click[@]}" 0.2.0
done
given "release v0.2.0 $bot 77" "tag v0.2.0 $here"
expect "all jobs again, after releasing" "$(planned true 0.2.0)" "${click[@]}" 0.2.0
given "release v0.2.0 $bot 77" "tag v0.2.0 $elsewhere"
refuses "its tag was moved since" "a tag v0.2.0 already" "${click[@]}" 0.2.0
given
trouble releases
refuses "no answer about releases" "did not say which releases" "${click[@]}" 0.2.0
expect "no answer about releases, for a tag" "failed" plan push refs/tags/v0.2.0 "$here" "" ""
trouble tags
refuses "no answer about tags" "did not say which tags" "${click[@]}" 0.2.0

# ---------------------------------------------------------------- making the release

attach() { echo "release upload v0.2.0 a b --clobber"; }
create() { # <tag> <options in between>
  echo "release create $1 --target $here --notes <!-- made by run 77 -->" \
    "--generate-notes --title Tumblefire $1${2:+ $2} a b"
}
new=(publish --target "$here" v0.2.0 a b)

given "release v0.2.0" "tag v0.2.0 $here"
changes "made on GitHub" "$(attach)" publish v0.2.0 a b
given "tag v0.2.0 $here"
changes "a pushed tag" "release create v0.2.0 --verify-tag --generate-notes --title Tumblefire v0.2.0 a b" \
  publish v0.2.0 a b
given "draft v0.2.0 $bot" "tag v0.2.0 $here"
changes "a pushed tag, cut off" "$(attach)"$'\n'"release edit v0.2.0 --draft=false" publish v0.2.0 a b

given "release v0.1.0"
changes "one click" "$(create v0.2.0)" "${new[@]}"
expect "and its image" "0.2.0 latest" image-tags v0.2.0
same "the tag it made" "refs/tags/v0.2.0 $here" \
  "$(jq -r '.[] | "\(.ref) \(.object.sha)"' "$work/tags.json")"
changes "the same again" "$(attach)" "${new[@]}"
GITHUB_RUN_ID=78 changes "the same from another run" "failed" "${new[@]}"
given "release v0.3.0"
changes "an older version" "$(create v0.2.0 --latest=false)" "${new[@]}"
expect "and its image" "0.2.0" image-tags v0.2.0
given
changes "a prerelease" "$(create v0.2.0-rc.1 --prerelease)" \
  publish --target "$here" v0.2.0-rc.1 a b
expect "and its image" "0.2.0-rc.1" image-tags v0.2.0-rc.1
for entry in "release v0.2.0" "draft v0.2.0" "draft v0.2.0 $bot 76" "tag v0.2.0 $elsewhere"; do
  given "$entry"
  changes "nothing is done to: $entry" "failed" "${new[@]}"
  refuses "nor before: $entry" "already" vacant v0.2.0 "$here" false
done
for what in releases tags; do
  given
  trouble $what
  changes "no answer about $what" "failed" "${new[@]}"
done
given
changes "a trial changes nothing" "" publish --dry-run --target "$here" v0.2.0 a b
given "draft v0.2.0 $bot 77"
changes "nor cleans up" "" publish --dry-run --target "$here" v0.2.0 a b

# A tag alone is only trusted once this run has begun.
given "tag v0.2.0 $here"
refuses "somebody else's tag, right here" "a tag v0.2.0 already" vacant v0.2.0 "$here" false
expect "a tag of an earlier attempt" "" vacant v0.2.0 "$here" true
given "tag v0.2.0 $elsewhere"
refuses "a tag elsewhere, all the same" "a tag v0.2.0 already" vacant v0.2.0 "$here" true

# Cut off, then "Re-run failed jobs".
for what in nothing-made only-draft only-tag; do
  given
  trouble $what
  changes "cut off: $what" "$(create v0.2.0)"$'\n'"failed" "${new[@]}"
  trouble ""
  expect "$what: go on" "" vacant v0.2.0 "$here" true
  cleanup=""
  if [[ $what == only-draft ]]; then
    cleanup="api --method DELETE repos/someone/tumblefire/releases/500"$'\n'
  fi
  changes "$what: once more" "$cleanup$(create v0.2.0)" "${new[@]}"
  same "$what: releases in the end" "v0.2.0 false" \
    "$(jq -r '.[] | "\(.tag_name) \(.draft)"' "$work/releases.json")"
done

# ---------------------------------------------------------------- `latest`

given
expect "the first release, not listed" "0.2.0 latest" image-tags v0.2.0
given "release v0.2.0"
expect "the only release" "0.2.0 latest" image-tags v0.2.0
# The same question again, some time later.
given "release v0.3.0" "release v0.2.0"
expect "a late second attempt" "0.2.0" image-tags v0.2.0
expect "the newest" "0.3.0 latest" image-tags v0.3.0
given "release v0.10.0" "release v0.9.0"
expect "ten is more than nine" "0.10.0 latest" image-tags v0.10.0
expect "nine is less than ten" "0.9.0" image-tags v0.9.0

given "draft v0.4.0" "prerelease v0.3.0" "release v0.4.0-rc.1" "release v0.2.0"
expect "drafts and prereleases do not count" "0.2.0 latest" image-tags v0.2.0
expect "a prerelease by checkbox" "0.3.0" image-tags v0.3.0
expect "a prerelease by name" "0.4.0-rc.1" image-tags v0.4.0-rc.1

trouble releases
expect "no answer from GitHub" "failed" image-tags v0.2.0

# ---------------------------------------------------------------- the address of the Lilypad server

key=abcdefghijklmnopqrstuvwxyz234567abcdefghijklmnopqrsq
expect "an address" "" lilypad "example.com:5459/$key"
expect "with IPv6" "" lilypad "[2001:db8::1]:5459/$key"
for bad in "" " " example.com example.com:5459 example.com:5459/ "$key" "/$key" "example.com:/$key" \
  "example.com:5459/${key%?}" "example.com:5459/${key}q" "example.com:5459/${key%q}b" \
  "https://example.com:5459/$key" "example.com:5459/$key " ; do
  refuses "the address \"$bad\"" "missing or incomplete" lilypad "$bad"
done
# If the client in this checkout does not use the address, no library is expected to have it.
if grep -rqF 'option_env!("LILYPAD_SERVER")' "$(dirname "$release")/../crates/client/src"; then
  printf '\0old.example.com:5459/%s\0' "$key" > "$work/library"
  expect "built with it" "" lilypad "old.example.com:5459/$key" "$work/library"
  refuses "built with an older one" "without the address" lilypad "new.example.com:5459/$key" "$work/library"
fi

if [[ $failures -gt 0 ]]; then exit 1; fi
echo "release.sh decides as it should"
