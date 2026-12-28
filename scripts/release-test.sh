#!/usr/bin/env bash
# Tries what release.sh decides about versions, releases and `latest`, against a pretended GitHub.
set -euo pipefail

release="$(cd "$(dirname "$0")" && pwd)/release.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export GH_REPO=someone/tumblefire GITHUB_RUN_ID=77 PAUSE=0 GITHUB_STEP_SUMMARY="$work/summary.md"
export PATH="$work/bin:$PATH" PRETENDED="$work"

# The stand-in for `gh`. Keeps releases.json, tags.json and assets/<release>/<file> as GitHub would,
# notes in `calls` what changes something, and fails at what `trouble` says. The jobs of a run are in
# jobs.<n>, for the n-th time somebody asks, and those of its earlier attempts in attempt.<n>.
mkdir "$work/bin"
cat > "$work/bin/gh" << 'END'
#!/usr/bin/env bash
set -euo pipefail
here="$PWD"
cd "$PRETENDED"
change() { jq "${@:2}" "$1" > new.json; mv new.json "$1"; }
trouble="$(cat trouble)"
fail_if() { if [[ "$trouble" == "$1" ]]; then echo '{"message": "Not Found", "status": "404"}'; exit 1; fi; }
id_of() { jq -r --arg tag "$1" 'map(select(.tag_name == $tag)) | sort_by(.draft)[0].id // empty' releases.json; }
store() { # <release> <file>...
  mkdir -p "assets/$1"
  (cd "$here" && cp "${@:2}" "$PRETENDED/assets/$1/")
}
if [[ "$1" == api && "$2" != --method ]]; then
  case "$*" in
    *" repos/someone/tumblefire/releases?"*)
      fail_if releases
      jq -r "$5" releases.json ;;
    *" repos/someone/tumblefire/git/matching-refs/tags/"*)
      fail_if tags
      jq --arg like "refs/tags/${3##*/}" '[.[] | select(.ref | startswith($like))]' tags.json | jq -r "$5" ;;
    *" repos/someone/tumblefire/commits/tags/"*)
      fail_if commits
      jq -r --arg ref "refs/tags/${2##*/}" '.[] | select(.ref == $ref) | .peeled // .object.sha' tags.json ;;
    *"/assets?per_page=100 "*)
      fail_if assets
      release="${3%/assets*}" release="${release##*/}"
      mkdir -p "assets/$release"
      { find "assets/$release" -type f; [[ "$trouble" != half ]] || echo half/SHA256SUMS.txt; } |
        jq -R '{name: sub(".*/"; ""), id: (sub("^assets/"; "") | sub("/"; "+")),
          state: (if startswith("half") then "starter" else "uploaded" end)}' | jq -s . | jq -r "$5" ;;
    *" Accept: application/octet-stream repos/someone/tumblefire/releases/assets/"*)
      fail_if content
      id="${4##*/}"
      cat "assets/${id/+//}" ;;
    *"/actions/runs/77/attempts/"[12]"/jobs?per_page=100 "*)
      attempt="${3%/jobs*}" attempt="${attempt##*/}"
      [[ "$trouble" != "attempt $attempt" ]] || exit 1
      jq -r "$5" "attempt.$attempt" ;;
    *"/actions/runs/77/attempts/3/jobs?per_page=100 "*)
      asked=$(($(cat asked) + 1))
      echo $asked > asked
      [[ -f jobs.$asked ]] || exit 1
      jq -r "$5" "jobs.$asked" ;;
    *) echo "unexpected: $*" >&2; exit 1 ;;
  esac
  exit
fi
args=()
for arg in "$@"; do
  if [[ -f "$here/$arg" || -f "$arg" ]]; then arg="${arg##*/}"; fi
  args+=("$arg")
