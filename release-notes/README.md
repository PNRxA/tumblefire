# Notes for releases

What players read about a release on GitHub, one file each, named after the version without a `v`:
`0.6.0.md`, `0.6.0-rc.1.md`. The [release workflow](../docs/releasing.md#the-notes) uses the file when
it creates that release, so it has to be on `main` before. Changing it afterwards changes nothing on
GitHub.

- `{version}` becomes the version.
- GitHub adds a line **Full Changelog** at the end. Leave it out here; the workflow refuses it, as it
  would be there twice.

To begin with:

```markdown
**What is new, in one sentence.**

- **Something:** what players notice of it.

Who can play with whom, and whether servers have to be updated.

## Which file?

| System | File | First time |
|---|---|---|
| Windows | `tumblefire-{version}-windows-x86_64.zip` | SmartScreen warns, as the game is not signed: *More info*, *Run anyway* |
| Linux | `tumblefire-{version}-linux-x86_64.zip` | needs OpenGL 3.3 and glibc 2.35 (Ubuntu 22.04, Debian 12 or newer) |
| macOS 11 or newer | `tumblefire-{version}-macos-universal.zip` | right-click, *Open*. **May appear here some hours after the others.** |

`tumblefire-server` is only for running a dedicated server; you do not need it to play with friends.
```
