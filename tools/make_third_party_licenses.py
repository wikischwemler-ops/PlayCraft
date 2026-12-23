"""Writes THIRD-PARTY-LICENSES.txt: copyright notices and licence texts of everything
that is linked into the released programs. The installer puts the file next to the program.

Run from anywhere after every change of Cargo.lock:
    python tools/make_third_party_licenses.py           write the file
    python tools/make_third_party_licenses.py --check   fail if the file is out of date

Texts come from the crates themselves. Crates that ship none use tools/license-texts/
(copied from the project that publishes the crate). A crate without any text is an error.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEXTS = ROOT / "tools" / "license-texts"
OUT = ROOT / "THIRD-PARTY-LICENSES.txt"
TARGET = "x86_64-pc-windows-gnu"
NAME = re.compile(r"(licen[cs]e|copying|unlicense|notice|copyright|ofl|ufl)", re.I)

EGUI = ["egui-MIT.txt", "Apache-2.0.txt"]
FALLBACK = {name: EGUI for name in (
    "ecolor", "eframe", "egui", "egui-winit", "egui_glow", "emath", "epaint", "epaint_default_fonts")}
FALLBACK.update({
    "clipboard-win": ["clipboard-win-BSL-1.0.txt"],
    "gl_generator": ["gl-rs.txt"],
    "khronos_api": ["gl-rs.txt"],
    "winapi-x86_64-pc-windows-gnu": ["winapi-MIT.txt", "Apache-2.0.txt"],
    "profiling": ["profiling-MIT.txt", "Apache-2.0.txt"],
})
# Own replacement crates in vendor/ that only share the name with a public crate.
OWN = {"webbrowser", "windows-link"}


def read(path):
    text = path.read_bytes().decode("utf-8", errors="replace").replace("\r\n", "\n").replace("﻿", "")
    return "\n".join(line.rstrip() for line in text.split("\n")).strip("\n")


def linked_packages():
    meta = json.loads(subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET],
        cwd=ROOT, check=True, capture_output=True).stdout)
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])
    todo = [i for i in members if packages[i]["name"] != "exe-stamp"]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for dep in nodes[i]["deps"]:
            # Test-only dependencies are not part of the programs.
            if any(k["kind"] != "dev" for k in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    found = [packages[i] for i in seen if i not in members and packages[i]["name"] not in OWN]
    return sorted(found, key=lambda p: (p["name"].lower(), p["version"]))


def texts_of(package):
    folder = Path(package["manifest_path"]).parent
    files = []
    for f in sorted(folder.iterdir()):
        if f.is_file() and NAME.match(f.name):
            files.append(f)
        elif f.is_dir() and NAME.match(f.name):
            files += sorted(x for x in f.iterdir() if x.is_file())
    if package["name"] == "epaint_default_fonts":
        files += sorted((folder / "fonts").glob("*.txt"))
    known = {read(f) for f in files}
    files += [TEXTS / n for n in FALLBACK.get(package["name"], []) if read(TEXTS / n) not in known]
    return [read(f) for f in files]


def build():
    entries = [("Rust standard library", "", "MIT OR Apache-2.0", "https://github.com/rust-lang/rust",
                [read(TEXTS / "rust-std.txt"), read(TEXTS / "Apache-2.0.txt")]),
               ("MinGW-w64 runtime", "", "see text", "https://www.mingw-w64.org",
                [read(TEXTS / "mingw-w64-runtime.txt")])]
    missing = []
    for p in linked_packages():
        texts = texts_of(p)
        if not texts:
            missing.append(f"{p['name']} {p['version']}")
        entries.append((p["name"], p["version"], p["license"] or "see text", p["repository"] or "", texts))
    if missing:
        sys.exit("No licence text found for: " + ", ".join(missing))

    numbers, order = {}, []
    for entry in entries:
        for text in entry[4]:
            key = " ".join(text.split())
            if key not in numbers:
                numbers[key] = len(order) + 1
                order.append(text)
    lines = ["THIRD-PARTY COMPONENTS AND THEIR LICENCES", "",
             "This program contains the components listed here. Thank you to their authors.",
             "The number in brackets names the licence text further down. Where a component offers",
             "several licences, all texts it ships are included.", "",
             "Components under the Mozilla Public License 2.0 are used unchanged; their source code",
             "is available at the address given.", ""]
    for name, version, licence, url, texts in entries:
        refs = ", ".join(str(n) for n in sorted({numbers[" ".join(t.split())] for t in texts}))
        lines.append(f"- {name} {version}".rstrip() + f" | {licence} | {url} | [{refs}]")
    for number, text in enumerate(order, 1):
        lines += ["", "=" * 78, f"[{number}]", "=" * 78, "", text]
    return "\n".join(lines) + "\n", len(entries), len(order)


if __name__ == "__main__":
    content, components, texts = build()
    if "--check" in sys.argv:
        if not OUT.exists() or read(OUT) != content.strip("\n"):
            sys.exit(f"{OUT.name} is out of date: run python tools/make_third_party_licenses.py")
    else:
        OUT.write_text(content, encoding="utf-8", newline="\n")
    print(f"{OUT.name}: {components} components, {texts} licence texts")
