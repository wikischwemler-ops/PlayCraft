"""Draws the version line from docs/release/versions.txt.

    python tools/make_version_line.py          write the pictures and docs/versions.md
    python tools/make_version_line.py --check  only check texts and files

Needs Pillow and the Windows font Segoe UI to measure texts.
"""

import re
import sys
from datetime import date
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "docs/release/versions.txt"
PAGE = ROOT / "docs/versions.md"
IMAGES = ROOT / "docs/images"
SHOWN = 4  # versions in the picture
NAME = "PlayCraft"
RELEASES = "https://github.com/wikischwemler-ops/PlayCraft/releases"
PROGRAM = "Cargo.toml"  # where the version of the program stands
KINDS = {"+": "New", "~": "Changed", "!": "Fixed"}

THEMES = {
    "light": dict(text="#1f2328", muted="#59636e", line="#d1d9e0", chip="#f6f8fa", accent="#0969da",
                  badge="#ddf4ff", kinds={"+": "#1a7f37", "~": "#0969da", "!": "#9a6700"}),
    "dark": dict(text="#f0f6fc", muted="#9198a1", line="#3d444d", chip="#151b23", accent="#4493f8",
                 badge="#13294b", kinds={"+": "#3fb950", "~": "#4493f8", "!": "#d29922"}),
}
WIDTH, LINE_X, LEFT = 880, 134, 160


def read():
    versions, block = [], []
    for raw in SOURCE.read_text(encoding="utf-8").splitlines() + [""]:
        if raw.startswith("#"):
            continue
        if raw.strip():
            block.append(raw.strip())
            continue
        if block:
            number, day = block[0].split()
            changes = [(s[0], s[2:]) for s in block[2:]]
            assert all(kind in KINDS for kind, _ in changes), f"{number}: change without +, ~ or !"
            versions.append((number, date.fromisoformat(day), block[1], changes))
            block = []
    return versions


def check(versions):
    numbers = [v[0] for v in versions]
    order = [tuple(map(int, n.split("."))) for n in numbers]
    assert order == sorted(order, reverse=True), "versions.txt: newest first"
    program = re.search(r'^version = "(.+)"', (ROOT / PROGRAM).read_text(encoding="utf-8-sig"), re.M)[1]
    assert numbers[0] == program, f"versions.txt starts with {numbers[0]}, the program is {program}"


def day(d):
    return f"{d:%b} {d.day}, {d.year}"


def counts(changes):
    n = {name: sum(k == kind for k, _ in changes) for kind, name in KINDS.items()}
    return " · ".join(f"{name} {c}" for name, c in n.items() if c)


def picture(versions, theme):
    from PIL import ImageFont

    c = THEMES[theme]
    fonts = {}

    def width(text, size):
        font = fonts.setdefault(size, ImageFont.truetype("segoeui.ttf", size * 10))
        # room for other fonts, which may be wider
        return font.getlength(text) / 10 * 1.09

    out, y = [], 0

    def text(x, y, s, size, color, extra=""):
        out.append(f'<text x="{x}" y="{y}" font-size="{size}" fill="{color}"{extra}>{escape(s)}</text>')

    dots = []
    for i, (number, d, summary, changes) in enumerate(versions):
        y += 26
        dots.append(y)
        text(110, y + 7, f"v{number}", 20, c["text"], ' font-weight="600" text-anchor="end"')
        text(110, y + 29, day(d), 14, c["muted"], ' text-anchor="end"')
        row = y + 6
        if i == 0:
            out.append(f'<rect x="{LEFT}" y="{y - 12}" width="60" height="24" rx="12" fill="{c["badge"]}"/>')
            text(LEFT + 30, y + 5, "Latest", 14, c["accent"], ' font-weight="600" text-anchor="middle"')
            row += 32
        words, line = summary.split(), ""
        for word in words + [None]:
            if word is None or width(f"{line} {word}", 16) > WIDTH - LEFT - 10:
                text(LEFT, row, line, 16, c["text"])
                row += 25
                line = ""
            line = f"{line} {word}".strip()
        x, row = LEFT, row - 8
        for kind, name in changes:
            w = round(width(name, 14)) + 39
            if x + w > WIDTH - 4:
                x, row = LEFT, row + 39
            out.append(f'<rect x="{x + .5}" y="{row + .5}" width="{w}" height="28" rx="14" fill="{c["chip"]}" stroke="{c["line"]}"/>')
            out.append(f'<circle cx="{x + 15}" cy="{row + 14.5}" r="4" fill="{c["kinds"][kind]}"/>')
            text(x + 26, row + 19.5, name, 14, c["text"])
            x += w + 8
        text(LEFT, row + 52, counts(changes), 14, c["muted"])
        y = row + 66
    line = f'<path d="M{LINE_X} {dots[0]}V{dots[-1]}" stroke="{c["line"]}" stroke-width="2"/>'
    marks = "".join(
        f'<circle cx="{LINE_X}" cy="{d}" r="6" fill="{c["accent"] if i == 0 else c["muted"]}"/>'
        for i, d in enumerate(dots))
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {y}" width="{WIDTH}" height="{y}" '
            f'font-family="\'Segoe UI\', system-ui, -apple-system, \'Noto Sans\', Helvetica, Arial, sans-serif">'
            f'<title>The newest versions of {NAME}</title>\n{line}{marks}\n' + "\n".join(out) + "\n</svg>\n")


def page(versions):
    rows = []
    for number, d, summary, changes in versions:
        lists = "".join(
            f"<br><b>{name}:</b> " + " · ".join(escape(t) for k, t in changes if k == kind)
            for kind, name in KINDS.items() if any(k == kind for k, _ in changes))
        link = f'<a href="{RELEASES}/tag/v{number}">v{number}</a>' if RELEASES else f"v{number}"
        rows.append(f'<tr><td align="right" valign="top" nowrap><b>{link}</b>'
                    f'<br><sub>{day(d)}</sub></td><td>{escape(summary)}{lists}</td></tr>')
    hint = f" The version number opens its release. [Download the latest version]({RELEASES}/latest)" if RELEASES else ""
    return ("<!-- Written by tools/make_version_line.py from docs/release/versions.txt. Do not edit here. -->\n\n"
            f"# Versions of {NAME}\n\nEvery version, newest first.{hint}\n\n"
            "<table>\n" + "\n".join(rows) + "\n</table>\n")


def main():
    versions = read()
    check(versions)
    files = {PAGE: page(versions)}
    if "--check" not in sys.argv:
        files |= {IMAGES / f"versions-{t}.svg": picture(versions[:SHOWN], t) for t in THEMES}
        for path, content in files.items():
            path.write_text(content, encoding="utf-8", newline="\n")
    else:
        assert PAGE.read_text(encoding="utf-8") == files[PAGE], "docs/versions.md is out of date"
        for t in THEMES:
            drawn = (IMAGES / f"versions-{t}.svg").read_text(encoding="utf-8")
            assert f">v{versions[0][0]}<" in drawn, "the pictures are out of date"
    print(f"{len(versions)} versions ok")


if __name__ == "__main__":
    main()
