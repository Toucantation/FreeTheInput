#!/usr/bin/env python3
"""Rebuilds ratbag.txt from a libratbag checkout's data/devices/*.device files.

    git clone --depth 1 https://github.com/libratbag/libratbag.git /tmp/libratbag
    python3 src-tauri/data/make_ratbag.py /tmp/libratbag > src-tauri/data/ratbag.txt

One line per bus:vendor:product, tab-separated:
match, type, driver, name, buttons, leds, dpi min, dpi max, dpi step, wireless
(empty where the file doesn't say).
"""

import configparser
import pathlib
import subprocess
import sys


def main(root: str) -> None:
    root_path = pathlib.Path(root)
    commit = subprocess.run(
        ["git", "-C", root, "log", "-1", "--format=%H %cs"],
        capture_output=True, text=True, check=False,
    ).stdout.strip()
    notice = (root_path / "COPYING").read_text(encoding="utf-8")
    print("# Mice and keyboards known to libratbag (https://github.com/libratbag/libratbag),")
    print(f"# from its data/devices files at {commit or 'unknown commit'}.")
    print("# Rebuilt with make_ratbag.py. libratbag's license:")
    print("#")
    for line in notice.rstrip().splitlines():
        print(f"# {line}".rstrip())
    print("#")
    rows = []
    for path in sorted((root_path / "data" / "devices").glob("*.device")):
        cp = configparser.ConfigParser(interpolation=None, strict=False)
        cp.optionxform = str
        cp.read(path, encoding="utf-8")
        dev = cp["Device"]
        driver = dev.get("Driver", "").strip()
        drv = cp[f"Driver/{driver}"] if cp.has_section(f"Driver/{driver}") else {}
        dpi_min = dpi_max = dpi_step = ""
        if drv.get("DpiRange"):
            span, _, step = drv["DpiRange"].partition("@")
            lo, _, hi = span.partition(":")
            dpi_min, dpi_max, dpi_step = lo.strip(), hi.strip(), step.strip()
        elif drv.get("DpiList"):
            values = [int(v) for v in drv["DpiList"].split(";") if v.strip()]
            if values:
                dpi_min, dpi_max = str(min(values)), str(max(values))
        fields = [
            dev.get("DeviceType", "").strip(),
            driver,
            dev.get("Name", "").strip(),
            drv.get("Buttons", "").strip(),
            drv.get("Leds", "").strip(),
            dpi_min,
            dpi_max,
            dpi_step,
            "1" if drv.get("Wireless", "").strip() == "1" else "",
        ]
        for match in dev.get("DeviceMatch", "").split(";"):
            match = match.strip().lower()
            if match:
                rows.append("\t".join([match] + fields))
    print("\n".join(sorted(rows)))


if __name__ == "__main__":
    main(sys.argv[1])
