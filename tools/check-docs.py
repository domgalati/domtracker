#!/usr/bin/env python3
"""Checks that the docs still match the app. CI runs this, so a release can't go out without it.

    tools/check-docs.py target/release/domtracker            check
    tools/check-docs.py target/release/domtracker --update   redraw the pictures in docs/images

It checks that every picture looks like the app does now, that the manual names every setting on
INST, MIXER and PROJECT, that its contents list matches its headings, and that links inside the docs
lead somewhere. The effect tables are checked by a test in domtracker-core. Nothing here can tell
whether an explanation is right: see docs/RELEASING.md.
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
    "chain": "chain",
    "effects": "phrase_comb_picker",
    "file": "inst_file_sampler",
    "instrument": "inst_chip",
    "instrument-types": "inst_kinds",
    "lab": "lab_hits_pad",
    "lab-settings": "lab_settings",
    "live": "song_live",
    "loop": "inst_loop",
    "map": "map_phrase",
    "mixer": "mixer_pan",
    "mod": "inst_mod",
    "perform": "perform",
    "perform-pads": "perform_pick",
    "phrase": "phrase_fx",
    "plaits": "inst_plaits",
    "rings": "inst_rings",
    "save-as": "save_as",
    "settings": "settings",
    "shapes": "shapes",
}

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
    source = "".join((ui / name).read_text(encoding="utf-8") for name in ["render.rs", "settings.rs"])
    names = set()
    for function in ["render_instrument", "render_mixer", "render_project_main", "render_settings"]:
        body = re.search(rf"\n    (?:pub\(crate\) )?fn {function}\(.*?\n    }}\n", source, re.S)
        assert body, f"{function} has moved: update tools/check-docs.py"
        found = re.findall(r'\(\s*(?:\w+, )?"([A-Z][A-Z/ ]+)",', body[0])
        assert found, f"found no settings in {function}: update tools/check-docs.py"
        names.update(found)
    manual = (ROOT / "docs/MANUAL.md").read_text(encoding="utf-8")
    return [
        f"docs/MANUAL.md: doesn't mention the setting `{name}`"
        for name in sorted(names)
        if f"`{name}`" not in manual
    ]


def headings(path):
    """Each heading as (level, text, the anchor GitHub gives it)."""
    found, seen, fenced = [], {}, False
    for line in path.read_text(encoding="utf-8").splitlines():
        fenced ^= line.startswith("```")
        match = None if fenced else re.match(r"(#+) (.+)", line)
        if match:
            anchor = re.sub(r"[^\w\- ]", "", match[2].strip().lower()).replace(" ", "-")
            n = seen[anchor] = seen.get(anchor, -1) + 1
            found.append((len(match[1]), match[2].strip(), f"{anchor}-{n}" if n else anchor))
    return found


def check_contents():
    """The manual's contents list has every section and the ones inside it, in order."""
    path = ROOT / "docs/MANUAL.md"
    rest = [h for h in headings(path) if h[0] in (2, 3) and h[1] != "Contents"]
    want = [f"* **[{t}](#{a})**" if level == 2 else f"  * [{t}](#{a})" for level, t, a in rest]
    listed = re.search(r"\n## Contents\n(.*?)\n\n", path.read_text(encoding="utf-8"), re.S)
    have = listed[1].splitlines() if listed else []
    if have == want:
        return []
    wrong = [f"docs/MANUAL.md: add to the contents: {line}" for line in want if line not in have]
    wrong += [f"docs/MANUAL.md: not a heading, but in the contents: {line}" for line in have if line not in want]
    return wrong or ["docs/MANUAL.md: the contents are in a different order from the headings"]


def check_links():
    """Links to headings and to other files here. Ones to websites aren't followed."""
    problems = []
    for path in [ROOT / "README.md", ROOT / "docs/MANUAL.md"]:
        text = path.read_text(encoding="utf-8")
        for link in re.findall(r'\]\(([^)\s]+)\)|src="([^"]+)"', text):
            link = link[0] or link[1]
            if re.match(r"[a-z]+:", link):
                continue
            file, _, anchor = link.partition("#")
            to = (path.parent / file).resolve() if file else path
            if not to.exists() or (anchor and anchor not in [h[2] for h in headings(to)]):
                problems.append(f"{path.relative_to(ROOT).as_posix()}: this link leads nowhere: {link}")
    return problems


def main():
    args = [a for a in sys.argv[1:] if a != "--update"]
    if len(args) != 1:
        sys.exit(__doc__)
    problems = check_pictures(Path(args[0]).resolve(), "--update" in sys.argv) + check_settings()
    problems += check_contents() + check_links()
    print("\n".join(problems) or "The docs match the app")
    sys.exit(bool(problems))


if __name__ == "__main__":
    main()
