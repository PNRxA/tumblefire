#!/usr/bin/env bash
# The decisions of .github/workflows/release.yml, kept here so that they can be tried anywhere.
#   scripts/release.sh plan <event> <ref> <commit> [<publish?> <version>]
#       What this run is for, from GitHub's names for what started it and the two inputs of "Run
#       workflow". Refuses what cannot become a release, else prints
#         publish=  true, or false for a trial. The rest of the workflow goes by this alone.
#         version=  what to build
#         tag=      v<version>
#       Also shows the notes that a new release would get, and refuses those that cannot be used.
#   scripts/release.sh vacant <tag> <commit> [<begun?>]
#       Fail if the tag or its release exists, unless this same run has made them, at this commit. A
#       tag does not say who made it: one without a release only passes if <begun?> is true, which
#       means that an earlier attempt of this run got as far as making the release.
#   scripts/release.sh image-tags <tag>
#       Print what to call its container image, as of now: the version, and perhaps `latest`.
#   scripts/release.sh publish [--dry-run] [--new] <tag> <commit> <file>...
#       Attach the files to the tag's release, or create it if there is none. With --new: create the
#       tag as well, and have nothing to do with anybody else's release. One of the files is
#       SHA256SUMS.txt, for the others.
#   scripts/release.sh release-id <tag>
#       Print `release=`, by which `add` recognises it, and `public=`: false if it is the draft of a
#       person, who has yet to publish it.
#   scripts/release.sh add [--dry-run] <release> <tag> <commit> <first sums> <file>...
#       Attach more files, some time later, and touch nothing else. Their checksums are added to the
#       SHA256SUMS.txt that is there, or to the first ones, should it have got lost.
#   scripts/release.sh wait-for <job> <minutes>
#       Wait until that job of this run is over, but only for so long until it starts. Prints
#         tried=  true if it succeeded, false if there was no machine for it
#       and fails if it did, or if it had no machine now, but failed when it last had one.
#   scripts/release.sh failed <event> <tag>
#       Explain what to do about a release that got no downloads.
#   scripts/release.sh failed-mac <publish?> <tag>
#       The same if only those for the Mac are missing.
#   scripts/release.sh complete <publish?> <public?> <tag> <tried?>
#       Say that nothing is missing, as a run without a machine for `wait-for` may look failed.
#   scripts/release.sh check-public ghcr.io/<owner>/<image> <tag>
#       Say what to click if not everybody can pull the image. Never fails.
#   scripts/release.sh dockerhub <image> <digest> <tag>...
#       Copy the image to $DOCKERHUB_REPOSITORY, signing in with $DOCKERHUB_USERNAME and
#       $DOCKERHUB_TOKEN. Skipped if they are not set.
#   scripts/release.sh dockerhub-check
#       Say which of the three are set, and whether signing in works. Changes nothing there.
#   scripts/release.sh lilypad <address> [<client library>...]
#       Fail unless this is the whole address of a Lilypad server, and the libraries have it inside.
# All but those for Docker Hub need GH_REPO=owner/name, most of them `gh`, and what has to know its own
# run also GITHUB_RUN_ID. `plan` and `publish` take the notes that were typed in from INPUT_NOTES, and
# those of a file from release-notes/ in the current directory. Explanations go to the run's summary
# page, or to stderr.
set -euo pipefail

say() { printf '%s\n' "$@" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}" >&2; }
page() { echo "${GITHUB_SERVER_URL:-https://github.com}/$GH_REPO/releases/tag/$1"; }

# To stderr, as the output of `plan` is for the workflow.
refuse() { # <title> <explanation>...
  say "## $1" "" "${@:2}"
  echo "::error title=$1::See the summary of the run" >&2
  exit 1
}
unanswered() {
  refuse "GitHub did not say $1" \
    "So this job has changed nothing. Try again: **Re-run jobs > Re-run failed jobs**."
}

