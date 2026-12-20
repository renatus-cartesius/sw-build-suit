"""Generate Cargo Cal, replay hotkey 4 and compare with /api/telemetry/_cargo_mix."""
import argparse
import csv
import json
import math
import os
from pathlib import Path
import tempfile

import bench
from replay_medium import ROOT, run
import telemetry

FIELDS = ("frame lift tilt_a tilt_b yaw a b da db pivot_lf pivot_rf pivot_lr pivot_rr "
          "rps_lf rps_rf rps_lr rps_rr t_lf pitch_lf t_rf pitch_rf t_lr pitch_lr t_rr pitch_rr").split()


def parse(row):
    values = dict(zip(FIELDS, map(float, row), strict=True))
    frame = values["frame"]
    if not (1 <= frame <= 1798 and frame % 3 == 1 and all(map(math.isfinite, values.values()))):
        raise ValueError(f"Invalid frame {frame}")
    return values


def reference(calibrated=False, *, damped=False, disturbance=False):
    run("cargo", "build", "--release", "--bin", "swb")
    run("cargo", "build", "--release", "-p", "swb-server", "--example", "replay_controls")
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        src, _ = bench.generate(base, "Cal")
        if damped:
            bench.damped_drive(base)
        elif calibrated:
            bench.calibrated_drive(base)
        if disturbance:
            # Temporary test XML only. Exercise a 4.4 RPS peak-to-peak
            # disturbance at the two left meter inputs during the hop.
            path = base/"lua/mixer.lua"
            bench.edit(path, "  local g = input.getNumber", """  local function g(i)
    local x=input.getNumber(i)
    if (i==13 or i==15) and frame and frame>=840 and frame<1140 then
      x=x+(frame%6<3 and 2.2 or -2.2)
    end
    return x
  end""")
        run(ROOT/"target/release/swb", "build", src, "-o", base/"out")
        stream = "".join(json.dumps({"tick": tick, "controls": {"pilot.hotkey_4": key}})+"\n"
                         for tick, key in [(300,1), (315,0), (1320,0), (2160,0)])
        raw = run(ROOT/"target/release/examples/replay_controls", base/"out/vehicles/Cargo_Cal.xml",
                  base/"swb.toml", "flight.landed", "vehicle.y", data=stream)
    frames = {}
    for line in raw.splitlines():
        packet = json.loads(line)
        for _, _, req in packet["http"]:
            if req.startswith("/log_cargo_mix?d="):
                sample = parse(req.split("=", 1)[1].split(","))
                frames[sample["frame"]] = sample
        if packet["tick"] in (1320,2160) and packet["signals"]["flight.landed"] != int(packet["tick"]==2160):
            raise SystemExit("Unexpected flight state at tick "+str(packet["tick"]))
    if len(frames) != 600:
        raise SystemExit(f"Expected 600 local samples, got {len(frames)}")
    return frames


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="Check simulated XML and logger only")
    parser.add_argument("--out", type=Path, help="Aligned game and local telemetry")
    args = parser.parse_args()
    sim = reference()
    print(f"XML replay: {len(sim)} frames, automatic takeoff and landing OK")
    if args.offline:
        return
    os.environ["SWB_LOG"] = "_cargo_mix"
    sessions = telemetry.sessions(telemetry.fetch())
    if not sessions:
        raise SystemExit("No Cargo Cal recording on the server")
    game = {}
    for row in sessions[-1]:
        sample = parse(row[1:])
        game[sample["frame"]] = sample
    print(f"Last recording: {len(game)}/600 frames")
    if args.out:
        with args.out.open("w") as file:
            writer = csv.writer(file)
            writer.writerow(["frame"]+[p+"_"+k for p in ("game","local") for k in FIELDS[1:]])
            for tick in sorted(game):
                writer.writerow([tick]+[s[tick][k] for s in (game,sim) for k in FIELDS[1:]])
    for start, end, phase in [(1,481,"pulses"), (721,1141,"climb/hover"), (1141,1801,"descent")]:
        ticks = [t for t in game if start <= t < end]
        if not ticks:
            print(phase, "missing")
            continue
        print(phase, "mean absolute error")
        for key in FIELDS[1:]:
            error = sum(abs(game[t][key]-sim[t][key]) for t in ticks)/len(ticks)
            print(f"  {key:12} {error:.5f}")


if __name__ == "__main__":
    main()
