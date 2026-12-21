#!/usr/bin/env python3
"""Checks the generated hull (tools/hull.py) for leaks, face by face, as the game sees it.

A block's faces are all full. A wedge whose slope faces a+b (a, b: the two outside directions)
has full faces towards -a and -b, open faces towards a and b, and triangle faces on the third
axis with the solid corner at (-a, -b). Water passes between two voxels unless one of the two
faces is full, or both are triangles with the same solid corner. Water floods from the outside
through every face that does not seal; an interior (air) voxel it reaches is a leak.
Usage: python3 tools/watertight.py"""
import sys
from collections import deque
sys.path.insert(0, "tools")
import hull, engines

DIRS = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]


def face(cell, d):
    """('full',) / ('open',) / ('tri', corner) for the face of a skin cell towards d."""
    if cell == "block":
        return ("full",)
    a, b = cell
    if d in (a, b):
        return ("open",)
    if d == tuple(-v for v in a) or d == tuple(-v for v in b):
        return ("full",)
    return ("tri", tuple(sorted((a, b))))


def leaks(cells, holes=()):
    """(skin cell, air cell) pairs where water gets in. `holes` are enclosed pipes (full)."""
    cells = dict(cells)
    for h in holes:
        cells[h] = "block"
    lo = [min(k[i] for k in cells) - 1 for i in range(3)]
    hi = [max(k[i] for k in cells) + 1 for i in range(3)]

    def inside_box(p):
        return all(lo[i] <= p[i] <= hi[i] for i in range(3))

    def kind(p):
        if p in cells:
            return "skin"
        return "air" if hull.solid(*p) else "out"

    def seals(p, q, d):
        nd = tuple(-v for v in d)
        fp = face(cells[p], d) if p in cells else ("open",)
        fq = face(cells[q], nd) if q in cells else ("open",)
        if fp[0] == "full" or fq[0] == "full":
            return True
        return fp[0] == "tri" and fq[0] == "tri" and fp[1] == fq[1]

    start = tuple(lo)
    seen, queue, found = {start}, deque([start]), []
    while queue:
        p = queue.popleft()
        if p in cells and cells[p] == "block":
            continue
        for d in DIRS:
            q = (p[0] + d[0], p[1] + d[1], p[2] + d[2])
            if q in seen or not inside_box(q):
                continue
            if q in cells and cells[q] == "block":
                continue
            if seals(p, q, d):
                continue
            seen.add(q)
            if kind(q) == "air":
                found.append((p, q))
                continue
            queue.append(q)
    return found


def main():
    holes = set(engines.shaft_holes())
    cells = hull.build(holes)
    found = leaks(cells, holes)
    print(f"{len(found)} leaks")
    for p, q in found[:20]:
        print(f"  {cells.get(p, 'water')} at {p} -> air at {q}")


if __name__ == "__main__":
    main()
