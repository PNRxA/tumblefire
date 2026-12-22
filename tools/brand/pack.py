#!/usr/bin/env python3
"""Turns the pictures that the game has painted of itself into the files that go with it.

Run `scripts/brand.sh`, which calls this. Needs Pillow.
"""
import io
import struct
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
# Below these sizes there are pictures with less in them.
SMALL, TINY = 64, 32


def png(image):
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


def ico(images):
    """Windows: a table of contents, then PNGs."""
    head = struct.pack("<HHH", 0, 1, len(images))
    at = 6 + 16 * len(images)
    table = b""
    for size, data in images:
        table += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    return head + table + b"".join(data for _, data in images)


def icns(entries):
    """macOS: PNGs, each with four letters that say how large it is."""
    chunk = lambda kind, data: kind.encode() + struct.pack(">I", len(data) + 8) + data
    return chunk("icns", b"".join(chunk(kind, data) for kind, data in entries))


def main(folder):
    folder = Path(folder)
    large, small, tiny, splash = (
        Image.open(folder / f"{name}.png").convert("RGBA")
        for name in ("icon", "icon_small", "icon_tiny", "splash")
    )

    def icon(size):
        # Premultiplied, or the edges would get a dark fringe.
        source = tiny if size < TINY else small if size < SMALL else large
        return png(source.convert("RGBa").resize((size, size), Image.Resampling.LANCZOS).convert("RGBA"))

    files = {
        "godot/assets/brand/icon.png": icon(256),
        "godot/assets/brand/splash.png": png(
            splash.convert("RGBa").resize((1280, 720), Image.Resampling.LANCZOS).convert("RGBA")
        ),
        "godot/export/icon.ico": ico([(s, icon(s)) for s in (16, 24, 32, 48, 64, 128, 256)]),
        "godot/export/icon.icns": icns(
            [
                ("ic11", icon(32)),
                ("ic12", icon(64)),
                ("ic07", icon(128)),
                ("ic13", icon(256)),
                ("ic08", icon(256)),
                ("ic14", icon(512)),
                ("ic09", icon(512)),
                ("ic10", icon(1024)),
            ]
        ),
        "unraid/icon.png": icon(512),
    }
    for name, data in files.items():
        (ROOT / name).write_bytes(data)
        print(f"{name}: {len(data) // 1024} KB")


if __name__ == "__main__":
    main(sys.argv[1])
