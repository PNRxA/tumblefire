# Builds and releases

## Making a release

1. Open the [Release workflow](https://github.com/PNRxA/tumblefire/actions/workflows/release.yml)
   and press **Run workflow**, on the right. A small form opens.
2. Leave **Use workflow from** at `main`.
3. Tick **Publish it as a release, if everything succeeds**.
4. Type the **version**: three numbers, such as `0.2.0`. It must be a new one, and nothing in the
   repository has to change for it.
   For [notes](#the-notes) of your own, either have a file for them on `main` before, or type them in
   below. Without them, GitHub makes a list of changes.
5. Press the green **Run workflow**, and wait 20 to 25 minutes. Reload the page to see the run.

That is all. The run builds the game, tests it, and only then publishes it. If anything goes wrong,
nothing is released, and the run says what to do.

**The Mac may come later.** GitHub often has no Mac to spare, so nothing waits for one: the release
appears with everything for Linux and Windows, and the downloads for the Mac are added to it when
they are ready. That can take minutes or hours, or it can fail; see [below](#if-the-mac-is-missing).

Afterwards there is a [release](https://github.com/PNRxA/tumblefire/releases) `v0.2.0` with the game
for Linux, Windows and macOS, the server for the same three, and `SHA256SUMS.txt`. You can still edit
its notes, also while the Mac is missing. The server's container image is at
`ghcr.io/pnrxa/tumblefire-server`, as `0.2.0` and `latest`, and on Docker Hub under the same tags once
that is [set up](#docker-hub).

- **Which number?** The highest one so far is on top of the
  [list of releases](https://github.com/PNRxA/tumblefire/releases). Raise the last number for
  corrections, the middle one for something new.
- **Prereleases**, for a few people to try: `0.2.0-rc.1`. They are marked as such, and `latest` of
  the container image stays where it is.
- **What gets released** is `main` as it was when you pressed the button.
- **Protocol**: if it changed since the last release, `PROTOCOL_VERSION` must have changed too, or
  old clients will talk nonsense to new servers.
- **Lilypad**: its version decides as well who can join whom [with a code](server.md#versions), even if
  the protocol is the same. If a new one shuts out older games, say so in the notes of the release:
  first the lilypad server, then players, and dedicated servers with a code last.
- **Several releases** can be on their way at once, even if one still waits for its Mac. Trials and
  pushes to `main` do not disturb them.
- **Once, after the first release**: [make the container package public](#public-images).

### The notes

A release that the workflow creates gets the first of these that is there, and GitHub's own list of
changes after it:

1. what was typed in as **Release notes**. The form has a single line. For more, use a file, or:
   `gh workflow run release.yml --ref main -f publish=true -f version=0.6.0 -f notes="$(cat notes.md)"`
2. the file `release-notes/0.6.0.md` in the commit that is released, named after the version. There is
   a [template](../release-notes/README.md).

`{version}` in them becomes the version. The summary of the job `plan` shows the notes as they will
look, before anything is built, and refuses what GitHub would not take. A
[trial](#trying-it-without-releasing) shows them too, if you type in the version.

A release that is there already keeps its notes, whatever happens to the file.

### If it fails

The run is red then, and its page says why.

- **It stopped within a minute**: the version is missing, not a version, or taken, the notes cannot be
  used, or you were not on `main`. Start again with the right ones. If GitHub did not answer:
  **Re-run jobs > Re-run failed jobs**.
- **The release is there, only the Mac is missing**: see [below](#if-the-mac-is-missing).
- **It stopped later, by bad luck**: say, a download failed. Press **Re-run jobs > Re-run failed
  jobs**; if it is still running because of the Mac, **Cancel workflow** comes first. Whatever
  succeeded is kept, and a release that this run has left half done is completed. After more than a
  week, use *Re-run all jobs*, as the intermediate files are gone.
- **The code needs fixing**: fix it on `main` and start a new run. The version is still free, unless
  the release is there already.
- **"There is a release already", but only at the end**: there is a draft of that name, which cannot
  be seen earlier, or somebody was quicker. Delete it, and re-run the failed jobs.

### If the Mac is missing

Look at the run. The jobs for the Mac have `macos` or `mac` in their names, or `Apple silicon`.

- **One of them is still waiting for a machine** (yellow): nothing is wrong. Leave it alone, and the
  downloads appear by themselves. After a day GitHub gives up, and the run turns red or grey.
- **The run says "All is well"**, in the summary of the job `complete`: nothing is missing, whatever
  the colour of the run. GitHub had no Mac with Apple silicon, that is all.
- **Otherwise, if the run is red or grey**: press **Re-run jobs > Re-run failed jobs**. That repeats
  only what is missing. What is released already stays as it is.
- **You do not want to wait**: press **Cancel workflow** once the jobs `publish`, `publish-image` and
  `publish-dockerhub` are green. The release stays, without the Mac. *Re-run failed jobs* is still
  possible within a week.
- **It fails again and again**: the job says why. If the code needs fixing, release a new version.

Before the downloads for the Mac are published, they are tried on a Mac with an Intel processor. One
with Apple silicon tries them as well, but if GitHub has none within 20 minutes, that is skipped. (It
often gives up after 15, and shows that job as cancelled.) If the job did get a machine, and failed or
took too long, the downloads are held back. They stay so when you re-run it and there is no machine this
time: what counts is the last time that there was one.

`SHA256SUMS.txt` is there with the first downloads. The lines for the Mac are added to it right
before the downloads.

To take a release back, delete it **and** its tag. The version is free again then, but whoever has
downloaded it still has it.

## By hand

### With your own title

1. On GitHub: [**Releases**](https://github.com/PNRxA/tumblefire/releases) > **Draft a new
   release**.
2. **Choose a tag**: type a new one, such as `v0.2.0`, and pick **Create new tag**. Leave the target
   at `main`.
3. Write a title and notes, or press **Generate release notes**.
4. **Publish release**. A draft does nothing until then, unless you push its tag
   [yourself](#from-git).
5. Wait 20 to 25 minutes. The downloads appear on the release by themselves, those for the Mac
   perhaps [later](#if-the-mac-is-missing). Until then, it is there without them, which is the
   drawback of this way.

- **The tag is the version.** It must look like `v0.2.0` or `v0.2.0-rc.1`; anything else is refused,
  and the run says so.
- **Prereleases**: tick *Set as a pre-release*, and preferably use a tag like `v0.2.0-rc.1`. Either
  one keeps `latest` of the container image where it is.

### From git

```sh
git tag v0.2.0 && git push origin v0.2.0
```

This builds the same, and creates the release when Linux and Windows are ready. Its notes come from the
[file](#the-notes) in that commit, if there is one. Tags with a `-` become prereleases.

If you have saved a draft for that tag, it gets the files and stays a draft, so that you can look at
them first. The container image is not published then, as `latest` would be ahead of the release. After
publishing the draft, open the job `publish` of the run and press **Re-run job**, which goes on with
the image. (After more than a week, *Re-run all jobs*.)

### If no downloads appear

Open the failed run and press **Re-run jobs > Re-run failed jobs**, as [above](#if-it-fails). Files
that were already attached are replaced. If there is a newer release by now, `latest` stays with that
one.

If the code needs fixing, or if there is no run at all (say, a release made for a tag that existed
before), delete the release **and** its tag, and release again. "Run workflow" with the tag selected
does not help: that is a trial.

## Trying it without releasing

**Run workflow** without the tick is a trial, on any branch or tag; so is a push to the branch
`release-test`. It does the same up to the point of publishing, with a version like
`0.0.0-test.g1a2b3c4`; one that you type in only decides which [notes](#the-notes) are shown. The
archives are at the bottom of the run's page, for signed-in GitHub users, the `publish` job prints what
it would have done, and the last one checks the settings for Docker Hub.

A trial waits for the Mac no more than a release does. If the Mac fails, the run is red, and everything
else is there. A new trial of the same branch cancels the one before.

## Settings

All of them are optional, and in **Settings > Secrets and variables > Actions** of the repository.

| Tab | Name | Without it |
|---|---|---|
| Variables | `LILYPAD_SERVER` | the address in `release.yml` counts; see [below](#online-play) |
| Secrets | `DOCKERHUB_USERNAME`, `DOCKERHUB_TOKEN` | nothing goes to Docker Hub; see [below](#docker-hub) |
| Variables | `DOCKERHUB_REPOSITORY` | the same |

They count for runs that start afterwards. No personal access token for GitHub is needed.

Leave **release immutability** off, in **Settings > General > Releases**. It forbids adding files to a
published release, so there would be no downloads for the Mac, and none at all for a release made on
GitHub's website. The run says so in that case.

### Online play

Players find their friends' games through a Lilypad server, whose address is compiled into the
downloads. To use another server, set the variable `LILYPAD_SERVER` to its complete address,

```
<host>:<port>/<key>
```

with a key of 52 letters and digits, which is the server's *public* key. None of this is secret. If
the address is incomplete, the builds stop before they compile anything, and nothing is published.
There can be up to four keys with commas in between, and the server may have any of them: that is for
giving it another one some day. Games before 0.4.0 do not understand that, but have their own address.

- Only new downloads get a new address, so keep an old server running for as long as old versions of
  the game should be able to play online.
- After changing it, start a **new** run. *Re-run failed jobs* keeps what was built with the old one.
- Only the game has it, and only here: not local builds, tests, or the server and its container
  image. The workflow never talks to that server.

### Docker Hub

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

To check them without releasing anything, start a [trial](#trying-it-without-releasing). The run's
summary says which of the three are there, whether signing in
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
| [`release.yml`](../.github/workflows/release.yml) | "Run workflow", new version tags, pushes to `release-test` | everything below |

The release workflow

1. decides whether this is a release, and of what version: the one typed in, or that of the tag
   (`scripts/release.sh plan`), and shows its notes. It refuses what cannot be released. The
   version is only written into its own checkout (`scripts/version.sh`),
2. builds the client library and the server natively for Linux x86_64, Windows x86_64 and macOS
   (arm64 and x86_64 in one file),
3. exports the Godot project on Linux machines, one for Linux and Windows and one for macOS, and packs
   the archives,
4. starts each of them on its own system: an offline match with bots, then one against the
   packaged server; plus a screenshot, where the machine's graphics allow it (artifacts
   `screenshot-*`),
5. builds the server's container image and shakes hands with it, and runs the checks of `ci.yml`,
6. **only for a release, and if all of that went well for Linux and Windows**: creates the tag and the
   release with their files, or attaches them to the release that is there
   (`scripts/release.sh publish`), then, unless that is still a draft, pushes the image to ghcr.io, then
   copies it to Docker Hub. Only then is it decided whether it is `latest`,
7. adds the files for the Mac to the same release, whenever they are ready
   (`scripts/release.sh add`). That changes nothing else: neither the notes nor what is `latest`. If the
   release or its tag was replaced in the meantime, it leaves the new one alone,
8. says so when nothing is missing (`complete`), as GitHub may count a run as failed if there was no
   machine for `try-apple-silicon`.

The Mac has jobs of its own, with the same steps as the others: `build-mac`, `package-mac`, `try-mac`,
`try-apple-silicon` and `publish-mac`. Several runs may build at the same time, but only one at a time
changes a release.

`scripts/release-test.sh` tries those decisions against a pretended GitHub.

A release with the button does everything in one run, because GitHub starts no workflow for a tag or a
release that a workflow made. Its notes begin with an invisible comment that names the run, and the
run leaves a note for itself (artifact `release-begun`). This is how a repeated run tells its own
release and tag from somebody else's. Without the comment, *Re-run all jobs* refuses to touch the
release; *Re-run failed jobs* still adds the Mac.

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