done
echo "${args[*]}" >> calls
case "$1 $2" in
  "api --method") change releases.json --arg id "${4##*/}" 'map(select("\(.id)" != $id))' ;;
  "release edit") change releases.json --arg tag "$3" 'map(if .tag_name == $tag then .draft = false else . end)' ;;
  "release upload")
    files=("${@:4}") files=("${files[@]:0:${#files[@]}-1}")
    if [[ "$trouble" == "upload ${files[0]##*/}" ]]; then
      rm -f "assets/$(id_of "$3")/${files[0]##*/}" # It deletes before it uploads.
      exit 1
    fi
    store "$(id_of "$3")" "${files[@]}" ;;
  "release create")
    tag="$3" target="" prerelease=false files=(); shift 3
    : > notes
    while [[ $# -gt 0 ]]; do
      case "$1" in
        --target) target="$2"; shift ;;
        --notes-file) [[ "$2" == - ]] && cat > notes; shift ;;
        --title) shift ;;
        --prerelease) prerelease=true ;;
        --*) ;;
        *) files+=("$1") ;;
      esac
      shift
    done
    if [[ "$trouble" == nothing-made ]]; then exit 1; fi
    if [[ "$trouble" != only-tag ]]; then
      change releases.json --arg tag "$tag" --rawfile notes notes --argjson prerelease "$prerelease" \
        --argjson draft "$([[ "$trouble" == only-draft ]] && echo true || echo false)" \
        '. + [{id: 500, tag_name: $tag, $draft, $prerelease, body: "\($notes)\n\n## What is new",
          author: {login: "github-actions[bot]"}}]'
      store 500 "${files[@]}"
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
# "tag <tag> <commit>". The ids of the releases are 1, 2, 3...
given() {
  local entry kind tag by run
  echo '[]' | tee "$work/releases.json" > "$work/tags.json"
  : > "$work/calls"
  : > "$work/trouble"
  rm -rf "$work/assets"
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
# <what> <words that the summary must have> <command>...
explains() {
  local what="$1" words="$2"
  shift 2
  : > "$GITHUB_STEP_SUMMARY"
  "$release" "$@" > /dev/null 2>&1 || same "$what" "success" "failed"
  if ! grep -qF -- "$words" "$GITHUB_STEP_SUMMARY"; then
    same "$what" "a summary with $words" "$(cat "$GITHUB_STEP_SUMMARY")"
  fi
}
planned() { printf '%s\n' "publish=$1" "version=$2" "tag=v$2"; }

here=1234567890123456789012345678901234567890
elsewhere=9999999999999999999999999999999999999999
bot="github-actions[bot]"
main=refs/heads/main
click=(plan workflow_dispatch "$main" "$here" true)
workflow="$(dirname "$release")/../.github/workflows/release.yml"
cd "$work" # Away from the notes of real releases.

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

sums() { (cd "$work" && sha256sum "$@"); }
published() { cat "$work/assets/$1/SHA256SUMS.txt"; }
mkdir first mac
echo 1 > linux; echo 2 > windows; echo 3 > mac/mac-game; echo 4 > mac/mac-server
sums linux windows | tee SHA256SUMS.txt > first/SHA256SUMS.txt
(cd mac && sha256sum mac-game mac-server > SHA256SUMS.txt)
files=(SHA256SUMS.txt linux windows)
names="${files[*]}"
annotation=5555555555555555555555555555555555555555

attach() { printf 'release upload v0.2.0 %s --clobber\n' SHA256SUMS.txt "linux windows"; }
create() { # <tag> <options in between>
  echo "release create $1 --target $here --notes-file -" \
    "--generate-notes --title Tumblefire $1${2:+ $2} $names"
}
old=(publish v0.2.0 "$here" "${files[@]}")
new=(publish --new v0.2.0 "$here" "${files[@]}")

given "release v0.2.0" "tag v0.2.0 $here"
changes "made on GitHub" "$(attach)" "${old[@]}"
same "and its checksums" "$(sums linux windows)" "$(published 1)"
given "tag v0.2.0 $here"
changes "a pushed tag" "release create v0.2.0 --verify-tag --generate-notes --title Tumblefire v0.2.0 $names" \
  "${old[@]}"
given "draft v0.2.0 $bot" "tag v0.2.0 $here"
changes "a pushed tag, cut off" "$(attach)"$'\n'"release edit v0.2.0 --draft=false" "${old[@]}"
given "release v0.2.0" "tag v0.2.0 $elsewhere"
changes "a tag that was moved meanwhile" "failed" "${old[@]}"
given "release v0.2.0" "tag v0.2.0 $annotation"
jq --arg commit "$here" '.[0].peeled = $commit' "$work/tags.json" > "$work/new.json"
mv "$work/new.json" "$work/tags.json"
changes "an annotated tag" "$(attach)" "${old[@]}"

given "release v0.1.0"
changes "one click" "$(create v0.2.0)" "${new[@]}"
expect "and its image" "0.2.0 latest" image-tags v0.2.0
same "the tag it made" "refs/tags/v0.2.0 $here" \
  "$(jq -r '.[] | "\(.ref) \(.object.sha)"' "$work/tags.json")"
changes "the same again" "release upload v0.2.0 linux windows --clobber" "${new[@]}"
GITHUB_RUN_ID=78 changes "the same from another run" "failed" "${new[@]}"
given "release v0.3.0"
changes "an older version" "$(create v0.2.0 --latest=false)" "${new[@]}"
expect "and its image" "0.2.0" image-tags v0.2.0
given
changes "a prerelease" "$(create v0.2.0-rc.1 --prerelease)" \
  publish --new v0.2.0-rc.1 "$here" "${files[@]}"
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
changes "a trial changes nothing" "" publish --dry-run --new v0.2.0 "$here" "${files[@]}"
given "draft v0.2.0 $bot 77"
changes "nor cleans up" "" publish --dry-run --new v0.2.0 "$here" "${files[@]}"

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

# ---------------------------------------------------------------- its notes

mkdir release-notes
body() { jq -r '.[-1].body' releases.json; }
by_us="<!-- made by run 77 -->"
theirs=$'\n\n\n## What is new'
push=(plan push refs/tags/v0.2.0 "$here" "" "")
by_tag="release create v0.2.0 --verify-tag --notes-file - --generate-notes --title Tumblefire v0.2.0 $names"
# <what> <what comes of them>, for the notes in INPUT_NOTES or the file.
makes() {
  given
  : > "$GITHUB_STEP_SUMMARY"
  expect "$1: planned" "$(planned true 0.2.0)" "${click[@]}" 0.2.0
  same "$1: shown" "$2" "$(sed '1,/^---$/d' "$GITHUB_STEP_SUMMARY" | tail -n +2)"
  changes "$1: one click" "$(create v0.2.0)" "${new[@]}"
  same "$1: the notes" "$by_us"$'\n\n'"$2$theirs" "$(body)"
  changes "$1: the same again" "release upload v0.2.0 linux windows --clobber" "${new[@]}"
  same "$1: the notes, still" "$by_us"$'\n\n'"$2$theirs" "$(body)"
  given "tag v0.2.0 $here"
  changes "$1: a pushed tag" "$by_tag" "${old[@]}"
  same "$1: the notes of a pushed tag" "$2$theirs" "$(body)"
}
# <what> <words of the explanation>, likewise.
unusable() {
  given
  refuses "$1" "$2" "${click[@]}" 0.2.0
  refuses "$1, for a pushed tag" "$2" "${push[@]}"
  expect "$1: a trial goes on" "$trial" plan workflow_dispatch "$main" "$here" false 0.2.0
  explains "$1: but says so" "$2" plan workflow_dispatch "$main" "$here" false 0.2.0
  changes "$1: to its end" "" publish --dry-run --new v0.0.0-test.g1234567 "$here" "${files[@]}"
}

given
explains "no notes" "only GitHub's own list" "${click[@]}" 0.2.0
changes "no notes" "$(create v0.2.0)" "${new[@]}"
same "only the comment" "$by_us$theirs" "$(body)"
echo "From the file, {version} and {version}" > release-notes/0.2.0.md
echo "Of another" > release-notes/0.2.0-rc.1.md
given
explains "a file" "\`release-notes/0.2.0.md\`, followed by" "${click[@]}" 0.2.0
explains "a file, with a v" "From the file, 0.2.0 and 0.2.0" "${click[@]}" v0.2.0
explains "a file, for a pushed tag" "From the file, 0.2.0 and 0.2.0" "${push[@]}"
explains "a file, for a trial" "From the file, 0.2.0 and 0.2.0" \
  plan workflow_dispatch refs/heads/other "$here" false v0.2.0
explains "a trial without a version" "only GitHub's own list" plan push refs/heads/release-test "$here" "" ""
explains "a trial with another version" "only GitHub's own list" \
  plan workflow_dispatch "$main" "$here" false ../release-notes/0.2.0
makes "a file" "From the file, 0.2.0 and 0.2.0"
for blank in "" " " $' \t\r\n\n'; do
  INPUT_NOTES="$blank" makes "blanks typed in" "From the file, 0.2.0 and 0.2.0"
done
given
INPUT_NOTES="Typed in for {version}" explains "both" "what was typed in, followed by" "${click[@]}" 0.2.0
INPUT_NOTES="Typed in for {version}" makes "both" "Typed in for 0.2.0"

# Whoever has written notes keeps them.
given "release v0.2.0 someone 5" "tag v0.2.0 $here"
before="$(cat releases.json)"
explains "a release made on GitHub" "keeps its title and notes" "${push[@]}"
changes "a release made on GitHub" "$(attach)" "${old[@]}"
same "it keeps its notes" "$before" "$(cat releases.json)"

# shellcheck disable=SC2016 # Nothing of this must be run.
awkward=('It'"'"'s "new" `touch oops` $(touch oops) ${HOME} \n %s & \1 ${{ github.token }}' \
  "--draft" "-" "@linux" "linux" "🎉 Grüße" $'one\n\n  two' $'EOF\npublish=false\n::error::no\n```')
for text in "${awkward[@]}"; do
  INPUT_NOTES="$text" makes "typed in: $text" "$text"
  printf '%s\n' "$text" > release-notes/0.2.0.md
  makes "in the file: $text" "$text"
done
same "nothing was run" "" "$(ls oops 2> /dev/null)"
INPUT_NOTES=$'one\r\n\r\ntwo\r\n' makes "from Windows" $'one\n\ntwo'
printf 'one\r\n\r\ntwo\r\n' > release-notes/0.2.0.md
makes "a file from Windows" $'one\n\ntwo'
same "notes are not in the log" "" \
  "$(INPUT_NOTES="::error::no" "$release" "${click[@]}" 0.3.0 2>&1 | grep "::")"

for text in "$by_us" $'News\n<!-- made by run 76 -->' $'News\r\n<!-- made\r by run 5 -->' \
  "<!-- made by run {version} -->" $'News\n\n**Full Changelog**: https://example.com'; do
  INPUT_NOTES="$text" unusable "typed in: $text" "Leave out both"
  printf '%s\n' "$text" > release-notes/0.2.0.md
  refuses "in the file: $text" "about \`release-notes/0.2.0.md\`" "${click[@]}" 0.2.0
done
letters() { head -c "$1" /dev/zero | tr '\0' x; }
letters 120001 > release-notes/0.2.0.md
refuses "too long" "GitHub takes 125,000" "${click[@]}" 0.2.0
INPUT_NOTES="$(letters 120001)" unusable "too long" "GitHub takes 125,000"
# Characters, not bytes: this is more than fits into an argument.
letters 119000 | sed 's/x/🎉/g' > release-notes/0.2.0.md
given
expect "long, but not too long" "$(planned true 0.2.0)" "${click[@]}" 0.2.0
changes "long" "$(create v0.2.0)" "${new[@]}"
same "all of it is there" "$(cat release-notes/0.2.0.md)" "$(body | sed -n 3p)"
rm -r release-notes

# Those in this repository.
given
cd "$(dirname "$release")/.."
for file in release-notes/[!R]*; do
  explains "$file" "\`$file\`, followed by" "${click[@]}" "$(basename "$file" .md)"
done
cd "$work"
for job in plan publish; do
  # shellcheck disable=SC2016 # As it is in the file.
  same "the job $job gets what was typed in" 1 "$(sed -n "/^  $job:/,/^  [a-z-]*:$/p" "$workflow" |
    grep -c 'INPUT_NOTES: ${{ inputs.notes }}$')"
