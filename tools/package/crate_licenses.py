#!/usr/bin/env python3
"""Prints the licences of all crates that end up in the client or the server."""
import json
import pathlib
import subprocess


def run(*args):
    return subprocess.run(["cargo", *args], check=True, capture_output=True, text=True).stdout


def licence_files(package):
    """The files next to its Cargo.toml. A crate from git may be one of several in a repository that
    has them further up."""
    folder = pathlib.Path(package["manifest_path"]).parent
    while True:
        found = [f for f in sorted(folder.iterdir()) if f.is_file()
                 and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE"))]
        checkout = (folder / ".git").exists() or folder == folder.parent
        if found or checkout or not package["source"].startswith("git+"):
            return found
        folder = folder.parent


tree = run("tree", "--workspace", "--locked", "--target", "all", "-e", "normal", "--prefix", "none",
           "--format", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
crates = [p for p in json.loads(run("metadata", "--locked", "--format-version", "1"))["packages"]
          if p["source"] and (p["name"], "v" + p["version"]) in used]

texts = {}
print("""Tumblefire contains the following Rust crates. The texts of their licences follow, as far as the
crates come with them. The source of every crate, including those under the MPL-2.0
(https://mozilla.org/MPL/2.0/), is unmodified and available at the address next to it.
""")
for p in sorted(crates, key=lambda p: p["name"]):
    print(f"{p['name']} {p['version']}: {p['license'] or 'see below'}  {p['repository'] or ''}")
    for f in licence_files(p):
        text = f.read_text(errors="replace").strip()
        texts.setdefault(text, []).append(f"{p['name']} {p['version']}")
for text, names in texts.items():
    print("\n" + "=" * 80 + "\n" + ", ".join(names) + "\n" + "-" * 80 + "\n" + text)
