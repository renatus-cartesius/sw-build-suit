#!/usr/bin/env python3
"""Build the stored water chart for the Planner chip from the game's own map geometry.

  build_chart.py extract   game files -> charts/donkk5103.txt (100 m water cells)
                                       charts/donkk5103_land.txt (50 m land, for tests)
  build_chart.py pack      charts/donkk5103.txt + tools/chart_planner.lua.tmpl -> lua/planner.lua

Source data (extract only; needs the Stormworks install):
- charts/tiles5103.json: the named tiles around Isle of Donkk on seed 5103, read from the game
  with server.getTile/getTileTransform. All sit on 1000 m centres without rotation.
- rom/data/tiles/<tile>_map_geometry.bin: the triangles the game's map screen draws. Block 0 is
  land at sea level (it covers every tree in the tile's instances), blocks 7-10 are the shallow
  water bands, 7 the shallowest. Land and band 7 are obstacles; railway trestles show as land
  lines and stay blocked, as in the game's own ocean pathfinding.

A 100 m chart cell is water when no obstacle lies within 50 m of it. The border is blocked.
"""
import json
import re
import math
import os
import pathlib
import struct
import sys

HERE = pathlib.Path(__file__).resolve().parent
PROJECT = HERE.parent
GAME = pathlib.Path(os.environ.get(
    "STORMWORKS_DIR", os.path.expanduser("~/.local/share/Steam/steamapps/common/Stormworks")))
TILES = PROJECT / "charts" / "tiles5103.json"
CHART = PROJECT / "charts" / "donkk5103.txt"
LAND = PROJECT / "charts" / "donkk5103_land.txt"
TEMPLATE = HERE / "chart_planner.lua.tmpl"
OUT_LUA = PROJECT / "lua" / "planner.lua"

X0, Z0, CELL, W, H = -25500, -10500, 100, 160, 120  # chart: x -25.5..-9.5 km, y -10.5..+1.5 km
FINE, MARGIN = 50, 50
OBSTACLE_BLOCKS = (0, 7)
# Short names in the packed chip; the template keeps readable ones.
RENAME = {"cell": "cl", "ctr": "ct", "clr": "ok", "snap": "sn", "route": "rt", "wall": "wl", "step": "st", "job": "jb", "len": "le"}


def geometry_blocks(path, count=11):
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


def raster(grid, tri, res, w, h):
    xs = [p[0] for p in tri]
    zs = [p[1] for p in tri]
    i0, i1 = max(0, math.floor((min(xs) - X0) / res)), min(w - 1, math.floor((max(xs) - X0) / res))
    j0, j1 = max(0, math.floor((min(zs) - Z0) / res)), min(h - 1, math.floor((max(zs) - Z0) / res))
    (x1, z1), (x2, z2), (x3, z3) = tri

    def inside(x, z):
        d1 = (x - x2) * (z1 - z2) - (x1 - x2) * (z - z2)
        d2 = (x - x3) * (z2 - z3) - (x2 - x3) * (z - z3)
        d3 = (x - x1) * (z3 - z1) - (x3 - x1) * (z - z1)
        return not ((d1 < 0 or d2 < 0 or d3 < 0) and (d1 > 0 or d2 > 0 or d3 > 0))

    for j in range(j0, j1 + 1):
        for i in range(i0, i1 + 1):
            if grid[j][i]:
                continue
            ax, az = X0 + i * res, Z0 + j * res
            hit = any(inside(ax + sx * res, az + sz * res)
                      for sx in (0.05, 0.35, 0.65, 0.95) for sz in (0.05, 0.35, 0.65, 0.95))
            hit = hit or any(ax <= x < ax + res and az <= z < az + res for x, z in tri)
            if hit:
                grid[j][i] = 1


def extract():
    tiles = json.loads(TILES.read_text())["tiles"]
    w, h = W * CELL // FINE, H * CELL // FINE
    land = [[0] * w for _ in range(h)]
    for t in tiles:
        geo = GAME / "rom" / t["file"].replace(".xml", "_map_geometry.bin")
        blocks = geometry_blocks(geo)
        for b in OBSTACLE_BLOCKS:
            v, tris = blocks[b]
            for a, b2, c in tris:
                raster(land, [(v[k][0] + t["x"], v[k][2] + t["y"]) for k in (a, b2, c)], FINE, w, h)
    k, m = CELL // FINE, MARGIN // FINE
    water = [[0] * W for _ in range(H)]
    for j in range(1, H - 1):
        for i in range(1, W - 1):
            water[j][i] = int(not any(
                land[jj][ii]
                for jj in range(max(0, j * k - m), min(h, (j + 1) * k + m))
                for ii in range(max(0, i * k - m), min(w, (i + 1) * k + m))))
    head = (f"# Water chart, seed 5103 around Isle of Donkk; tools/build_chart.py extract.\n"
            f"# x0={X0} y0={Z0} cell={CELL} w={W} h={H}; first line is the south row (GPS y = y0).\n"
            f"# '.' water at least {MARGIN} m from land and the shallowest band, '#' blocked.\n")
    CHART.write_text(head + "".join("".join(".#"[1 - c] for c in row) + "\n" for row in water))
    LAND.write_text(f"# Land and shallow band, {FINE} m cells, x0={X0} y0={Z0} w={w} h={h}; south row first.\n"
                    + "".join("".join(".#"[c] for c in row) + "\n" for row in land))
    print(f"{CHART.name}: {sum(map(sum, water))} water cells of {W * H}")


def read_chart():
    rows = [l.strip() for l in CHART.read_text().splitlines() if l and not l.startswith("# ")]
    assert len(rows) == H and all(len(r) == W for r in rows), "chart size"
    return [c == "." for r in rows for c in r]


def encode(cells):
    """Runs of alternating water/blocked, starting with water. One character per run of 0-89;
    90 adds 90 cells without switching. Characters are bytes 35-126 without the backslash."""
    runs, cur, n = [], True, 0
    for c in cells:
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


def pack():
    data = encode(read_chart())
    src = TEMPLATE.read_text()
    lines = [l for l in src.splitlines() if not l.lstrip().startswith("--")]
    code = "\n".join(l.strip() for l in lines if l.strip())
    code = code.replace("@CHART@", data).replace("@X0@", str(X0)).replace("@Y0@", str(Z0)) \
        .replace("@W@", str(W)).replace("@H@", str(H)).replace("@C@", str(CELL))
    for long, short in RENAME.items():
        code = re.sub(r"\b%s\b" % long, short, code)
    header = "-- tools/build_chart.py\n"
    out = header + code + "\n"
    OUT_LUA.write_text(out)
    print(f"{OUT_LUA.relative_to(PROJECT)}: {len(out)} characters (chart {len(data)})")
    if len(out) > 4096:
        sys.exit("planner.lua is over 4096 characters")


if __name__ == "__main__":
    {"extract": extract, "pack": pack}[sys.argv[1] if len(sys.argv) > 1 else "pack"]()