done

# ---------------------------------------------------------------- the Mac, some time later

mac=(mac/SHA256SUMS.txt mac/mac-game mac/mac-server)
add=(add 1 v0.2.0 "$here" first/SHA256SUMS.txt "${mac[@]}")
upload_sums="release upload v0.2.0 SHA256SUMS.txt --clobber"
upload_mac="release upload v0.2.0 mac-game mac-server --clobber"
everything="$(sums linux windows; tail -n 2 mac/SHA256SUMS.txt)"
everything="$(sort -k 2 <<< "$everything")"

for kind in "release v0.2.0" "prerelease v0.2.0" "release v0.2.0 $bot 77"; do
  given "$kind" "tag v0.2.0 $here"
  "$release" "${old[@]}" > /dev/null 2>&1
  before="$(cat releases.json)"
  expect "$kind: which one" $'release=1\npublic=true' release-id v0.2.0
  changes "$kind: the Mac" "$upload_sums"$'\n'"$upload_mac" "${add[@]}"
  same "$kind: checksums" "$everything" "$(published 1)"
  changes "$kind: the Mac again" "$upload_mac" "${add[@]}"
  same "$kind: checksums, still" "$everything" "$(published 1)"
  changes "$kind: the others again" "release upload v0.2.0 linux windows --clobber" "${old[@]}"
  same "$kind: the Mac's stay" "$everything" "$(published 1)"
  echo 5 > mac/mac-game
  (cd mac && sha256sum mac-game mac-server > SHA256SUMS.txt)
  changes "$kind: another build" "$upload_sums"$'\n'"$upload_mac" "${add[@]}"
  same "$kind: no line twice" "4 $(grep mac-game mac/SHA256SUMS.txt)" \
    "$(published 1 | wc -l) $(published 1 | grep mac-game)"
  echo 3 > mac/mac-game
  (cd mac && sha256sum mac-game mac-server > SHA256SUMS.txt)
  same "$kind: nothing else changed" "$before" "$(cat releases.json)"
