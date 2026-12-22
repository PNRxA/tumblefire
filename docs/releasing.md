# Builds and releases

| Workflow | Runs on | Does |
|---|---|---|
| [`ci.yml`](../.github/workflows/ci.yml) | pushes to `main`, pull requests | version check, formatting, clippy, tests |
| [`release.yml`](../.github/workflows/release.yml) | tags `v*`, pushes to `release-test`, "Run workflow" | everything below |

The release workflow

1. builds the client library and the server natively for Linux x86_64, Windows x86_64 and macOS
   (arm64 and x86_64 in one file),
2. exports the Godot project for all three on one Linux machine and packs the archives,
3. starts each of them on its own system: an offline match with bots, then one against the
   packaged server; plus a screenshot, where the machine's graphics allow it (artifacts
   `screenshot-*`),
4. builds the server's container image and shakes hands with it,
5. **only on a tag**: pushes the image to `ghcr.io/pnrxa/tumblefire-server` and creates a GitHub
   release with the archives, checksums and generated notes.

Without a tag, the archives are at the bottom of the run's page, for signed-in GitHub users.

## Cutting a release

```sh
scripts/version.sh 0.2.0        # Cargo.toml, Cargo.lock and project.godot; skip if already right
git commit -am "Version 0.2.0" && git push
git tag v0.2.0 && git push origin v0.2.0
```

The workflow refuses a tag that does not match the version. If the protocol changed since the last
release, `PROTOCOL_VERSION` must have changed too, or old clients will talk nonsense to new servers.

GitHub is sometimes short of macOS machines and gives up on a job after a while. If that hits the
macOS build, nothing is published: use *Re-run failed jobs* on the run's page. If it hits only the
trial on Apple silicon, the release goes ahead without it.

After the very first release, check that the container image is public: GitHub may create new
packages as private (package page > Package settings > Change visibility).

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
- The icons and the splash come from `tools/brand/`: `node tools/brand/render.cjs` (needs
  Playwright).

## Signing

Nothing is signed with a real identity. macOS builds carry an ad-hoc signature, which Apple silicon
insists on, and players have to approve the app once. Changing that takes a Windows code signing
certificate, and for macOS an Apple Developer account with a "Developer ID Application"
certificate and notarisation; both would be repository secrets used by the `package` job.
