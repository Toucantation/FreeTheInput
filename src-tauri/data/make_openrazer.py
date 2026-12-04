#!/usr/bin/env python3
"""Rebuilds openrazer.txt from an OpenRazer checkout's daemon device classes.

    git clone --depth 1 https://github.com/openrazer/openrazer.git /tmp/openrazer
    python3 src-tauri/data/make_openrazer.py /tmp/openrazer > src-tauri/data/openrazer.txt

One line per Razer product id, tab-separated:
product id (hex), type (keyboard or mouse), name, driver mode (1 if
OpenRazer switches it to Razer's "driver mode", as Synapse does: most
keyboards; it doesn't mean the keyboard has M-keys), max DPI (mice; empty if
unknown).
"""

import ast
import pathlib
import subprocess
import sys

FILES = {
    "keyboards.py": "keyboard",
    "mouse.py": "mouse",
}


def literal(node):
    try:
        return ast.literal_eval(node)
    except (ValueError, SyntaxError):
        return None


def main(root: str) -> None:
    root_path = pathlib.Path(root)
    hw = root_path / "daemon" / "openrazer_daemon" / "hardware"
    commit = subprocess.run(
        ["git", "-C", root, "log", "-1", "--format=%H %cs"],
        capture_output=True, text=True, check=False,
    ).stdout.strip()
    rows = {}
    for file, kind in FILES.items():
        tree = ast.parse((hw / file).read_text(encoding="utf-8"))
        classes = {c.name: c for c in tree.body if isinstance(c, ast.ClassDef)}

        def bases(name, seen=None):
            seen = seen or set()
            c = classes.get(name)
            if c is None or name in seen:
                return {name}
            seen.add(name)
            out = {name}
            for b in c.bases:
                if isinstance(b, ast.Name):
                    out |= bases(b.id, seen)
            return out

        for name, c in classes.items():
            attrs = {}
            for st in c.body:
                if isinstance(st, ast.Assign) and len(st.targets) == 1 and isinstance(st.targets[0], ast.Name):
                    attrs[st.targets[0].id] = literal(st.value)
            pid = attrs.get("USB_PID")
            vid = attrs.get("USB_VID", 0x1532)
            if not isinstance(pid, int) or vid != 0x1532:
                continue
            doc = (ast.get_docstring(c) or "").strip().splitlines()
            title = doc[0].strip() if doc else name
            for prefix in ("Class for the ", "Class for "):
                if title.startswith(prefix):
                    title = title[len(prefix):]
            title = title.rstrip(".").strip()
            if not title.lower().startswith("razer"):
                title = "Razer " + title
            macro = "1" if "_MacroKeyboard" in bases(name) else ""
            dpi = attrs.get("DPI_MAX")
            this_kind = kind
            # Laptops are listed with the keyboards; their keyboard is one.
            rows[pid] = "\t".join([
                f"{pid:04x}",
                this_kind,
                title,
                macro,
                str(dpi) if isinstance(dpi, int) else "",
            ])
    print("# Razer keyboards and mice known to OpenRazer (https://github.com/openrazer/openrazer),")
    print(f"# from its daemon's device classes at {commit or 'unknown commit'}.")
    print("# Rebuilt with make_openrazer.py. OpenRazer is licensed GPL-2.0-or-later;")
    print("# FreeTheInput (GPL-3.0-or-later) uses this list under that license.")
    print("# Columns: product id, type, name, driver mode, max DPI.")
    for pid in sorted(rows):
        print(rows[pid])


if __name__ == "__main__":
    main(sys.argv[1])
