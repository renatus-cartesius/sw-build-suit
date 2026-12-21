#!/usr/bin/env python3
"""Career-mode cost of a built vehicle: each part's `value` from the game's definitions
(game-data/, not in the repository). Usage: python3 tools/cost.py out/vehicles/Rescue_Boat.xml"""
import collections, re, sys, xml.etree.ElementTree as ET

D = "../../game-data/Stormworks/rom/data/definitions/"
root = ET.parse(sys.argv[1]).getroot()
count = collections.Counter((c.get("d") or "01_block") for c in next(root.iter("body")).find("components"))
total, rows = 0.0, []
for d, n in count.items():
    try:
        v = float(re.search(r'\bvalue="([0-9.]+)"', open(D + d + ".xml", errors="ignore").read()).group(1))
    except (OSError, AttributeError):
        v = 0.0
    total += v * n
    rows.append((v * n, d, n))
print(f"total ${total:,.0f}")
for v, d, n in sorted(rows, reverse=True)[:10]:
    print(f"  ${v:8,.0f}  {n:5} x {d}")
