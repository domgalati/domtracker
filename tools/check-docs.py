#!/usr/bin/env python3
"""Checks that the docs still match the app. CI runs this, so a release can't go out without it.

    tools/check-docs.py target/release/domtracker            check
    tools/check-docs.py target/release/domtracker --update   redraw the pictures in docs/images

It checks that every picture looks like the app does now, and that the manual names every setting
on INST, MIXER and PROJECT. The effect table is checked by a test in domtracker-core. Nothing here
can tell whether an explanation is right: see docs/RELEASING.md.
"""
import re
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
IMAGES = ROOT / "docs/images"

# Each picture, and the screen from --dump-ui it shows
PICTURES = {
    "instrument": "inst_chip",
    "lab": "lab_hits_pad",
    "lab-settings": "lab_settings",
    "live": "song_live",
    "map": "map_phrase",
    "perform": "perform",
    "phrase": "phrase_fx",
}

# Drawn like settings, but headings beside them
HEADINGS = {"BRAIDS MACRO", "WAVSYNTH"}

# The scope in the header draws live audio, which may differ by a pixel between computers
SCOPE = (100, 0, 225, 20)


def read_ppm(path):
    """A screen as (width, height, RGB bytes), at twice its size."""
    kind, size, _, pixels = path.read_bytes().split(b"\n", 3)
    assert kind == b"P6", path
    w, h = map(int, size.split())
    out = bytearray()
    for y in range(h):
        row = pixels[y * w * 3:(y + 1) * w * 3]
        out += b"".join(row[x:x + 3] * 2 for x in range(0, w * 3, 3)) * 2
    return w * 2, h * 2, bytes(out)


def write_png(path, w, h, rgb):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\0" + rgb[y * w * 3:(y + 1) * w * 3] for y in range(h))
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )


def read_png(path):
    """Only reads what write_png makes. Anything else counts as out of date."""
    data, at, idat = path.read_bytes(), 8, b""
    w = h = 0
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + size]
        if kind == b"IHDR":
            w, h, *rest = struct.unpack(">IIBBBBB", body)
            if rest != [8, 2, 0, 0, 0]:
                return None
        elif kind == b"IDAT":
            idat += body
        at += size + 12
    rows, stride = zlib.decompress(idat), w * 3 + 1
    if any(rows[y * stride] for y in range(h)):
        return None
    return w, h, b"".join(rows[y * stride + 1:(y + 1) * stride] for y in range(h))


def without_scope(picture):
    w, h, rgb = picture
    x0, y0, x1, y1 = (v * 2 for v in SCOPE)
    out = bytearray(rgb)
    for y in range(y0, y1):
        out[(y * w + x0) * 3:(y * w + x1) * 3] = bytes((x1 - x0) * 3)
    return w, h, bytes(out)


def check_pictures(app, update):
    problems = []
    for path in sorted(IMAGES.glob("*.png")):
        if path.stem not in PICTURES:
            problems.append(f"docs/images/{path.name}: add it to PICTURES in tools/check-docs.py")
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([app, "--dump-ui", tmp], check=True, stdout=subprocess.DEVNULL, cwd=tmp)
        for name, screen in PICTURES.items():
            path = IMAGES / f"{name}.png"
            now = read_ppm(Path(tmp) / f"{screen}.ppm")
            old = read_png(path) if path.exists() else None
            if old and without_scope(old) == without_scope(now):
                continue
            if update:
                write_png(path, *now)
                print(f"Redrew docs/images/{name}.png")
            else:
                problems.append(f"docs/images/{name}.png: the app looks different now. Run this with --update")
    return problems


def check_settings():
    """Settings are drawn from rows like ("CUTOFF", ...) or (8, "MASTER", ...)."""
    ui = ROOT / "crates/domtracker-ui/src"
    source = (ui / "render.rs").read_text(encoding="utf-8")
    names = set()
    for function in ["render_instrument", "render_mixer", "render_project_main"]:
        body = re.search(rf"\n    (?:pub\(crate\) )?fn {function}\(.*?\n    }}\n", source, re.S)
        assert body, f"{function} has moved: update tools/check-docs.py"
        found = re.findall(r'\(\s*(?:\d+, )?"([A-Z][A-Z ]+)",', body[0])
        assert found, f"found no settings in {function}: update tools/check-docs.py"
        names.update(found)
    manual = (ROOT / "docs/MANUAL.md").read_text(encoding="utf-8")
    return [
        f"docs/MANUAL.md: doesn't mention the setting `{name}`"
        for name in sorted(names - HEADINGS)
        if f"`{name}`" not in manual
    ]


def main():
    args = [a for a in sys.argv[1:] if a != "--update"]
    if len(args) != 1:
        sys.exit(__doc__)
    problems = check_pictures(Path(args[0]).resolve(), "--update" in sys.argv) + check_settings()
    print("\n".join(problems) or "The docs match the app")
    sys.exit(bool(problems))


if __name__ == "__main__":
    main()