# <draft?> <prerelease?> <immutable?> <author> <tag> <id> <run>, one release per line. The last is the
# run of this workflow that made it, if it was started by hand; see `made_by`. Unlike
# `gh release view`, this tells "there is none" from "could not ask". Drafts are only visible to
# tokens that may write.
releases() {
  gh api --paginate "repos/$GH_REPO/releases?per_page=100" --jq \
    '.[] | [.draft, .prerelease, .immutable // false, .author.login // "-", .tag_name, .id,
      ((.body // "" | capture("<!-- made by run (?<run>[0-9]+) -->").run) // "-")] | @tsv'
}
made_by() { echo "<!-- made by run $1 -->"; } # in the notes, where nobody sees it
# The tag's release out of that list; a published one rather than a draft.
of_tag() { awk -F'\t' -v tag="$1" '$5 == tag' | sort | sed -n 1p; }
# The highest version that is not a prerelease, out of that list and <tag>.
highest() {
  { awk -F'\t' '$1 == "false" && $2 == "false" {print $5}'; echo "$1"; } |
    grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1
}
# <ref> <object>, one line per tag that begins like this one. No such tag is an empty list, not an
# error.
tags_like() {
  gh api --paginate "repos/$GH_REPO/git/matching-refs/tags/$1" --jq '.[] | [.ref, .object.sha] | @tsv'
}

# Where the notes for a release of <version> come from: `input`, `file`, or `generated` by GitHub alone.
notes_from() { # <version>
  if [[ "${INPUT_NOTES:-}" =~ [^[:space:]] ]]; then
    echo input
  elif grep -qs '[^[:space:]]' "release-notes/$1.md"; then
    echo file
  else
    echo generated
  fi
}
# Those that are ours, or nothing. They are only ever data, and always the same for the same run.
notes() { # <version>
  case "$(notes_from "$1")" in
    input) printf '%s\n' "$INPUT_NOTES" ;;
    file) cat "release-notes/$1.md" ;;
  esac | tr -d '\r' | sed "s/{version}/$1/g"
}
# Says what is wrong with them, if anything.
objection() { # <notes>
  local length
  length="$(jq -Rs length <<< "$1")"
  if [[ "$length" -gt 120000 ]]; then
    echo "They have $length characters. GitHub takes 125,000, and 5,000 are kept for what it adds itself."
  elif LC_ALL=C grep -Eq '<!-- *made by run|^\*\*Full Changelog\*\*' <<< "$1"; then
    # The first would confuse `releases`, the second be there twice.
    echo "They have a line \`<!-- made by run ... -->\` or \`**Full Changelog**\`. Leave out both, as they" \
      "are added to every release."
  fi
}
show-notes() { # <version> <publish?>
  local text wrong from
  text="$(notes "$1")"
  wrong="$(objection "$text")"
  case "$(notes_from "$1")" in
    input) from="what was typed in" ;;
    file) from="\`release-notes/$1.md\`" ;;
    generated)
      say "" "Notes for a new release: only GitHub's own list of changes. None were typed in, and there is" \
        "nothing in \`release-notes/$1.md\`."
      return
      ;;
  esac
  if [[ -n "$wrong" && "$2" == true ]]; then
    refuse "The notes cannot be used" "This is about $from. $wrong" "" \
      "Nothing was built. Correct them and start again; after pushing a tag, delete that first."
  fi
  say "" "Notes for a new release: $from, followed by GitHub's own list of changes."
  if [[ -n "$wrong" ]]; then say "" "**A release would be refused because of them.** $wrong"; return; fi
  # Not to the log, where GitHub takes some lines for commands. Last, as they may leave something open.
  printf '%s\n' "" "---" "" "$text" >> "${GITHUB_STEP_SUMMARY:-/dev/null}"
}

