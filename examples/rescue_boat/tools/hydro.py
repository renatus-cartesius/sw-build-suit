#!/usr/bin/env python3
"""Rough hydrostatics for the rescue boat: where it floats and how it trims.

Mass and centre of mass come from a built vehicle XML (part masses from the catalog) plus the
fuel (FUEL_KG at FUEL_AT); buoyancy from the hull's solid (tools/hull.py), 16 kg per voxel
below the waterline (0.25 m voxels, sea water). Finds the sinkage and trim at which the weight
and the centre of buoyancy match, then prints draft and freeboard at the bow, amidships and
the stern. Usage: python3 tools/hydro.py out/vehicles/Rescue_Boat.xml [fuel_kg]"""
import math, re, subprocess, sys, xml.etree.ElementTree as ET
sys.path.insert(0, "tools")
import hull

FUEL_AT = None  # filled from the tanks' positions in the XML


def mass_props(path, fuel):
    root = ET.parse(path).getroot()
    cache, tanks = {}, []
    tot = sx = sy = sz = 0.0
    for c in next(root.iter("body")).find("components"):
        d = c.get("d") or "01_block"
        if d not in cache:
            out = subprocess.run(["../../target/release/swb", "catalog", "show", d], capture_output=True, text=True).stdout
            g = re.search(r"mass ([0-9.]+)", out)
            cache[d] = float(g.group(1)) if g else 0.0
        vp = c.find("o/vp")
        p = [int(vp.get(k, 0)) if vp is not None else 0 for k in "xyz"]
        if d == "fluid_tank_large":
            tanks.append(p)
        w = cache[d]
        tot += w; sx += w * p[0]; sy += w * p[1]; sz += w * p[2]
    for p in tanks:
        w = fuel / len(tanks)
        tot += w; sx += w * p[0]; sy += w * (p[1] - 1); sz += w * p[2]
    return tot, sx / tot, sy / tot, sz / tot


def cells():
    return [(x, y, z) for z in range(hull.STERN, hull.BOW + 1) for y in range(-12, 6) for x in range(-9, 10)
            if hull.solid(x, y, z)]


def float_at(cs, h, t):
    """Displaced voxels under the plane y = h + t*z (t < 0: stern deeper, bow up), each with the
    fraction of it under water (a voxel spans y - 0.5 .. y + 0.5)."""
    out = []
    for x, y, z in cs:
        f = min(1.0, max(0.0, h + t * z - (y - 0.5)))
        if f > 0:
            out.append((x, y - 0.5 + f / 2, z, f))
    return out


def main():
    fuel = float(sys.argv[2]) if len(sys.argv) > 2 else 1200.0
    m, cx, cy, cz = mass_props(sys.argv[1], fuel)
    cs = cells()
    t = 0.0
    for _ in range(150):
        lo, hi = -12.0, 6.0
        for _ in range(150):
            h = (lo + hi) / 2
            if sum(c[3] for c in float_at(cs, h, t)) * 16 < m: lo = h
            else: hi = h
        sub = float_at(cs, h, t) or [(0, 0, cz, 1)]
        bz = sum(c[2] * c[3] for c in sub) / sum(c[3] for c in sub)
        t = max(-0.3, min(0.3, t - (bz - cz) * 0.002))  # buoyancy ahead of the weight: stern sinks
    print(f"mass {m:.0f} kg (fuel {fuel:.0f}), centre of mass x {cx:.2f} y {cy:.2f} z {cz:.2f} voxels")
    print(f"trim {-math.degrees(math.atan(t)):.1f} deg bow up; waterline y = {h:.2f} + {t:.3f}*z")
    # Initial roll stability: GM = KB + BM - KG (voxels), BM from the waterplane's inertia.
    sub = float_at(cs, h, t)
    vol = sum(c[3] for c in sub)
    kb = sum(c[1] * c[3] for c in sub) / vol
    plane = [(x, z) for x, yc, z, f in sub if f < 1]  # voxels the waterline passes through
    bm = sum(x * x + 1 / 12 for x, z in plane) / vol
    gm = kb + bm - cy
    print(f"roll: KB {kb:.2f}, BM {bm:.2f}, KG {cy:.2f} -> GM {gm:.2f} voxels ({gm / 4:.2f} m)")
    for name, z in (("stern", hull.STERN), ("engines", -18), ("midships", 0), ("bow", 20)):
        wl = h + t * z
        print(f"  {name:9} z={z:4}: water at y={wl:5.2f}, freeboard to deck {hull.deck(z) + 0.5 - wl:5.2f} voxels")


if __name__ == "__main__":
    main()
