#!/usr/bin/env python3
"""Finds the facing/up orientations of a pipe part that join two power nodes (how the shafts were
laid out). Compiles a small probe vehicle for every orientation and prints those whose power
network holds both ends. Run from the project folder: python3 tools/pipeprobe.py
Edit PROBES for other joints; `{o}` is replaced by the orientation under test."""
import itertools, os, subprocess

S = "../../target/release/swb"
TMP = "out/pipeprobe"
DIRS = ["+x", "-x", "+y", "-y", "+z", "-z"]

# (label, probe body, first end, second end): gearbox 1x1 nodes face along its local y.
PROBES = [
    ("straight pipe, vertical",
     "a = modular_engine_gearbox_1x1 at (0, 2, 0)\n trans_straight at (0, 1, 0) {o}\n"
     " trans_straight at (0, 0, 0) {o}\n b = modular_engine_gearbox_1x1 at (0, -1, 0)",
     "@[0, 2, 0] RPS A", "@[0, -1, 0] RPS B"),
    ("angle from +z down to -y",
     "a = modular_engine_gearbox_1x1 at (0, 0, 1) facing +y up -z\n trans_angle at (0, 0, 0) {o}\n"
     " b = modular_engine_gearbox_1x1 at (0, -1, 0)",
     "@[0, 0, 1] RPS B", "@[0, -1, 0] RPS B"),
    ("angle from +y to +x",
     "a = modular_engine_gearbox_1x1 at (0, 1, 0)\n trans_angle at (0, 0, 0) {o}\n"
     " b = modular_engine_gearbox_1x1 at (1, 0, 0) facing +z up +x",
     "@[0, 1, 0] RPS A", "@[1, 0, 0] RPS A"),
    ("angle from -x to -z",
     "a = modular_engine_gearbox_1x1 at (-1, 0, 0) facing +z up +x\n trans_angle at (0, 0, 0) {o}\n"
     " b = modular_engine_gearbox_1x1 at (0, 0, -1) facing +y up -z",
     "@[-1, 0, 0] RPS B", "@[0, 0, -1] RPS A"),
]


def networks(body):
    with open(f"{TMP}/p.swbl", "w") as f:
        f.write('vehicle "p" {\n ' + body + "\n}\n")
    subprocess.run([S, "build", f"{TMP}/p.swbl", "-o", TMP], capture_output=True)
    out = subprocess.run([S, "inspect", "--pipes", f"{TMP}/vehicles/p.xml"], capture_output=True, text=True).stdout
    return out.split("power network")[1:]


os.makedirs(TMP, exist_ok=True)
for label, body, a, b in PROBES:
    found = []
    for f, u in itertools.product(DIRS, DIRS):
        if f[1] != u[1] and any(a in n and b in n for n in networks(body.format(o=f"facing {f} up {u}"))):
            found.append(f"facing {f} up {u}")
    print(f"{label}: {', '.join(found[:3]) or 'none'}")