plan() {
  local event="$1" ref="$2" commit="$3" asked="${4:-}" typed="${5:-}" name version release
  if [[ "$event" == workflow_dispatch && "$asked" == true ]]; then
    plan-new "$ref" "$commit" "$typed"
    return
  fi
  if [[ "$event" == workflow_dispatch || "$ref" != refs/tags/* ]]; then
    version="0.0.0-test.g${commit:0:7}"
    say "Trial build $version. Nothing will be published."
    if [[ -n "$typed" ]]; then
      say "" "A version was typed in, but **publish** was not ticked. To release it, start again with both."
    fi
    if "$(dirname "$0")/version.sh" --valid "${typed#v}"; then
      show-notes "${typed#v}" false
    else
      show-notes "$version" false
    fi
    printf '%s\n' publish=false "version=$version" "tag=v$version"
    return
  fi

  name="${ref#refs/tags/}" version="${name#v}"
  if [[ "$name" != v* ]] || ! "$(dirname "$0")/version.sh" --valid "$version"; then
    say "## \`$name\` is not a version" "" \
      "Release tags look like \`v0.2.0\` or \`v0.2.0-rc.1\`. Nothing was built." \
      "Delete the release (if there is one) and the tag, then try again with another tag."
    exit 1
  fi

  release="$(releases | of_tag "$name")"
  if [[ -n "$release" ]]; then
    say "Building $version. The downloads will be attached to the existing release" \
      "[$name]($(page "$name")), usually within 25 minutes. It keeps its title and notes."
  else
    say "Building $version. There is no release for this tag yet; one will be created at" \
      "$(page "$name")."
    show-notes "$version" true
  fi
  printf '%s\n' publish=true "version=$version" "tag=$name"
}

# "Run workflow" with **publish** ticked: tag and release are made at the end.
plan-new() {
  local ref="$1" commit="$2" typed="$3" version
  if [[ "$ref" != refs/heads/main ]]; then
    refuse "Releases are made from main" \
      "This was started on \`${ref#refs/*/}\`. Nothing was built. Start again, and leave" \
      "**Use workflow from** at \`main\`."
  fi
  version="${typed#v}"
  if [[ -z "$version" ]]; then
    refuse "Which version?" \
      "**publish** was ticked, but no version was typed in. Nothing was built. Start again, with a" \
      "version like \`0.2.0\`."
  fi
  if ! "$(dirname "$0")/version.sh" --valid "$version"; then
    refuse "That is not a version" \
      "\`${typed//[^A-Za-z0-9.+_ -]/?}\` does not look like \`0.2.0\` or \`0.2.0-rc.1\`. Nothing was" \
      "built. Start again with another."
  fi
  vacant "v$version" "$commit"
  say "Building $version from \`main\` at ${commit:0:7}. If everything succeeds, it will be released as" \
    "[v$version]($(page "v$version")), usually within 25 minutes."
  show-notes "$version" true
  printf '%s\n' publish=true "version=$version" "tag=v$version"
}

vacant() {
  local tag="$1" commit="$2" begun="${3:-}" all refs author run at
  # Neither is asked for by name, as "not found" could also mean that something is wrong.
  all="$(releases)" || unanswered "which releases there are"
  refs="$(tags_like "$tag")" || unanswered "which tags there are"

  while IFS=$'\t' read -r _ _ _ author _ _ run; do
    if [[ -z "$author" ]]; then continue; fi
    if [[ "$author" != "github-actions[bot]" || "$run" != "${GITHUB_RUN_ID:-}" ]]; then
      refuse "There is a release $tag already" \
        "Nothing was published. Choose a higher version. Or, if [$tag]($(page "$tag")) or a" \
        "[draft](${GITHUB_SERVER_URL:-https://github.com}/$GH_REPO/releases) of it is not wanted," \
        "delete it and its tag, and press **Re-run jobs > Re-run failed jobs**."
    fi
    begun=true
  done < <(awk -F'\t' -v tag="$tag" '$5 == tag' <<< "$all")

  at="$(awk -F'\t' -v ref="refs/tags/$tag" '$1 == ref {print $2}' <<< "$refs")"
  if [[ -n "$at" && ("$at" != "$commit" || "$begun" != true) ]]; then
    refuse "There is a tag $tag already" \
      "Nothing was published. Choose a higher version. Or, if the tag is not wanted, delete it" \
      "(\`git push origin :refs/tags/$tag\`) and press **Re-run jobs > Re-run failed jobs**."
  fi
}

# `latest` follows the highest version that is not a prerelease, by name or by checkbox. To be asked
# right before pushing: this may be a late second attempt, or another release may have been quicker.
image-tags() {
  local name="$1" version="${1#v}" all prerelease highest tags
  all="$(releases)"
  tags="$version"
  prerelease="$(of_tag "$name" <<< "$all" | cut -f2)"
  if [[ "$version" != *-* && "$prerelease" != true ]]; then
    highest="$(highest "$name" <<< "$all")"
    if [[ "$highest" == "$name" ]]; then
      tags+=" latest"
    else
      say "\`latest\` stays where it is: there is a newer release, $highest." ""
    fi
  fi
  echo "$tags"
}

# Another run may have been started for the same tag, after it was deleted and made anew.
still_here() { # <tag> <commit>
  local refs at
  refs="$(tags_like "$1")" || unanswered "which tags there are"
  at="$(awk -F'\t' -v ref="refs/tags/$1" '$1 == ref {print $2}' <<< "$refs")"
  if [[ -n "$at" && "$at" != "$2" ]]; then
    # An annotated tag is an object of its own, which has the commit.
    at="$(gh api "repos/$GH_REPO/commits/tags/$1" --jq .sha)" || unanswered "where the tag $1 is"
  fi
  if [[ "$at" != "$2" ]]; then
    refuse "The tag $1 is not where it was" \
      "It has been deleted or moved since this run started, so what was built here does not belong to" \
      "it. Nothing was added."
  fi
}

refuse-immutable() { # <tag>
  refuse "Cannot attach anything to $1" \
    "[The release]($(page "$1")) is immutable, so GitHub does not take any more files for it. The files" \
    "are at the bottom of this run's page, for signed-in users. For the next version, turn off" \
    "*release immutability* in the repository settings."
}

# Replaces what is there of these names, and nothing else.
attach() { # <dry?> <release> <tag> <first sums, or nothing> <file>...
  local run=() release="$2" tag="$3" first="$4" file sums="" files=() work assets id
  if [[ -n "$1" ]]; then run=(echo "would run:"); fi
  for file in "${@:5}"; do
    if [[ "${file##*/}" == SHA256SUMS.txt ]]; then sums="$file"; else files+=("$file"); fi
  done
  work="$(mktemp -d)"
  : > "$work/old"
  if [[ -n "$first" ]]; then cp "$first" "$work/old"; fi
  if [[ -n "$release" ]]; then
    assets="$(gh api --paginate "repos/$GH_REPO/releases/$release/assets?per_page=100" --jq \
      '.[] | select(.state == "uploaded") | [.name, .id] | @tsv')" || unanswered "which files $tag has"
    id="$(awk -F'\t' '$1 == "SHA256SUMS.txt" {print $2}' <<< "$assets")"
    if [[ -n "$id" ]]; then
      gh api -H "Accept: application/octet-stream" "repos/$GH_REPO/releases/assets/$id" \
        > "$work/old" || unanswered "what is in SHA256SUMS.txt"
      cp "$work/old" "$work/published"
    fi
  fi
  awk 'NR == FNR {new[$2]; print; next} !($2 in new)' "$sums" "$work/old" |
    LC_ALL=C sort -k 2 > "$work/SHA256SUMS.txt"
  # First, so that no file is ever there without its line. GitHub cannot overwrite: `gh` deletes the
  # old one right before it uploads the new one.
  if ! cmp -s "$work/SHA256SUMS.txt" "$work/published"; then
    "${run[@]}" gh release upload "$tag" "$work/SHA256SUMS.txt" --clobber
  fi
  "${run[@]}" gh release upload "$tag" "${files[@]}" --clobber
  say "SHA256SUMS.txt:" "" '```' "$(cat "$work/SHA256SUMS.txt")" '```' ""
  rm -r "$work"
}

report() { # <dry?> <tag> <file>...
  local file
  if [[ -n "$1" ]]; then
    say "Trial: nothing was published. A release would now get these files:" ""
  else
    say "Attached to [$2]($(page "$2")):" ""
  fi
  for file in "${@:3}"; do say "- \`$(basename "$file")\`"; done
}

publish() {
  local run=() dry="" new="" tag commit all ids id release draft immutable author options body="" text
  if [[ "$1" == --dry-run ]]; then dry=1 run=(echo "would run:"); shift; fi
  if [[ "$1" == --new ]]; then new=1; shift; fi
  tag="$1" commit="$2"; shift 2

  if [[ -n "$new" ]]; then
    # The workflow has just asked the same, and said whether a tag may be ours.
    vacant "$tag" "$commit" true
    all="$(releases)"
    # Left behind by an attempt of this run that was cut off, with some of the files.
    mapfile -t ids < <(awk -F'\t' -v tag="$tag" '$5 == tag && $1 == "true" {print $6}' <<< "$all")
    for id in "${ids[@]}"; do
      "${run[@]}" gh api --method DELETE "repos/$GH_REPO/releases/$id"
      all="$(awk -F'\t' -v id="$id" '$6 != id' <<< "$all")"
    done
    options=(--target "$commit")
    body="$(made_by "$GITHUB_RUN_ID")" # First, as `releases` takes the first one.
  else
    if [[ -z "$dry" ]]; then still_here "$tag" "$commit"; fi
    all="$(releases)"
    options=(--verify-tag)
  fi
  release="$(of_tag "$tag" <<< "$all")"

  if [[ -z "$release" ]]; then
    text="$(notes "${tag#v}")"
    if [[ -n "$text" ]]; then body+="${body:+$'\n\n'}$text"; fi
    # From stdin, as they may be too long for an argument. GitHub puts its own after them.
    if [[ -n "$body" ]]; then options+=(--notes-file -); fi
    options+=(--generate-notes --title "Tumblefire $tag")
    if [[ "$tag" == *-* ]]; then
      options+=(--prerelease)
    elif [[ "$(highest "$tag" <<< "$all")" != "$tag" ]]; then
      options+=(--latest=false)
    fi
    # It stays a draft until all files are there.
    "${run[@]}" gh release create "$tag" "${options[@]}" "$@" <<< "$body"
  else
    IFS=$'\t' read -r draft _ immutable author _ id _ <<< "$release"
    if [[ "$immutable" == true ]]; then refuse-immutable "$tag"; fi
    # Title, notes and the prerelease mark stay as they are. Files from an earlier attempt go.
    attach "$dry" "$id" "$tag" "" "$@"
    if [[ "$draft" == true && "$author" == "github-actions[bot]" ]]; then
      # Left behind by an attempt of ours that was cut off while creating it.
      "${run[@]}" gh release edit "$tag" --draft=false
    elif [[ "$draft" == true ]]; then
      say "The release for $tag is still a draft: publish it when you are ready. The container image" \
        "is not published before that. Afterwards, open the job \`publish\` of this run and press" \
        "**Re-run job**, or it never will be." ""
    fi
  fi
  report "$dry" "$tag" "$@"
  say "" "The downloads for the Mac follow when they are ready."
}

release-id() {
  local tag="$1" all draft author release public
  for _ in 1 2 3 4 5; do
    all="$(releases)" || unanswered "which releases there are"
    IFS=$'\t' read -r draft _ _ author _ release _ <<< "$(of_tag "$tag" <<< "$all")"
    if [[ -n "${release:-}" && "$draft $author" != "true github-actions[bot]" ]]; then
      public=true
      if [[ "$draft" == true ]]; then public=false; fi
      printf '%s\n' "release=$release" "public=$public"
      return
    fi
    sleep "${PAUSE:-10}" # It was made, or published, a moment ago.
  done
  refuse "There is no release $tag" "Although there should be one by now."
}

add() {
  local dry="" release tag commit first all found immutable
  if [[ "$1" == --dry-run ]]; then dry=1; shift; fi
  release="$1" tag="$2" commit="$3" first="$4"; shift 4
  if [[ -z "$dry" ]]; then
    all="$(releases)" || unanswered "which releases there are"
    # Not by its notes or its author, as somebody may have edited it since.
    IFS=$'\t' read -r _ _ immutable _ _ found _ <<< "$(of_tag "$tag" <<< "$all")"
    if [[ -z "$release" || "${found:-}" != "$release" ]]; then
      refuse "The release $tag of this run is gone" \
        "It has been deleted, or replaced by another. Nothing was added."
    fi
    still_here "$tag" "$commit"
    if [[ "$immutable" == true ]]; then refuse-immutable "$tag"; fi
  fi
  attach "$dry" "$release" "$tag" "$first" "$@"
  report "$dry" "$tag" "$@"
}

# How a job of this run is doing, in that attempt of it: `waiting`, `running`, `good`, `bad`, or `none`
# if there was no machine for it. GitHub says "cancelled" for that, but also if a job took too long,
# and then it did have a machine. The steps are asked as well, as `continue-on-error` is not meant to
# hide anything from this.
state_of() { # <job> <attempt>
  local jobs
  # shellcheck disable=SC2016 # $steps is for jq.
  jobs="$(gh api --paginate \
    "repos/$GH_REPO/actions/runs/$GITHUB_RUN_ID/attempts/$2/jobs?per_page=100" --jq \
    '.jobs[] | (.steps // []) as $steps | [.name,
      if .status != "completed" then (if .status == "in_progress" then "running" else "waiting" end)
      elif .conclusion == "success" and all($steps[]; .conclusion == "success" or .conclusion == "skipped")
        then "good"
      elif (.conclusion == "cancelled" or .conclusion == "skipped") and (.runner_name // "") == ""
        and $steps == [] then "none"
      else "bad" end] | @tsv')" || return
  # GitHub adds the values of a matrix: `name (linux, ubuntu-latest)`. Of several, the worst counts.
  awk -F'\t' -v name="$1" '
    BEGIN {split("bad running waiting none good", order, " ")}
    $1 == name || index($1, name " (") == 1 {seen[$2]}
    END {for (i = 1; i <= 5; i++) if (order[i] in seen) {print order[i]; exit}}' <<< "$jobs"
}

# `needs` would wait for a day if there is no machine for the job.
wait-for() {
  local name="$1" minutes="$2" began=$SECONDS state silent=0 attempt
  while true; do
    if state="$(state_of "$name" "$GITHUB_RUN_ATTEMPT")"; then
      silent=0
      echo "$name: ${state:-not there yet}" >&2
      case "$state" in
        good) echo "tried=true"; return ;;
        bad) refuse-failed "$name" "" ;;
        none) break ;;
        running) ;;
        *)
          if [[ $((SECONDS - began)) -ge $((minutes * 60)) ]]; then
            if [[ -z "$state" ]]; then
              echo "::warning::There is no job \"$name\" in this run. Is that still its name?" >&2
            fi
            break
          fi
          ;;
      esac
    else
      silent=$((silent + 1))
      if [[ $silent -ge 10 ]]; then unanswered "how \"$name\" is doing"; fi
    fi
    sleep "${PAUSE:-30}"
  done

  # What counts then is the last time that it had one.
  for ((attempt = GITHUB_RUN_ATTEMPT - 1; attempt > 0; attempt--)); do
    silent=0
    until state="$(state_of "$name" "$attempt")"; do
      silent=$((silent + 1))
      if [[ $silent -ge 10 ]]; then unanswered "how \"$name\" did in attempt $attempt"; fi
      sleep "${PAUSE:-30}"
    done
    echo "$name, attempt $attempt: ${state:-not there}" >&2
    case "$state" in
      good) break ;;
      bad) refuse-failed "$name" "$attempt" ;;
    esac
  done
  say "GitHub had no machine for \"$name\", so it goes without."
  echo "tried=false"
}
refuse-failed() { # <job> <attempt, if it was an earlier one>
  local when=""
  if [[ -n "$2" ]]; then when=" in attempt $2 of this run, and GitHub has had no machine for it since"; fi
  refuse "\"$1\" has failed" \
    "It failed or was cut off$when. Its log says why. So the downloads for the Mac are not published." "" \
    "If that was bad luck, press **Re-run jobs > Re-run failed jobs**. Should that leave out this job, use" \
    "*Re-run all jobs*."
}

failed() {
  local event="$1" tag="$2"
  if [[ "$event" == workflow_dispatch ]]; then
    say "## $tag has not been released" "" \
      "A job of this run failed or was cancelled. If that was bad luck, press **Re-run jobs > Re-run" \
      "failed jobs** at the top of this page; whatever succeeded is kept. If it needs a change to the" \
      "code, start a new run once that is on \`main\`. The version is still free, unless" \
      "[the release]($(page "$tag")) or its tag exists after all; delete them in that case."
  else
    say "## [$tag]($(page "$tag")) has not received its downloads" "" \
      "A job of this run failed or was cancelled. Press **Re-run jobs > Re-run failed jobs** at the" \
      "top of this page; whatever succeeded is kept. If it needs a change to the code, delete the" \
      "release and its tag, and release again."
  fi
}

failed-mac() {
  if [[ "$1" != true ]]; then
    say "## The downloads for the Mac are missing" "" \
      "This is a trial, so nothing is lost. A release would now be there for everything but the Mac."
    return
  fi
  say "## [$2]($(page "$2")) has no downloads for the Mac yet" "" \
    "Everything else is released, and stays as it is. A job for the Mac has failed, was cancelled, or" \
    "GitHub had no machine for it." "" \
    "Press **Re-run jobs > Re-run failed jobs** at the top of this page. That only repeats the Mac, and" \
    "adds it to the release. Unless this page gives another reason: some do not go away by trying again." \
    "If it needs a change to the code, release a new version."
}

complete() {
  local publish="$1" public="$2" tag="$3" tried="$4"
  if [[ "$publish" != true ]]; then
    say "## All is well" "" "The trial is complete, with the Mac. Nothing was published."
  elif [[ "$public" != true ]]; then
    say "## All downloads are there" "" \
      "Those for the Mac too. They wait in the draft of $tag, until somebody publishes it."
  else
    say "## All is well" "" "[$tag]($(page "$tag")) is complete, with the downloads for the Mac."
  fi
  if [[ "$tried" != true ]]; then
    say "" "The Mac's were only tried on an Intel processor, as GitHub had no machine with Apple silicon." \
      "**If this run is shown as failed or cancelled, that is only why.** There is nothing to repeat."
  fi
}

# Without its key the address would still be one, just not of a server that players can reach.
lilypad() {
  local address="$1" library source whole
  source="$(dirname "$0")/../crates/client/src"
  shift
  whole='^([A-Za-z0-9._-]+|\[[0-9A-Fa-f:.]+\])(:[1-9][0-9]{0,4})?/[A-Za-z2-7]{51}[AaQq](,[A-Za-z2-7]{51}[AaQq]){0,3}$'
  if [[ ! "$address" =~ $whole ]]; then
    refuse "The address of the Lilypad server is missing or incomplete" \
      "Nothing was published, as online play would not work. LILYPAD_SERVER must be" \
      "\`<host>:<port>/<key>\`, with a key of 52 letters and digits, or up to four with commas" \
      "in between. Correct or delete the" \
      "[variable](${GITHUB_SERVER_URL:-https://github.com}/$GH_REPO/settings/variables/actions), then" \
      "start a new run. Without the variable, the address in \`release.yml\` counts."
  fi
  if [[ $# -eq 0 ]]; then return; fi
  if ! grep -rqF 'option_env!("LILYPAD_SERVER")' "$source"; then
    echo "::warning title=No online play::This version of the game does not use LILYPAD_SERVER"
    return
  fi
  for library in "$@"; do
    if ! grep -qaF -- "$address" "$library"; then
      refuse "The game was built without the address of the Lilypad server" \
        "It is not in \`$library\`. Nothing was published, as online play would not work."
    fi
  done
}

# The HTTP status of a request; 000 if there was no answer.
status() { curl -s -o /dev/null -w '%{http_code}' --max-time 20 --retry 2 "$@" || true; }

check-public() {
  local image="$1" tag="$2" name package auth token code
  name="${image#ghcr.io/}" package="${image##*/}"
  auth="https://ghcr.io/token?scope=repository:$name:pull"
  # The registry gives anybody a token for a public image, and refuses it for a private one.
  code="$(status "$auth")"
  if [[ "$code" == 200 ]]; then
    token="$(curl -s --max-time 20 "$auth" | jq -r '.token // empty' || true)"
    code="$(status -I -H "Authorization: Bearer $token" \
      -H "Accept: application/vnd.oci.image.index.v1+json" \
      -H "Accept: application/vnd.oci.image.manifest.v1+json" \
      -H "Accept: application/vnd.docker.distribution.manifest.list.v2+json" \
      -H "Accept: application/vnd.docker.distribution.manifest.v2+json" \
      "https://ghcr.io/v2/$name/manifests/$tag")"
  fi
  case "$code" in
    200) say "" "Everybody can pull \`$image:$tag\`." ;;
    401 | 403 | 404)
      say "" "## To do once: make \`$image\` public" "" \
        "GitHub creates container packages as private, and only its website can change that." "" \
        "1. Open the [package's settings](https://github.com/users/${GH_REPO%%/*}/packages/container/$package/settings)" \
        "   and press **Change visibility** at the bottom." \
        "2. Choose **Public**, type \`$package\`, and confirm." "" \
        "It stays public for all later versions."
      echo "::warning title=The container package is private::Nobody else can pull $image; see the summary"
      ;;
    *) say "" "Could not find out whether \`$image\` is public (HTTP $code)." ;;
  esac
}

hub="https://hub.docker.com/v2"
# What strangers get to see of a repository: 200 if it is public, 404 if it is private or missing.
hub_status() { status "$hub/namespaces/${1%/*}/repositories/${1#*/}"; }
# A header for Docker Hub's API, or nothing. For pipes only, as arguments are visible to other
# processes.
hub_auth() {
  jq -n '{identifier: env.DOCKERHUB_USERNAME, secret: env.DOCKERHUB_TOKEN}' |
    curl -s --max-time 20 -H "Content-Type: application/json" --data @- "$hub/auth/token" |
    jq -r '.access_token // empty | "Authorization: Bearer \(.)"' 2> /dev/null || true
}
hub_login() {
  printf '%s' "$DOCKERHUB_TOKEN" |
    docker login docker.io --username "$DOCKERHUB_USERNAME" --password-stdin
}
hub_private() {
  say "" "## To do once: make the Docker Hub repository public" "" \
    "Open it from your [list of repositories](https://hub.docker.com/repositories), then" \
    "**Settings > Visibility settings > Make public**. It stays public for all later versions."
  echo "::warning title=The Docker Hub repository is private::Nobody else can pull it; see the summary"
}
# Fails if something is missing.
hub_configured() {
  local name missing=()
  for name in DOCKERHUB_USERNAME DOCKERHUB_TOKEN DOCKERHUB_REPOSITORY; do
    if [[ -z "${!name:-}" ]]; then missing+=("$name"); fi
  done
  if [[ ${#missing[@]} -eq 0 ]]; then return 0; fi
  say "Docker Hub not configured — skipped. Not set: ${missing[*]}"
  # Some but not all: somebody meant to.
  if [[ ${#missing[@]} -lt 3 ]]; then
    echo "::warning title=Docker Hub is only partly configured::Not set: ${missing[*]}"
  fi
  return 1
}
hub_valid() { [[ "$1" =~ ^[a-z0-9]+/[a-z0-9]+([._-]+[a-z0-9]+)*$ ]]; }

dockerhub-check() {
  local name kind value repo="${DOCKERHUB_REPOSITORY:-}" code
  say "## Docker Hub: is it set up?" "" "| Setting | Present |" "|---|---|"
  for name in DOCKERHUB_USERNAME DOCKERHUB_TOKEN DOCKERHUB_REPOSITORY; do
    kind=secret value=""
    if [[ "$name" == DOCKERHUB_REPOSITORY ]]; then kind=variable value="${repo:+, \`$repo\`}"; fi
    if [[ -n "${!name:-}" ]]; then value="yes$value"; else value=no; fi
    say "| $kind \`$name\` | $value |"
  done
  say ""
  if ! hub_configured; then return; fi

  if ! hub_valid "$repo"; then
    say "Check failed: DOCKERHUB_REPOSITORY must look like someuser/tumblefire-server."
    exit 1
  fi
  if ! hub_login; then
    say "Check failed: Docker Hub refused DOCKERHUB_USERNAME and DOCKERHUB_TOKEN."
    exit 1
  fi
  docker logout docker.io
  say "- Signing in works. (Whether the token may write only shows on a release.)"
  code="$(hub_status "$repo")"
  if [[ "$code" == 404 ]]; then
    code="$(status -H @<(hub_auth) "$hub/namespaces/${repo%/*}/repositories/${repo#*/}")"
    case "$code" in
      200) hub_private ;;
      404) say "- The repository does not exist yet. The first release will try to create it." ;;
      *) say "- The repository is not public, or does not exist (HTTP $code)." ;;
    esac
  elif [[ "$code" == 200 ]]; then
    say "- The repository exists and is public."
  else
    say "- Could not look up the repository (HTTP $code)."
  fi
  say "" "Trial build: nothing was pushed."
}

# The first push would create the repository as well, but with the account's default privacy. Only
# an attempt, which the token may not be allowed; the push decides whether anything is wrong.
hub_create() {
  local repo="$1" code
  if [[ "$(hub_status "$repo")" != 404 ]]; then return; fi
  code="$(jq -n --arg namespace "${repo%/*}" --arg name "${repo#*/}" \
    '{$namespace, $name, registry: "docker.io", is_private: false,
      description: "Tumblefire dedicated server"}' |
    status -H @<(hub_auth) -H "Content-Type: application/json" --data @- \
      "$hub/namespaces/${repo%/*}/repositories")"
  if [[ "$code" == 201 ]]; then say "Created the public repository \`$repo\` on Docker Hub."; fi
}

hub_failed() {
  say "## Docker Hub: $1" "" \
    "The release and the image on ghcr.io are complete and not affected. When the cause is fixed," \
    "press **Re-run jobs > Re-run failed jobs**; only this step runs again."
  echo "::error title=Docker Hub::$1; see the summary"
  exit 1
}

dockerhub() {
  local image="$1" digest="$2" repo="${DOCKERHUB_REPOSITORY:-}" tag latest options=() pushed=()
  shift 2
  if ! hub_configured; then return; fi
  hub_valid "$repo" || hub_failed "DOCKERHUB_REPOSITORY must look like someuser/tumblefire-server"

  for tag in "$@"; do
    # This may be a late second attempt, with a newer release out by now.
    if [[ "$tag" == latest ]]; then
      latest="$(docker buildx imagetools inspect "$image:latest" --format '{{.Manifest.Digest}}')" ||
        hub_failed "could not look up $image:latest"
      if [[ "$latest" != "$digest" ]]; then
        say "\`latest\` stays where it is, as on ghcr.io: there is a newer release."
        continue
      fi
    fi
    options+=(--tag "docker.io/$repo:$tag")
    pushed+=("- \`docker.io/$repo:$tag\`")
  done

  hub_login || hub_failed "signing in failed. Check DOCKERHUB_USERNAME and DOCKERHUB_TOKEN"
  hub_create "$repo"
  # From registry to registry, byte for byte: the digest stays the same.
  docker buildx imagetools create --prefer-index=false "${options[@]}" "$image@$digest" ||
    hub_failed "pushing failed. Does the repository exist, and may the token write to it?"

  say "${pushed[@]}" "" "Digest: \`$digest\`"
  case "$(hub_status "$repo")" in
    200) say "" "Everybody can pull it from Docker Hub." ;;
    401 | 403 | 404) hub_private ;;
    *) say "" "Could not find out whether the Docker Hub repository is public." ;;
  esac
}

command="${1:?usage: see the top of release.sh}"
shift
case "$command" in
  plan | vacant | image-tags | publish | release-id | add | wait-for | failed | failed-mac | \
    complete | check-public | dockerhub | dockerhub-check | lilypad)
    "$command" "$@"
    ;;
  *) echo "unknown command: $command" >&2; exit 2 ;;
esac
