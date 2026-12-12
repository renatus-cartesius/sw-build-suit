"""Command line:

  python -m stormsim run VEHICLE [--seconds 60] [--lever 40] [--lua FILE] [--prop kd_alt=1]
                                 [--html replay.html] [--csv out.csv]
  python -m stormsim replay --log flight_log.csv --vehicle VEHICLE [--with-sim] [--seconds 60] [--html replay.html]
  python -m stormsim live VEHICLE [--lever 40] [--lua FILE] [--prop k=v] [--port 8770]
  python -m stormsim calibrate VEHICLE LOG [LOG ...] [--out params.json]

VEHICLE is a path or a name from the game's vehicle folder (e.g. bird1_log_v2).
Physics settings are read from params.json in the current folder when present.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import warnings

import numpy as np

from .physics import Params
from .sim import Simulation, write_rows

VEHICLE_DIR = os.path.expandvars(r"%APPDATA%\Stormworks\data\vehicles")


def vehicle_path(name: str) -> str:
    if os.path.exists(name):
        return name
    p = os.path.join(VEHICLE_DIR, name if name.endswith(".xml") else name + ".xml")
    if not os.path.exists(p):
        sys.exit(f"vehicle not found: {name}")
    return p


def load_params(path: str | None) -> Params:
    path = path or ("params.json" if os.path.exists("params.json") else None)
    if not path:
        print("no params.json: using uncalibrated defaults")
        return Params(ground_alt=16.765)
    return Params.from_dict(json.load(open(path)))


def make_sim(args) -> Simulation:
    props = {}
    for item in args.prop or []:
        k, v = item.split("=", 1)
        props[k] = float(v)
    lua = open(args.lua).read() if args.lua else None
    sim = Simulation(vehicle_path(args.vehicle), load_params(args.params), lua_override=lua, property_overrides=props)
    if args.lever is not None:
        for c in sim.lever_value:
            sim.lever_value[c] = args.lever
    return sim


def summary(rows):
    h = np.array([r["height"] for r in rows])
    tilt = np.array([r["tilt_deg"] for r in rows])
    t = np.array([r["t"] for r in rows])
    flip = t[np.argmax(tilt > 60)] if (tilt > 60).any() else None
    late = t > t[-1] / 2
    print(f"height: mean {h.mean():.2f} m, sd {h.std():.2f}, max {h.max():.2f}; second half sd {h[late].std():.2f}")
    print(f"tilt: max {tilt.max():.1f} deg" + (f", FLIPPED at {flip:.1f} s" if flip is not None else ""))


def main(argv=None):
    ap = argparse.ArgumentParser(prog="stormsim", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def common(p):
        p.add_argument("vehicle")
        p.add_argument("--params")
        p.add_argument("--lever", type=float, help="start value for throttle levers")
        p.add_argument("--lua", help="replace the microcontroller's Lua script with this file")
        p.add_argument("--prop", action="append", help="override a microcontroller property, name=value")

    p = sub.add_parser("run", help="simulate and write results")
    common(p)
    p.add_argument("--seconds", type=float, default=60)
    p.add_argument("--html", help="write a 3D replay page")
    p.add_argument("--csv", help="write the state every 0.1 s")

    p = sub.add_parser("replay", help="3D replay of a real flight log")
    p.add_argument("--log", required=True)
    p.add_argument("--vehicle", required=True)
    p.add_argument("--params")
    p.add_argument("--with-sim", action="store_true", help="overlay the simulator flying the same vehicle")
    p.add_argument("--html", default="replay.html")
    p.add_argument("--seconds", type=float, help="only the first N seconds of the log")
    p.add_argument("--lever", type=float)
    p.add_argument("--lua")
    p.add_argument("--prop", action="append")

    p = sub.add_parser("live", help="fly the simulator in the browser")
    common(p)
    p.add_argument("--port", type=int, default=8770)

    p = sub.add_parser("calibrate", help="fit physics to flight logs")
    p.add_argument("vehicle")
    p.add_argument("logs", nargs="+")
    p.add_argument("--out", default="params.json")

    a = ap.parse_args(argv)
    warnings.simplefilter("ignore", category=UserWarning) if a.cmd != "calibrate" else None

    if a.cmd == "run":
        from .viewer import Recorder, write_replay
        sim = make_sim(a)
        rec, rows, frames = Recorder(sim), [], []
        frames.append(rec.frame())
        for _ in range(int(a.seconds * 60)):
            sim.tick()
            if sim.tick_count % 2 == 0:
                frames.append(rec.frame())
            if sim.tick_count % 6 == 0:
                rows.append(sim.state_row())
        summary(rows)
        if a.csv:
            write_rows(a.csv, rows)
            print("wrote", a.csv)
        for path in sim.write_http_logs(".", "sim"):
            print("wrote", path, "(what the script sent over HTTP)")
        if a.html:
            write_replay(a.html, [dict(name=f"sim: {os.path.basename(a.vehicle)}", sim=sim, frames=frames)])
            print("wrote", a.html)
    elif a.cmd == "replay":
        from .viewer import frames_from_log, record_sim, write_replay
        p = load_params(a.params)
        sim = Simulation(vehicle_path(a.vehicle), p)
        log_frames = frames_from_log(a.log, sim, seconds=a.seconds)
        runs = [dict(name=f"game: {os.path.basename(a.log)}", sim=sim, frames=log_frames)]
        if a.with_sim:
            a.vehicle = vehicle_path(a.vehicle)
            a.params = a.params
            s2 = make_sim(a)
            runs.append(dict(name="simulator", sim=s2, frames=record_sim(s2, log_frames[-1][0])))
        write_replay(a.html, runs)
        print("wrote", a.html)
    elif a.cmd == "live":
        from .viewer import serve_live
        serve_live(lambda: make_sim(a), os.path.basename(a.vehicle), a.port)
    elif a.cmd == "calibrate":
        from .calibrate import calibrate
        calibrate(vehicle_path(a.vehicle), a.logs, out_json=a.out)


if __name__ == "__main__":
    main()