done

given "release v0.2.0" "tag v0.2.0 $here"
"$release" "${old[@]}" > /dev/null 2>&1
trouble "upload SHA256SUMS.txt"
changes "cut off while replacing the checksums" "$upload_sums"$'\n'"failed" "${add[@]}"
same "they are gone" "linux windows" "$(cd assets/1 && echo *)"
trouble ""
changes "once more" "$upload_sums"$'\n'"$upload_mac" "${add[@]}"
same "all of them are back" "$everything" "$(published 1)"
given "release v0.2.0" "tag v0.2.0 $here"
trouble half
changes "somebody's upload was cut off" "$upload_sums"$'\n'"$upload_mac" "${add[@]}"
same "it does not count" "$everything" "$(published 1)"

# With a newer release in between.
given "release v0.2.0" "tag v0.2.0 $here"
"$release" "${old[@]}" > /dev/null 2>&1
"$release" publish --new v0.3.0 "$elsewhere" "${files[@]}" > /dev/null 2>&1
before="$(cat releases.json)"
changes "late, after another release" "$upload_sums"$'\n'"$upload_mac" "${add[@]}"
same "that one is untouched" "$(sums linux windows)" "$(published 500)"
same "and so is what they say" "$before" "$(cat releases.json)"
expect "latest stays with it" "0.3.0 latest" image-tags v0.3.0

