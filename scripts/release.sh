#!/usr/bin/env bash
# The decisions of .github/workflows/release.yml, kept here so that they can be tried anywhere.
#   scripts/release.sh plan tag|branch <name> <commit>
#       Refuse a tag that is not vX.Y.Z[-prerelease]; print `version=`.
#   scripts/release.sh image-tags <tag>
#       Print what to call its container image, as of now: the version, and perhaps `latest`.
#   scripts/release.sh publish [--dry-run] <tag> <file>...
#       Attach the files to the tag's release, or create it if there is none.
#   scripts/release.sh failed <tag>
#       Explain what to do about a release that got no downloads.
#   scripts/release.sh check-public ghcr.io/<owner>/<image> <tag>
#       Say what to click if not everybody can pull the image. Never fails.
#   scripts/release.sh dockerhub <image> <digest> <tag>...
#       Copy the image to $DOCKERHUB_REPOSITORY, signing in with $DOCKERHUB_USERNAME and
#       $DOCKERHUB_TOKEN. Skipped if they are not set.
#   scripts/release.sh dockerhub-check
#       Say which of the three are set, and whether signing in works. Changes nothing there.
# All but the last two need GH_REPO=owner/name, and the first three `gh`. Explanations go to the run's
# summary page, or to stderr.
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
  local type="$1" name="$2" commit="$3" version release
  if [[ "$type" != tag ]]; then
    version="0.0.0-test.g${commit:0:7}"
    say "Trial build $version. Nothing will be published."
    echo "version=$version"
    return
  fi

  version="${name#v}"
  if [[ "$name" != v* ]] || ! "$(dirname "$0")/version.sh" --valid "$version"; then
    say "## \`$name\` is not a version" "" \
      "Release tags look like \`v0.2.0\` or \`v0.2.0-rc.1\`. Nothing was built." \
      "Delete the release (if there is one) and the tag, then try again with another tag."
    exit 1
  fi

  release="$(releases | of_tag "$name")"
  if [[ -n "$release" ]]; then
    say "Building $version. The downloads will be attached to the existing release" \
      "[$name]($(page "$name")), usually within 25 minutes."
  else
    say "Building $version. There is no release for this tag yet; one will be created at" \
      "$(page "$name")."
  fi

  echo "version=$version"
}

# `latest` follows the highest version that is not a prerelease, by name or by checkbox. To be asked
# right before pushing: this may be a late second attempt, or another release may have been quicker.
image-tags() {
  local name="$1" version="${1#v}" all prerelease newest tags
  all="$(releases)"
  tags="$version"
  prerelease="$(of_tag "$name" <<< "$all" | cut -f2)"
  if [[ "$version" != *-* && "$prerelease" != true ]]; then
    newest="$({ awk -F'\t' '$1 == "false" && $2 == "false" {print $5}' <<< "$all"; echo "$name"; } |
      grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1)"
    if [[ "$newest" == "$name" ]]; then
      tags+=" latest"
    else
      say "\`latest\` stays where it is: there is a newer release, $newest." ""
    fi
  fi
  echo "$tags"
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
  plan | image-tags | publish | failed | check-public | dockerhub | dockerhub-check) "$command" "$@" ;;
  *) echo "unknown command: $command" >&2; exit 2 ;;
esac
