#!/usr/bin/env python3
"""Write the Sea Chart addon (addon/playlist.xml, addon/script.lua).

The script is tools/sea_chart.lua (chart and planner), tools/sea_chart_link.lua (the link to the
boats), and MASKS: every tile type's 50 m obstacle mask from tools/world_masks.py, run-length
coded. Run tools/world_masks.py first (it needs the game install).
"""
import json
import pathlib

HERE = pathlib.Path(__file__).resolve().parent
PROJECT = HERE.parent
ADDON = PROJECT / "addon"
NAME = "Sea Chart"


def encode(bits):
    runs, cur, n = [], "0", 0
    for c in bits:
        if c == cur:
            n += 1
        else:
            runs.append(n)
            cur, n = c, 1
    runs.append(n)
    out = []
    for r in runs:
        while r >= 90:
            out.append(90)
            r -= 90
        out.append(r)
    return "".join(chr(v + 35 + (v >= 57)) for v in out)


def masks_lua():
    masks = json.loads((PROJECT / "out" / "world_masks.json").read_text())
    lines = ["MASKS = {"]
    for name, bits in sorted(masks.items()):
        lines.append('["%s"]="%s",' % (name, encode(bits)))
    lines.append("}")
    return "\n".join(lines) + "\n"


def main():
    ADDON.mkdir(exist_ok=True)
    script = ("-- Sea Chart addon, written by examples/rescue_boat/tools/build_addon.py.\n"
              + masks_lua()
              + (HERE / "sea_chart.lua").read_text()
              + (HERE / "sea_chart_link.lua").read_text())
    (ADDON / "script.lua").write_text(script)
    (ADDON / "playlist.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<playlist folder_path="data/missions/sea_chart" file_store="4" name="{NAME}">\n'
        '\t<locations location_id_counter="1" component_id_counter="1">\n'
        '\t\t<locations/>\n'
        '\t</locations>\n'
        '</playlist>\n')
    print(f"addon/script.lua: {len(script)} characters")


if __name__ == "__main__":
    main()