expect "the release is gone, which one" "failed" release-id v0.1.0

# A draft of a person gets its files, but its image is not published before it is.
given "draft v0.2.0" "tag v0.2.0 $here"
: > "$GITHUB_STEP_SUMMARY"
changes "somebody's draft" "$(attach)" "${old[@]}"
same "it is still one" "true" "$(jq '.[0].draft' releases.json)"
same "and says what to do about the image" 1 "$(grep -c "Re-run job\*\*" "$GITHUB_STEP_SUMMARY")"
expect "it is not public" $'release=1\npublic=false' release-id v0.2.0
jq '.[0].draft = false' releases.json > new.json
mv new.json releases.json
expect "until somebody publishes it" $'release=1\npublic=true' release-id v0.2.0
same "and the image waits for that" 1 "$(sed -n '/^  publish-image:/,/^    steps:/p' "$workflow" |
  grep -c "^    if: .* || needs.publish.outputs.public == 'true'$")"
given "draft v0.2.0" "release v0.2.0"
expect "a draft next to the release" $'release=2\npublic=true' release-id v0.2.0
given "draft v0.2.0 $bot 77"
expect "our own should be public by then" "failed" release-id v0.2.0
given "tag v0.2.0 $here"
refuses "the release is gone" "is gone" "${add[@]}"
given "release v0.1.0" "release v0.2.0" "tag v0.2.0 $here"
refuses "it is another one now" "is gone" "${add[@]}"
refuses "no release is known" "is gone" add "" "${add[@]:2}"
given "release v0.2.0" "tag v0.2.0 $elsewhere"
refuses "the tag was moved" "not where it was" "${add[@]}"
given "release v0.2.0"
refuses "the tag is gone" "not where it was" "${add[@]}"
given "release v0.2.0" "tag v0.2.0 $here"
jq '.[0].immutable = true' releases.json > new.json
mv new.json releases.json
refuses "immutable" "release immutability" "${add[@]}"
refuses "immutable, the first files" "release immutability" "${old[@]}"
same "nothing happened to it" "" "$(cat calls)"
for what in releases tags assets content; do
  given "release v0.2.0" "tag v0.2.0 $here"
  "$release" "${old[@]}" > /dev/null 2>&1
  trouble $what
  refuses "no answer about $what" "GitHub did not say" "${add[@]}"
  same "no answer about $what: nothing done" "$(sums linux windows)" "$(published 1)"
