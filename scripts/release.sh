#!/usr/bin/env bash
# The decisions of .github/workflows/release.yml, kept here so that they can be tried anywhere.
#   scripts/release.sh plan tag|branch <name> <commit>
#       Refuse a tag that is not vX.Y.Z[-prerelease]; print `version=` and `image_tags=`.
#   scripts/release.sh publish [--dry-run] <tag> <file>...
#       Attach the files to the tag's release, or create it if there is none.
#   scripts/release.sh failed <tag>
#       Explain what to do about a release that got no downloads.
# Needs `gh` and GH_REPO=owner/name. Explanations go to the run's summary page, or to stderr.
set -euo pipefail

say() { printf '%s\n' "$@" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}" >&2; }
page() { echo "${GITHUB_SERVER_URL:-https://github.com}/$GH_REPO/releases/tag/$1"; }

# <draft?> <prerelease?> <immutable?> <author> <tag> <url>, one release per line. Unlike
# `gh release view`, this tells "there is none" from "could not ask". Drafts are only visible to
# tokens that may write.
releases() {
  gh api --paginate "repos/$GH_REPO/releases?per_page=100" --jq \
    '.[] | [.draft, .prerelease, .immutable // false, .author.login, .tag_name, .html_url] | @tsv'
}
# The tag's release out of that list; a published one rather than a draft.
of_tag() { awk -F'\t' -v tag="$1" '$5 == tag' | sort | sed -n 1p; }

plan() {
  local type="$1" name="$2" commit="$3" version all release prerelease newest image_tags
  if [[ "$type" != tag ]]; then
    version="0.0.0-test.g${commit:0:7}"
    say "Trial build $version. Nothing will be published."
    echo "version=$version"
    echo "image_tags="
    return
  fi

  version="${name#v}"
  if [[ "$name" != v* ]] || ! "$(dirname "$0")/version.sh" --valid "$version"; then
    say "## \`$name\` is not a version" "" \
      "Release tags look like \`v0.2.0\` or \`v0.2.0-rc.1\`. Nothing was built." \
      "Delete the release (if there is one) and the tag, then try again with another tag."
    exit 1
  fi

  all="$(releases)"
  release="$(of_tag "$name" <<< "$all")"
  if [[ -n "$release" ]]; then
    say "Building $version. The downloads will be attached to the existing release" \
      "[$name]($(page "$name")), usually within 25 minutes."
  else
    say "Building $version. There is no release for this tag yet; one will be created at" \
      "$(page "$name")."
  fi

  # `latest` follows the highest version that is not a prerelease, by name or by checkbox.
  image_tags="$version"
  prerelease="$(cut -f2 <<< "$release")"
  if [[ "$version" != *-* && "$prerelease" != true ]]; then
    newest="$({ awk -F'\t' '$1 == "false" && $2 == "false" {print $5}' <<< "$all"; echo "$name"; } |
      grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1)"
    if [[ "$newest" == "$name" ]]; then image_tags+=" latest"; fi
  fi
  echo "version=$version"
  echo "image_tags=$image_tags"
}

publish() {
  local run=() dry="" tag release draft immutable author options file
  if [[ "$1" == --dry-run ]]; then dry=1 run=(echo "would run:"); shift; fi
  tag="$1"; shift
  release="$(releases | of_tag "$tag")"

  if [[ -z "$release" ]]; then
    options=(--verify-tag --generate-notes --title "Tumblefire $tag")
    if [[ "$tag" == *-* ]]; then options+=(--prerelease); fi
    "${run[@]}" gh release create "$tag" "${options[@]}" "$@"
  else
    IFS=$'\t' read -r draft _ immutable author _ <<< "$release"
    if [[ "$immutable" == true ]]; then
      say "## Cannot attach anything to [$tag]($(page "$tag"))" "" \
        "The release is immutable. Turn off *release immutability* in the repository settings and" \
        "publish a new version, or push the tag from git and let the workflow create the release."
      exit 1
    fi
    # Title, notes and the prerelease mark stay as they are. Files from an earlier attempt go.
    "${run[@]}" gh release upload "$tag" "$@" --clobber
    if [[ "$draft" == true && "$author" == "github-actions[bot]" ]]; then
      # Left behind by an attempt of ours that was cut off while creating it.
      "${run[@]}" gh release edit "$tag" --draft=false
    elif [[ "$draft" == true ]]; then
      say "The release for $tag is still a draft: publish it when you are ready."
    fi
  fi

  say "${dry:+Dry run. On a tag, this would be: }Attached to [$tag]($(page "$tag")):" ""
  for file in "$@"; do say "- \`$(basename "$file")\`"; done
}

failed() {
  say "## [$1]($(page "$1")) has not received its downloads" "" \
    "A job of this run failed or was cancelled. Press **Re-run jobs > Re-run failed jobs** at the" \
    "top of this page; whatever succeeded is kept. If it needs a change to the code, delete the" \
    "release and its tag, and release again."
}

command="${1:?usage: see the top of release.sh}"
shift
case "$command" in
  plan | publish | failed) "$command" "$@" ;;
  *) echo "unknown command: $command" >&2; exit 2 ;;
esac
