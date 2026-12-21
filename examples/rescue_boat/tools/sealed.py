#!/usr/bin/env python3
"""Counts the voxels of air sealed inside a built vehicle's hull: flood-fills from outside the
bounding box through every voxel that is not a block, wedge, weight block or enclosed pipe.
Usage: tools/sealed.py out/build/vehicles/<name>.xml"""
import sys, xml.etree.ElementTree as ET
from collections import deque
SEAL = {None, "01_block", "02_wedge", "01_block_weight", "trans_block_straight", "trans_block_angle"}
occ = set()
for c in ET.parse(sys.argv[1]).getroot().iter("c"):
    if c.get("d") not in SEAL:
        continue
    vp = c.find("o/vp")
    g = (lambda k: int(vp.get(k, 0))) if vp is not None else (lambda k: 0)
    occ.add((g("x"), g("y"), g("z")))
lo = tuple(min(v[i] for v in occ) - 1 for i in range(3))
hi = tuple(max(v[i] for v in occ) + 1 for i in range(3))
seen, q = {lo}, deque([lo])
while q:
    v = q.popleft()
    for d in ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)):
        n = (v[0] + d[0], v[1] + d[1], v[2] + d[2])
        if all(lo[i] <= n[i] <= hi[i] for i in range(3)) and n not in occ and n not in seen:
            seen.add(n)
            q.append(n)
total = 1
for i in range(3):
    total *= hi[i] - lo[i] + 1
print(f"sealed air voxels: {total - len(seen) - len(occ)}, hull voxels: {len(occ)}")
