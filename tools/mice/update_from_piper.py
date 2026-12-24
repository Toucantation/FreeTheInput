#!/usr/bin/env python3
"""Brings FreeTheInput's mouse drawings (ui/assets/mice) up to date with a
copy of Piper (https://github.com/libratbag/piper).

    python3 tools/mice/update_from_piper.py <piper checkout> [commit] [date]

Copies Piper's drawings from data/svgs (all but fallback.svg; generic.svg is
FreeTheInput's own and is kept, like the drawings in own.json), rebuilds index.json from svg-lookup.ini and
notes the Piper commit in README.md. A drawing with anything that could run
or load from elsewhere (scripts, event attributes, outside links) is refused,
and the script stops without changing anything.

Prints the mice that were added, one per line, so the weekly workflow can
list them in its pull request.
"""

import configparser
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
MICE = os.path.normpath(os.path.join(HERE, "..", "..", "ui", "assets", "mice"))
OURS = {"generic.svg"}
SKIP = {"fallback.svg"}
UNSAFE = re.compile(
    r"<\s*script|<\s*foreignObject|\son[a-z]+\s*=|javascript:|(?:href|src)\s*=\s*[\"']\s*(?:https?:|//|data:text)",
    re.I,
)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    piper = sys.argv[1]
    commit = sys.argv[2] if len(sys.argv) > 2 else None
    date = sys.argv[3] if len(sys.argv) > 3 else None
    src = os.path.join(piper, "data", "svgs")

    lookup = configparser.ConfigParser(interpolation=None)
    lookup.optionxform = str
    lookup.read(os.path.join(src, "svg-lookup.ini"), encoding="utf-8")

    # Drawings that aren't Piper's (own.json) stay as they are.
    with open(os.path.join(MICE, "own.json"), encoding="utf-8") as fh:
        ours = OURS | {m["file"] for m in json.load(fh)["mice"]}

    by_usb, by_name, wanted = {}, {}, set()
    mice = []  # for the list of mice (Browse mice)
    for name in lookup.sections():
        svg = lookup[name].get("Svg", "").strip()
        if not svg or svg in SKIP or "/" in svg or "\\" in svg or not svg.endswith(".svg"):
            continue
        if not os.path.isfile(os.path.join(src, svg)):
            continue
        wanted.add(svg)
        by_name[name.strip().lower()] = svg
        ids = []
        for m in lookup[name].get("DeviceMatch", "").split(";"):
            parts = m.strip().lower().split(":")
            if len(parts) == 3 and parts[0] in ("usb", "bluetooth"):
                ids.append(f"{parts[1]}:{parts[2]}")
                by_usb[ids[-1]] = svg
        mice.append({"name": name.strip(), "file": svg, "usbIds": sorted(set(ids))})

    # Every drawing in Piper's folder, used by the lookup or not, as before.
    wanted |= {f for f in os.listdir(src) if f.endswith(".svg") and f not in SKIP}
    files = {}
    for svg in sorted(wanted):
        text = open(os.path.join(src, svg), encoding="utf-8").read()
        if UNSAFE.search(text):
            sys.exit(f"Refused {svg}: it has something that could run or load from elsewhere.")
        files[svg] = text

    index_path = os.path.join(MICE, "index.json")
    old = json.load(open(index_path, encoding="utf-8"))
    old_names = set(old.get("byName", {}))

    for f in os.listdir(MICE):
        if f.endswith(".svg") and f not in ours and f not in files:
            os.remove(os.path.join(MICE, f))
    for svg, text in files.items():
        with open(os.path.join(MICE, svg), "w", encoding="utf-8", newline="\n") as fh:
            fh.write(text)

    index = {
        "source": old.get("source", "Piper (https://github.com/libratbag/piper), data/svgs, GPL-2.0-or-later"),
        "byUsbId": dict(sorted(by_usb.items())),
        "byName": dict(sorted(by_name.items())),
        "mice": sorted(mice, key=lambda m: m["name"].lower()),
    }
    with open(index_path, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(index, fh, indent=1)
        fh.write("\n")

    if commit:
        readme = os.path.join(MICE, "README.md")
        text = open(readme, encoding="utf-8").read()
        new = f"commit {commit[:7]}, {date}" if date else f"commit {commit[:7]}"
        text = re.sub(r"commit [0-9a-f]{7}(?:, \d{4}-\d{2}-\d{2})?", new, text, count=1)
        with open(readme, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(text)

    sections = {n.strip().lower(): n.strip() for n in lookup.sections()}
    for n in sorted(set(by_name) - old_names):
        print(sections.get(n, n))


if __name__ == "__main__":
    main()
