#!/usr/bin/env python3
"""Per-tile obstacle masks for the Sea Chart addon, from the game's map geometry.

Each tile type's `<tile>_map_geometry.bin` holds the triangles of the game's map screen. Blocks
0 (land at sea level) and 7 (the shallowest water band) are obstacles; railway trestles draw as
land lines and so stay obstacles, as in the game's own ocean pathfinding (KNOWLEDGE.md
2026-12-21). A 50 m cell of a tile is an obstacle when any such triangle overlaps it (exact
triangle-square test, so a 10 m trestle line is never missed).

  world_masks.py            -> out/world_masks.json  {tile file: 400 bits, south row first}
"""
import json
import os
import pathlib
import struct
import sys

HERE = pathlib.Path(__file__).resolve().parent
PROJECT = HERE.parent
GAME = pathlib.Path(os.environ.get(
    "STORMWORKS_DIR", os.path.expanduser("~/.local/share/Steam/steamapps/common/Stormworks")))
N, CELL = 20, 50
OBSTACLE_BLOCKS = (0, 7)
SKIP = ("moon", "seabed", "test")


def blocks(path, count=11):
    data = path.read_bytes()
    o, out = 0, []
    for _ in range(count):
        n, = struct.unpack_from("<H", data, o)
        v = [struct.unpack_from("<3f", data, o + 2 + 12 * i) for i in range(n)]
        o += 2 + 12 * n
        m, = struct.unpack_from("<H", data, o)
        o += 2
        idx = struct.unpack_from("<%dH" % m, data, o)
        o += 2 * m
        out.append((v, [idx[i:i + 3] for i in range(0, m, 3)]))
    return out


def tri_box(t, x0, z0, x1, z1):
    """Exact overlap of triangle t (3 points) and the box [x0,x1]x[z0,z1] (separating axes)."""
    xs, zs = [p[0] for p in t], [p[1] for p in t]
    if max(xs) < x0 or min(xs) > x1 or max(zs) < z0 or min(zs) > z1:
        return False
    box = ((x0, z0), (x1, z0), (x1, z1), (x0, z1))
    for i in range(3):
        (ax, az), (bx, bz) = t[i], t[(i + 1) % 3]
        nx, nz = bz - az, ax - bx  # edge normal
        tp = [nx * p[0] + nz * p[1] for p in t]
        bp = [nx * p[0] + nz * p[1] for p in box]
        if max(tp) < min(bp) or min(tp) > max(bp):
            return False
    return True


def mask(path):
    bits = [0] * (N * N)
    b = blocks(path)
    for k in OBSTACLE_BLOCKS:
        v, tris = b[k]
        for tri in tris:
            t = [(v[i][0], v[i][2]) for i in tri]
            xs, zs = [p[0] for p in t], [p[1] for p in t]
            i0, i1 = max(0, int((min(xs) + 500) // CELL)), min(N - 1, int((max(xs) + 500) // CELL))
            j0, j1 = max(0, int((min(zs) + 500) // CELL)), min(N - 1, int((max(zs) + 500) // CELL))
            for j in range(j0, j1 + 1):
                for i in range(i0, i1 + 1):
                    if not bits[j * N + i] and tri_box(t, -500 + i * CELL, -500 + j * CELL,
                                                        -500 + (i + 1) * CELL, -500 + (j + 1) * CELL):
                        bits[j * N + i] = 1
    return bits


def main():
    tiles = GAME / "rom" / "data" / "tiles"
    out = {}
    for f in sorted(tiles.glob("*_map_geometry.bin")):
        name = f.name.replace("_map_geometry.bin", "")
        if name.startswith(SKIP):
            continue
        out["data/tiles/%s.xml" % name] = "".join(map(str, mask(f)))
    dest = PROJECT / "out" / "world_masks.json"
    dest.parent.mkdir(exist_ok=True)
    dest.write_text(json.dumps(out))
    full = sum(1 for s in out.values() if "0" not in s)
    empty = sum(1 for s in out.values() if "1" not in s)
    print(f"{dest.relative_to(PROJECT)}: {len(out)} tiles, {empty} open water, {full} all obstacle")


if __name__ == "__main__":
    main()
