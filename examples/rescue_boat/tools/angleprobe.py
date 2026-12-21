#!/usr/bin/env python3
"""Finds the orientations of a Pipe Angle (trans_angle) that join two directions out of its voxel.
Usage: python3 tools/angleprobe.py -y -x  (prints the first orientation that works)
Each end is a Small Generator whose RPS node faces back into the angle."""
import itertools, os, subprocess, sys

S = "../../target/release/swb"
TMP = "out/angleprobe"
DIRS = ["+x", "-x", "+y", "-y", "+z", "-z"]
VEC = {"+x": (1, 0, 0), "-x": (-1, 0, 0), "+y": (0, 1, 0), "-y": (0, -1, 0), "+z": (0, 0, 1), "-z": (0, 0, -1)}


def gen(d):
    # A generator's RPS node faces its local -y: put local +y along d so the node faces back.
    x, y, z = VEC[d]
    f = "+z" if d[1] != "z" else "+x"
    return f"generator_small at ({x}, {y}, {z}) facing {f} up {d}"


def works(a, b, o):
    body = f"trans_angle at (0, 0, 0) {o}\n {gen(a)}\n {gen(b)}"
    open(f"{TMP}/p.swbl", "w").write('vehicle "p" {\n ' + body + "\n}\n")
    subprocess.run([S, "build", f"{TMP}/p.swbl", "-o", TMP], capture_output=True)
    out = subprocess.run([S, "inspect", "--pipes", f"{TMP}/vehicles/p.xml"], capture_output=True, text=True).stdout
    return any(n.count("generator_small@") == 2 for n in out.split("power network")[1:])


os.makedirs(TMP, exist_ok=True)
a, b = sys.argv[1], sys.argv[2]
for f, u in itertools.product(DIRS, DIRS):
    if f[1] != u[1] and works(a, b, f"facing {f} up {u}"):
        print(f"facing {f} up {u}")
        break
else:
    print("none")