done
given
changes "a trial changes nothing for the Mac" "" add --dry-run "" v0.2.0 "$here" "${add[@]:4}"
expect "it explains that" "" failed-mac false v0.0.0-test.g1234567
expect "and in a release" "" failed-mac true v0.2.0

# How long to wait for Apple silicon. Each word is an answer: <status>/<result>.
job="try on Apple silicon"
same "the job has the name that is waited for" "    name: $job" "$(grep -x "    name: $job" "$workflow")"
same "and that is what is waited for" 1 "$(grep -c "wait-for \"$job\" " "$workflow")"
jobs_of() { # <answer>
  local status="${1%%/*}" result="${1#*/}"
  # As GitHub calls a job with a matrix. The steps, and `runner_name`, are only there if it had a machine.
  jq -n --arg name "$job (macos-universal, macos-latest)" --arg status "$status" \
    --arg result "${result%%/*}" --arg machine "${result#*/}" \
    '{jobs: ([{name: "try (windows)", status: "completed", conclusion: "failure", runner_name: "a", steps: []}] +
      if $status == "absent" then [] else
        [{$name, $status, conclusion: (if $result == "" then null else $result end)} +
          if $machine == "none" then {runner_name: "", steps: []}
          else {runner_name: "GitHub Actions 5", steps: [{name: "Set up job", conclusion: "success"},
            {name: "Verify", conclusion: "skipped"}, {name: "Play", conclusion: $machine}]} end]
      end)}'
}
# How the job did in earlier attempts of the run, for the tests that follow.
earlier() { # <answer> <answer>
  jobs_of "$1" > attempt.1
  jobs_of "$2" > attempt.2
}
waits() { # <what> <"tried", "without" or "stop"> <times asked> <minutes> <answer>...
  local what="$1" expected="$2" times="$3" minutes="$4" n=0 answer got
  shift 4
  rm -f jobs.*
  echo 0 > asked
  : > "$GITHUB_STEP_SUMMARY"
  for answer in "$@"; do
    n=$((n + 1))
    case "$answer" in
      no-answer) ;;
      *.json) cp "$answer" jobs.$n ;;
      *) jobs_of "$answer" > jobs.$n ;;
    esac
  done
  got="$(GITHUB_RUN_ATTEMPT=3 "$release" wait-for "$job" "$minutes" 2> /dev/null)" || got=stop
  case "$got" in
    tried=true) got=tried ;;
    tried=false) got=without ;;
  esac
  same "$what" "$expected after $times" "$got after $(cat asked)"
}
succeeded=completed/success/success
failed=completed/failure/failure
no_machine=completed/cancelled/none
earlier absent//none $no_machine
waits "it succeeds" tried 4 9 absent//none queued//none in_progress//success $succeeded
waits "it fails" stop 2 9 in_progress//success $failed
waits "GitHub gives up looking for a machine" without 2 9 queued//none $no_machine
waits "its time was up" stop 2 9 in_progress//success completed/cancelled/cancelled
waits "its time was up between two steps" stop 1 9 completed/cancelled/success
waits "it failed, whatever GitHub makes of it" stop 1 9 completed/success/failure
waits "there is no machine" without 1 0 queued//none
two="$(jobs_of $succeeded | jq -c '.jobs[1]')"
jobs_of $failed | jq --argjson two "$two" '.jobs |= .[:1] + [$two] + .[1:]' > two.json
waits "one of two fails" stop 1 9 two.json
waits "there is no such job" without 1 0 absent//none
waits "it has started just in time" stop 3 0 in_progress//success in_progress//success $failed
waits "GitHub does not answer once" tried 3 9 queued//none no-answer $succeeded
waits "GitHub does not answer" stop 10 0

