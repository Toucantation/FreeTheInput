#!/usr/bin/env python3
"""Rebuilds steelseries.txt from a rivalcfg checkout (SteelSeries mice).

    git clone --depth 1 https://github.com/flozz/rivalcfg.git /tmp/rivalcfg
    python3 src-tauri/data/make_steelseries.py /tmp/rivalcfg > src-tauri/data/steelseries.txt

rivalcfg (WTFPL) describes each mouse as data: which USB interface takes
its commands, the command bytes and how a value is encoded. This keeps
what FreeTheInput uses (DPI presets and polling rate) and works out each
mouse's DPI encoding with rivalcfg's own functions, so the app only puts
bytes together. Nothing is saved to the mouse's memory.

Format (tab-separated; hex bytes joined with spaces, tables as
dpi:value,...):
  M  product id  interface  name                     (a mouse; then its lines)
  D  report  command  suffix  packet length  kind  preset  bytes  first preset
     max presets  count as bits (1/0)  table           (how DPI is sent)
  P  report  command  suffix  packet length  hz:value,...   (polling rate)
"""

import importlib
import pathlib
import subprocess
import sys
import types


def main(root: str) -> None:
    # rivalcfg imports the "hid" package to talk to devices; not needed here.
    sys.modules.setdefault("hid", types.ModuleType("hid"))
    sys.path.insert(0, root)
    usbhid = importlib.import_module("rivalcfg.usbhid")
    range_h = importlib.import_module("rivalcfg.handlers.range")
    range_choice_h = importlib.import_module("rivalcfg.handlers.range_choice")
    devices_dir = pathlib.Path(root) / "rivalcfg" / "devices"

    def report(info):
        return "feature" if info["report_type"] == usbhid.HID_REPORT_TYPE_FEATURE else "output"

    def table(info, kind):
        lo, hi, step = info["input_range"]
        out = []
        for dpi in range(lo, hi + 1, step):
            if kind == "range":
                value = range_h.process_range(info, dpi)
            else:
                value = range_choice_h.process_range_choice(info, dpi)
            out.append([dpi, value])
        return out

    models = []
    for path in sorted(devices_dir.glob("*.py")):
        if path.name == "__init__.py":
            continue
        module = importlib.import_module(f"rivalcfg.devices.{path.stem}")
        profile = getattr(module, "profile", None)
        if not profile:
            continue
        settings = profile.get("settings", {})
        dpi = []
        for name, info in sorted(settings.items()):
            if not name.startswith("sensitivity"):
                continue
            vt = info.get("value_type")
            entry = {
                "report": report(info),
                "command": list(info["command"]),
                "suffix": list(info.get("command_suffix", [])),
                "packetLength": info.get("packet_length", 0),
            }
            if vt in ("range", "range_choice"):
                # One preset per command (sensitivity1, sensitivity2, ...).
                digits = "".join(c for c in name if c.isdigit())
                entry.update(
                    kind="single",
                    preset=int(digits) - 1 if digits else 0,
                    length=info.get("range_length_byte", 1),
                    table=table(info, "range" if vt == "range" else "choice"),
                )
            elif vt in ("multidpi_range", "multidpi_range_choice", "multidpi_range_choice_xy"):
                kind = "multi"
                if vt == "multidpi_range_choice_xy":
                    kind = info["xy_mapping"]  # "xyxy" or "xxyy"
                entry.update(
                    kind=kind,
                    length=info["dpi_length_byte"],
                    firstPreset=info["first_preset"],
                    maxPresets=info["max_preset_count"],
                    countFlag=info.get("count_mode") == "flag",
                    table=table(info, "range" if vt == "multidpi_range" else "choice"),
                )
            else:
                continue
            dpi.append(entry)
        polling = None
        info = settings.get("polling_rate")
        if info and info.get("value_type") == "choice":
            choices = [[int(k), v] for k, v in info["choices"].items() if str(k).isdigit()]
            if choices:
                polling = {
                    "report": report(info),
                    "command": list(info["command"]),
                    "suffix": list(info.get("command_suffix", [])),
                    "packetLength": info.get("packet_length", 0),
                    "choices": sorted(choices),
                }
        if not dpi and not polling:
            continue
        for m in profile["models"]:
            models.append({
                "name": m["name"],
                "vendorId": m["vendor_id"],
                "productId": m["product_id"],
                "interface": m["endpoint"],
                "dpi": dpi,
                "polling": polling,
            })
    commit = subprocess.run(
        ["git", "-C", root, "log", "-1", "--format=%H %cs"],
        capture_output=True, text=True, check=False,
    ).stdout.strip()
    hexes = lambda b: " ".join(f"{x:02x}" for x in b)
    print("# SteelSeries mice from rivalcfg (https://github.com/flozz/rivalcfg, WTFPL),")
    print(f"# at {commit or 'unknown commit'}; rebuilt with make_steelseries.py (format there).")
    for m in models:
        if m["vendorId"] != 0x1038:
            continue
        print("\t".join(["M", f"{m['productId']:04x}", str(m["interface"]), m["name"]]))
        for d in m["dpi"]:
            print("\t".join([
                "D", d["report"], hexes(d["command"]), hexes(d["suffix"]), str(d["packetLength"]),
                d["kind"], str(d.get("preset", 0)), str(d["length"]), str(d.get("firstPreset", 0)),
                str(d.get("maxPresets", 1)), "1" if d.get("countFlag") else "0",
                ",".join(f"{a}:{b}" for a, b in d["table"]),
            ]))
        p = m["polling"]
        if p:
            print("\t".join([
                "P", p["report"], hexes(p["command"]), hexes(p["suffix"]), str(p["packetLength"]),
                ",".join(f"{a}:{b}" for a, b in p["choices"]),
            ]))


if __name__ == "__main__":
    main(sys.argv[1])
