"""Offline build-81 takeoff check. Run from anywhere with python3 -B tools/replay_medium.py."""
import argparse
import csv
import json
import math
from pathlib import Path
import statistics
import subprocess
import tempfile
from urllib.parse import parse_qs

import bench

ROOT = bench.ROOT
FIXTURE = Path(__file__).parent / "replay/medium81.csv"
WINDOW = 66


def run(*args, data=None):
    return subprocess.run(args, cwd=ROOT, input=data, text=True, check=True, stdout=subprocess.PIPE).stdout


def simulate(xml, manifest, rows, measured=False):
    # These are observed seat outputs, not key presses. AD is absent from layout 44.
    frames = []
    for r in rows:
        seat = {"pilot.axis_1": r["lr"], "pilot.axis_2": r["ws"], "pilot.axis_4": r["ud"]}
        frame = {"tick": int(r["tick"]), "controls": seat}
        if measured:
            frame["shafts"] = {f"aircraft_propeller_{i}": r["rps_"+corner]
                               for i, corner in enumerate(bench.CORNERS, 1)}
        frames.append(json.dumps(frame))
    stream = "\n".join(frames) + "\n"
    raw = run(ROOT / "target/release/examples/replay_controls", xml, manifest, data=stream)
    samples = {}
    names = None
    for line in raw.splitlines():
        for _, _, req in json.loads(line)["http"]:
            if not req.startswith("/log_cargo?"):
                continue
            query = parse_qs(req.partition("?")[2])
            if "c" in query:
                names = query["c"][0].split(",")
            if not names:
                raise ValueError("Missing logger schema")
            sample = dict(zip(names, map(float, query["d"][0].split(",")), strict=True))
            if not all(map(math.isfinite, sample.values())):
                raise ValueError("Non-finite telemetry")
            samples[int(sample["tick"])] = sample
    return list(samples.values())


def onset(rows, key, threshold):
    return next(i for i, r in enumerate(rows) if r[key] > threshold)


def metrics(rows):
    start = onset(rows, "ud", 0.1)
    shaft = onset(rows, "rps_lf", 0.1)
    throttle = onset(rows, "t_lf", 0.5)
    # First 6.5 s after crossing the takeoff threshold, before ground impact.
    flight = rows[start:start+WINDOW]
    if len(flight) != WINDOW:
        raise ValueError("Incomplete flight window")
    def split(r):
        return (r["rps_lf"] + r["rps_lr"] - r["rps_rf"] - r["rps_rr"]) / 2
    return {
        "gas_delay_s": (throttle-start)/10,
        "lf_rps_0.2s": rows[shaft+1]["rps_lf"],
        "peak_roll_deg": max(abs(r["tilt_x"])*360 for r in flight),
        "peak_pitch_deg": max(abs(r["tilt_z"])*360 for r in flight),
        "late_split_rps": statistics.mean(split(r) for r in flight[-10:]),
        "motor_lf_peak": max(r["motor_lf"] for r in flight),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--csv", type=Path, help="Aligned game and local logger output")
    parser.add_argument("--check", action="store_true", help="Fail when the known rollover is missed")
    args = parser.parse_args()
    with FIXTURE.open() as f:
        game = [{k: float(v) for k,v in row.items()} for row in csv.DictReader(f)]
    if any(b["tick"]-a["tick"] != 6 for a,b in zip(game, game[1:])) or any(r["boost"] for r in game):
        raise ValueError("Expected uninterrupted 10 Hz unloaded telemetry")
    run("cargo", "build", "--release", "--bin", "swb")
    run("cargo", "build", "--release", "-p", "swb-server", "--example", "replay_controls")
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        src, _ = bench.generate(base, "Medium")
        run(ROOT/"target/release/swb", "build", src, "-o", base/"out")
        xml = base/"out/vehicles/Cargo_Medium.xml"
        manifest = base/"swb.toml"
        config = manifest.read_text()
        local = simulate(xml, manifest, game)
        measured = simulate(xml, manifest, game, measured=True)
        # One-factor sensitivity check, not a fit to the rollover.
        manifest.write_text(config.replace("prop_accel = 18.0", "prop_accel = 37.5"))
        fast = simulate(xml, manifest, game)
        manifest.write_text(config.split("[sim.propeller]")[0])
        legacy = simulate(xml, manifest, game)
    if args.csv:
        with args.csv.open("w") as f:
            writer = csv.writer(f)
            keys = list(game[0])
            writer.writerow(["seconds"]+[p+"_"+k for p in ("game","local") for k in keys])
            a,b = (onset(s, "ud", 0.1) for s in (game,local))
            for i in range(WINDOW):
                writer.writerow([i/10]+[r[k] for r in (game[a+i],local[b+i]) for k in keys])
    reports = {}
    for name, rows in [("game",game),("local",local),("fast",fast),("measured",measured),("defaults",legacy)]:
        try:
            reports[name] = metrics(rows)
        except StopIteration:
            print(name, "missing takeoff or shaft response")
            if name in ("local","game"):
                raise
    print(f"{'metric':20}" + "".join(f"{n:>12}" for n in reports))
    for k in reports["game"]:
        print(f"{k:20}" + "".join(f"{r[k]:12.3f}" for r in reports.values()))
    if reports["local"]["motor_lf_peak"] <= 0:
        raise SystemExit("Missing upstream meter response")
    if args.check and reports["local"]["peak_roll_deg"] < 30 <= reports["game"]["peak_roll_deg"]:
        raise SystemExit("Mismatch: local simulation missed the recorded roll beyond 30 degrees")


if __name__ == "__main__":
    main()