# "Re-run failed jobs", and this time there is no machine.
for now in $no_machine queued//none; do
  for before in $failed completed/cancelled/cancelled; do
    earlier absent//none "$before"
    waits "$before, then $now" stop 1 0 "$now"
    same "and it says when" 1 "$(grep -c "in attempt 2 of this run" "$GITHUB_STEP_SUMMARY")"
    earlier "$before" $no_machine
    waits "$before, twice $now" stop 1 0 "$now"
    earlier "$before" $succeeded
    waits "$before, but then it succeeded, then $now" without 1 0 "$now"
    earlier $succeeded "$before"
    waits "$before, after it had succeeded, then $now" stop 1 0 "$now"
  done
  earlier $no_machine completed/skipped/none
  waits "never a machine, now $now" without 1 0 "$now"
done
earlier $failed $failed
waits "it failed, and now succeeds" tried 1 9 $succeeded
earlier $no_machine $no_machine
trouble "attempt 1"
waits "GitHub does not answer about an earlier attempt" stop 1 0 $no_machine
trouble ""

# The last word.
says() { # <what> <words> <arguments of `complete`>...
  : > "$GITHUB_STEP_SUMMARY"
  expect "$1" "" complete "${@:3}"
  same "$1: $2" 1 "$(grep -cF -- "$2" "$GITHUB_STEP_SUMMARY")"
  same "$1: is red explained?" "$([[ "${*: -1}" == true ]] && echo 0 || echo 1)" \
    "$(grep -c "shown as failed" "$GITHUB_STEP_SUMMARY")"
}
for tried in true false; do
  says "a trial" "Nothing was published" false "" v0.0.0-test.g1234567 $tried
  says "a release" "is complete" true true v0.2.0 $tried
  says "a draft" "until somebody publishes it" true false v0.2.0 $tried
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
other=${key//a/b}
expect "with two keys" "" lilypad "example.com:5459/$key,$other"
for bad in "" " " example.com example.com:5459 example.com:5459/ "$key" "/$key" "example.com:/$key" \
  "example.com:5459/${key%?}" "example.com:5459/${key}q" "example.com:5459/${key%q}b" \
  "https://example.com:5459/$key" "example.com:5459/$key " "example.com:5459/$key," \
  "example.com:5459/$key, $other" "example.com:5459/$key,$other,$key,$other,$key" ; do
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
