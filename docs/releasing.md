# Builds and releases

## Making a release

1. On GitHub: [**Releases**](https://github.com/PNRxA/tumblefire/releases) > **Draft a new
   release**.
2. **Choose a tag**: type a new one, such as `v0.2.0`, and pick **Create new tag**. Leave the target
   at `main`.
3. Write a title and notes, or press **Generate release notes**.
4. **Publish release**. A draft does nothing until then.
5. Wait 20 to 25 minutes. The downloads appear on the release by themselves; watch the
   [Release workflow](https://github.com/PNRxA/tumblefire/actions/workflows/release.yml) meanwhile.
   The run's summary links to the release.

The release then has the game for Linux, Windows and macOS, the server for the same three, and
`SHA256SUMS.txt`. The server's container image goes to `ghcr.io/pnrxa/tumblefire-server`, as `0.2.0`
and `latest`, and to Docker Hub under the same tags once that is [set up](#docker-hub).

- **The tag is the version.** Nothing in the repository has to change first. It must look like
  `v0.2.0` or `v0.2.0-rc.1`; anything else is refused, and the run says so.
- **Prereleases**: tick *Set as a pre-release*, and preferably use a tag like `v0.2.0-rc.1`. Either
  one keeps `latest` of the container image where it is.
- **Protocol**: if it changed since the last release, `PROTOCOL_VERSION` must have changed too, or
  old clients will talk nonsense to new servers.
- **Once, after the first release**: [make the container package public](#public-images).
- Leave *release immutability* off in the repository settings. It forbids adding downloads to a
  published release.

### From git instead

```sh
git tag v0.2.0 && git push origin v0.2.0
```

This builds the same, and creates the release at the end, with generated notes. Tags with a `-`
become prereleases.

### If no downloads appear

Open the failed run and press **Re-run jobs > Re-run failed jobs**. Whatever succeeded is kept, and
files that were already attached are replaced. If there is a newer release by now, `latest` stays
with that one. This is also the cure if GitHub ran out of macOS machines, which happens. After more
than a week, use *Re-run all jobs*, as the intermediate files are gone.

If the code needs fixing, delete the release **and** its tag, and release again.

If there is no run at all (say, a release made for a tag that existed before), start one:
[Release workflow](https://github.com/PNRxA/tumblefire/actions/workflows/release.yml) > **Run
workflow**, and select the *tag* instead of `main`.

## Docker Hub

Releases also put the server's image on [Docker Hub](https://hub.docker.com) once these three exist.
Until then that step is skipped.

1. On Docker Hub: **My Hub > Repositories > Create repository**, named `tumblefire-server`, with the
   visibility **Public**. (If you leave this out, the first release tries to create it, and it gets
   the account's default privacy if the token may not choose.)
2. On Docker Hub: **Account settings > Personal access tokens > Generate new token**, with the
   permission **Read & Write**. Not the account's password. If the token expires, the step fails
   from then on, until there is a new one.
3. On GitHub, in this repository: **Settings > Secrets and variables > Actions**.

| Tab | Name | Value |
|---|---|---|
| Secrets | `DOCKERHUB_USERNAME` | the Docker Hub account that the token belongs to |
| Secrets | `DOCKERHUB_TOKEN` | the access token |
| **Variables** | `DOCKERHUB_REPOSITORY` | account and repository, in lower case: `someuser/tumblefire-server` |

To check them without releasing anything, start a trial: push to `release-test`, or use **Run
workflow** on a branch. The run's summary says which of the three are there, whether signing in
works, and whether the repository is public. It writes nothing to Docker Hub, so whether the token
may write only shows on a release.

On a release, the job `publish-dockerhub` comes last. It copies the image from ghcr.io, so both have
the same digest, and moves `latest` only if it moved there. If it fails, the release and ghcr.io
already have everything: fix the cause, then **Re-run failed jobs**, which repeats just that. GitHub
masks the user name in logs, so names there can look like `***/tumblefire-server`.

Afterwards, put the account's name into the [template for Unraid](../unraid/tumblefire-server.xml)
in place of `DOCKERHUB_NAMESPACE`.

## Public images

Each release checks whether strangers can pull its images, and its summary says so if they cannot.

- **ghcr.io**: one click, once. GitHub creates container packages as private, and its API cannot
  change that ([GitHub's documentation](https://docs.github.com/en/packages/learn-github-packages/configuring-a-packages-access-control-and-visibility)).
  After the first release, open the
  [package's settings](https://github.com/users/PNRxA/packages/container/tumblefire-server/settings),
  press **Change visibility** at the bottom, choose **Public** and confirm. It stays public for all
  later versions, and cannot be made private again.
- **Docker Hub**: nothing to do if you created the repository as public. Otherwise: the repository's
  **Settings > Visibility settings > Make public**.

## What the workflows do

| Workflow | Runs on | Does |
|---|---|---|
| [`ci.yml`](../.github/workflows/ci.yml) | pushes to `main`, pull requests | version check, tests of `release.sh`, formatting, clippy, tests |
| [`release.yml`](../.github/workflows/release.yml) | new version tags, pushes to `release-test`, "Run workflow" | everything below |

The release workflow

1. takes the version from the tag and writes it into its own checkout (`scripts/version.sh`),
2. builds the client library and the server natively for Linux x86_64, Windows x86_64 and macOS
   (arm64 and x86_64 in one file),
3. exports the Godot project for all three on one Linux machine and packs the archives,
4. starts each of them on its own system: an offline match with bots, then one against the
   packaged server; plus a screenshot, where the machine's graphics allow it (artifacts
   `screenshot-*`). If GitHub has no Mac for the trial on Apple silicon, the release goes ahead
   without it,
5. builds the server's container image and shakes hands with it, and runs the checks of `ci.yml`,
6. **only on a tag, and if all of that went well**: attaches the files to the release
   (`scripts/release.sh`), then pushes the image to ghcr.io, then copies it to Docker Hub. Images of
   several releases wait for each other, and only then is it decided which one is `latest`. (GitHub
   lets one wait and cancels others that were waiting before it; repeat those with **Re-run failed
   jobs**.)

`scripts/release-test.sh` tries those decisions with a pretended list of releases.

Without a tag it is a trial, with a version like `0.0.0-test.g1a2b3c4`. The archives are at the
bottom of the run's page, for signed-in GitHub users, the `publish` job prints what it would have
done, and the last one checks the settings for Docker Hub.

The version in the repository only shows in local builds. To change it: `scripts/version.sh 0.2.0`.

## Exporting locally

```sh
scripts/install-godot.sh ~/godot-bin    # Linux x86_64: Godot and its export templates, checksummed
PATH=~/godot-bin:$PATH scripts/export.sh linux
```

This leaves a zip and its unpacked contents in `dist/`. Other platforms need their library in
`godot/bin/release/` first: `tumblefire_client.dll` or a universal `libtumblefire_client.dylib`,
for example from the `build-client-*` artifacts of a workflow run.

Good to know:

- The exporter is a Godot editor, so it loads the *debug* library of the machine it runs on, even
  for a release export. `export.sh` puts the release build there if there is none.
- Godot 4.7 crashes when it discovers an extension during an import, so `.godot/extension_list.cfg`
  is written up front, by `build.sh` as well.
- Files that are not Godot resources are only packed if `include_filter` in
  `godot/export_presets.cfg` names them. Today that is the audio manifest and the font licences.
- The Windows build links the C runtime statically; players need no Visual C++ runtime.
- The Linux build runs on Ubuntu 22.04 for the sake of its older glibc.
- Taking a run's archives from the command line: `gh run download <run id> --name <archive>`.
- The icons, the splash and the picture of the Unraid template are painted by the game itself, in
  `crates/client/src/ui/brand.rs`. `scripts/brand.sh` makes the files again (needs Python with
  Pillow).

## Signing

Nothing is signed with a real identity. macOS builds carry an ad-hoc signature, which Apple silicon
insists on, and players have to approve the app once. Changing that takes a Windows code signing
certificate, and for macOS an Apple Developer account with a "Developer ID Application"
certificate and notarisation; both would be repository secrets used by the `package` job.
