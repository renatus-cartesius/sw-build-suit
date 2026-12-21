#!/usr/bin/env python3
"""Generates the hull of src/rescue_boat.swbl (between the BEGIN HULL / END HULL markers).

The hull is described as a solid: for each station z a half-beam B(z), a chine height and a deck
height. Below the chine a 45-degree chamfer runs down to a flat bottom KW voxels each side of
the centre line. Only the skin is built (one voxel thick; the inside is sealed air, which is
what floats a boat in the game). Every skin voxel with exactly two outside neighbours on
different axes is a wedge sloping between them, so steps along the chines, the bow and the
sheer become smooth slopes, as the game's starter boat is built. A wedge whose open triangle
side would face the air inside floods the hull in game: those become blocks (checked face by
face by tools/watertight.py).

Wedge orientation (02_wedge): solid on its local -y and +z faces; its slope faces local +y and
-z. A slope facing a+b is `up a`, `facing -b`. (Checked against starter_boat's V-bottom:
`facing +y up -x` slopes down and outwards on the left.)

Usage: python3 tools/hull.py            (rewrites the hull section in place)
       python3 tools/hull.py --print    (prints it)"""
import math, sys

STERN, BOW = -26, 27          # transom and stem (voxels along z)
B_MID = 7                     # half-beam amidships: 15 voxels, 3.75 m
KW = 5                        # flat bottom: |x| <= KW
TAPER = 9                     # the bow taper starts here
DECK, CHINE = 0, -5           # deck and chine heights amidships

WHITE, STRIPE, BOTTOM, DECKC = "#E8E8E8", "#FF7F27", "#B42819", "#6E6E6E"


def half_beam(z):
    if z <= TAPER:
        return float(B_MID)
    t = (z - TAPER) / (BOW - TAPER)
    return B_MID * math.sqrt(max(0.0, 1 - t ** 1.8))


def deck(z):
    # sheer: the deck rises towards the bow
    return DECK + (0 if z <= TAPER else round(3 * ((z - TAPER) / (BOW - TAPER)) ** 2))


def chine(z):
    # the bottom rises towards the bow (the forefoot)
    return CHINE + (0 if z <= TAPER else round(4 * ((z - TAPER) / (BOW - TAPER)) ** 1.5))


def solid(x, y, z):
    if z < STERN or z > BOW:
        return False
    b = round(half_beam(z))
    if b < 1 or y > deck(z):
        return False
    c = chine(z)
    keel = c - max(0, b - KW)
    if y < keel:
        return False
    w = b if y >= c else b - (c - y)
    return abs(x) <= w


def build(holes=()):
    cells = {}
    rng = range(-B_MID - 1, B_MID + 2)
    for z in range(STERN, BOW + 1):
        for y in range(CHINE - B_MID - 2, DECK + 5):
            for x in rng:
                if not solid(x, y, z) or (x, y, z) in holes:
                    continue
                out = [d for d in ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))
                       if not solid(x + d[0], y + d[1], z + d[2])]
                if not out:
                    continue  # inside: sealed air
                shape = "block"
                if len(out) == 2:
                    a, b = out
                    if sum(abs(p + q) for p, q in zip(a, b)) == 2:  # two different axes
                        shape = (a, b)
                cells[(x, y, z)] = shape
    # A wedge whose open side faces the air inside lets the sea in (where the bottom steps up
    # towards the bow): make those blocks until tools/watertight.py finds no leak.
    import watertight
    while True:
        found = watertight.leaks(cells, holes)
        if not found:
            return cells
        fixable = [p for p, _ in found if p in cells and cells[p] != "block"]
        if not fixable:
            raise SystemExit(f"hull leaks where no wedge can be filled: {found[:5]}")
        for p in fixable:
            cells[p] = "block"


def axis(d):
    return {(1, 0, 0): "+x", (-1, 0, 0): "-x", (0, 1, 0): "+y", (0, -1, 0): "-y", (0, 0, 1): "+z", (0, 0, -1): "-z"}[d]


def paint(x, y, z):
    if y == deck(z) and abs(x) < round(half_beam(z)):
        return DECKC
    if y <= chine(z) - 1:
        return BOTTOM
    if y == chine(z):
        return STRIPE
    return WHITE


def text(cells):
    lines = []
    blocks = sorted(k for k, v in cells.items() if v == "block")
    # runs of blocks along x with one paint
    seen = set()
    for (x, y, z) in blocks:
        if (x, y, z) in seen:
            continue
        p = paint(x, y, z)
        x2 = x
        while (x2 + 1, y, z) in cells and cells[(x2 + 1, y, z)] == "block" and paint(x2 + 1, y, z) == p:
            x2 += 1
        for xi in range(x, x2 + 1):
            seen.add((xi, y, z))
        if x2 == x:
            lines.append(f"    block at ({x}, {y}, {z}) paint {p}")
        else:
            lines.append(f"    fill block from ({x}, {y}, {z}) to ({x2}, {y}, {z}) paint {p}")
    for (x, y, z), s in sorted(cells.items()):
        if s == "block":
            continue
        a, b = s
        # slope faces a+b: up a, facing -b (if that is vertical-up, swap so `up` is not +-y with facing +-y)
        up, facing = a, tuple(-v for v in b)
        lines.append(f"    02_wedge at ({x}, {y}, {z}) facing {axis(facing)} up {axis(up)} paint {paint(x, y, z)}")
    return "\n".join(lines)


def main():
    sys.path.insert(0, "tools")
    import engines
    cells = build(set(engines.shaft_holes()))
    body = text(cells)
    n_w = sum(1 for v in cells.values() if v != "block")
    head = (f"    // ---- BEGIN HULL (generated by tools/hull.py: {len(cells)} skin voxels, {n_w} wedges; "
            f"do not edit by hand)")
    section = head + "\n" + body + "\n    // ---- END HULL"
    if "--print" in sys.argv:
        print(section)
        return
    path = "src/rescue_boat.swbl"
    src = open(path).read()
    a = src.index("    // ---- BEGIN HULL")
    b = src.index("    // ---- END HULL") + len("    // ---- END HULL")
    open(path, "w").write(src[:a] + section + src[b:])
    print(f"hull: {len(cells)} skin voxels, {n_w} wedges")


if __name__ == "__main__":
    main()
