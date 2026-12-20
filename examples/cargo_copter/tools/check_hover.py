"""Offline flight checks for empty Medium variants. All faults stay in temporary XML."""
import csv
import json
import tempfile
from pathlib import Path

import bench
from check_cal82 import mixer
from replay_medium import ROOT, run


def hover(variant, side, fault):
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        src, _ = bench.generate(base, variant)
        path = base/"lua/mixer.lua"
        if fault == "power":
            bench.edit(path, "clamp(drive,0,", f"(i%2=={side} and 0.9 or 1)*clamp(drive,0,")
        elif fault:
            bench.edit(path, "  local g = input.getNumber", f"""  clock=(clock or 0)+1
  local function g(i)
    local x=input.getNumber(i)
    if clock>=380 and clock<1400 and i>=13 and i%2=={side} then
      x=x+({fault})
    end
    return x
  end""")
        run(ROOT/"target/release/swb", "build", src, "-o", base/"out")
        # Settle 5 seconds, climb 2, then hold for 30 s. Remove meter faults
        # partway through the hold to check recovery as well as onset.
        stream = "".join(json.dumps({"tick": t, "controls": {"pilot.axis_4": int(t==300)}})+"\n"
                         for t in range(300,2221,6) if t==300 or t>=420)
        result = run(ROOT/"target/release/examples/replay_controls",
                     base/f"out/vehicles/Cargo_{variant}.xml",base/"swb.toml",
                     "vehicle.tilt","vehicle.y","vehicle.speed","flight.landed",data=stream)
        rows = [json.loads(line)["signals"] for line in result.splitlines()][1:]
        return (max(r["vehicle.tilt"] for r in rows),
                min(r["vehicle.y"] for r in rows[80:]),
                max(r["vehicle.y"] for r in rows),
                rows[-1]["vehicle.speed"], max(r["flight.landed"] for r in rows))


def limited_collective(fixed):
    """Synthetic pitch saturation, not a measured Stormworks limit."""
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        src, _ = bench.generate(base, "Steady")
        path = base/"lua/mixer.lua"
        if fixed:
            bench.edit(path, "18.5 or rpm", "18.5 or 15")
        bench.edit(path, "clamp(blade,-0.1,0.6)", "clamp(blade,-0.1,0.17)")
        run(ROOT/"target/release/swb", "build", src, "-o", base/"out")
        stream = "".join(json.dumps({"tick": t, "controls": {"pilot.axis_4": int(t<780)}})+"\n"
                         for t in range(300,1501,6))
        result = run(ROOT/"target/release/examples/replay_controls",
                     base/"out/vehicles/Cargo_Steady.xml",base/"swb.toml",
                     "vehicle.tilt","vehicle.y","aircraft_propeller_1.rps",data=stream)
        rows = [json.loads(line)["signals"] for line in result.splitlines()]
        return (rows[80]["vehicle.y"], max(r["vehicle.tilt"] for r in rows),
                max(r["aircraft_propeller_1.rps"] for r in rows))


def climb_replay():
    # Isolate common throttle. Replay only the observed lift and shaft speeds,
    # leaving attitude inputs neutral. The recording ends before the impact-like event.
    tools = Path(__file__).parent / "replay"
    with (tools/"climb85.csv").open() as file:
        rows = list(csv.reader(file))[1:]
    data = "header\n" + "".join(",".join([tick,lift]+["0"]*11+speeds+["0"]*8)+"\n"
                                for tick,lift,*speeds in rows)
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        bench.generate(base, "Steady")
        log = run("lua",tools/"mixer.lua",base/"mc/mixer.swmc",base/"lua/mixer.lua",data=data)
    gas = {int(r[0]): sum(map(float,r[1::2]))/4 for r in csv.reader(log.splitlines())}
    print(f"Recorded climb, mean gas at tick 786: {gas[786]:.3f}, tick 1026: {gas[1026]:.3f}")
    if gas[786] < 0.08 or max(gas[t] for t in range(1026,1147,3)) > 0.025:
        raise SystemExit("Climb or braking response regression")


def drift_replay():
    tools = Path(__file__).parent / "replay"
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        bench.generate(base, "Steady")
        log = run("lua", tools/"drift.lua", base/"mc/flight.swmc", base/"lua/flight.lua",
                  data=(tools/"drift87.csv").read_text())
    commands = {int(t): (float(a), float(b)) for t,a,b in csv.reader(log.splitlines())}
    # Negative B counters left drift. Positive A brakes reverse motion.
    if commands[1440][1] >= 0 or min(commands[t][0] for t in (3174,3324)) < 0.1:
        raise SystemExit("Speed controller failed to brake recorded drift")


def roll_response():
    # Equal measured speeds, then a 0.1 rad roll during the boosted climb.
    # Check that the lower side receives extra drive in both directions.
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        bench.generate(base, "Steady")
        for sign in (-1, 1):
            data = "header\n"
            for t in range(0, 120, 3):
                row = [t, 0.47, 0, 0, 0, 0, sign*0.1 if t >= 90 else 0] + [0]*6 + [16.5]*4 + [0]*8
                data += ",".join(map(str,row)) + "\n"
            log = run("lua", Path(__file__).parent/"replay/mixer.lua", base/"mc/mixer.swmc",
                      base/"lua/mixer.lua", data=data)
            lf,rf,lr,rr = map(float,log.splitlines()[-1].split(",")[1::2])
            if min(sign*(lf-rf),sign*(lr-rr)) < 0.01:
                raise SystemExit("Insufficient differential motor response to roll")


def main():
    run("cargo", "build", "--release", "--bin", "swb")
    run("cargo", "build", "--release", "-p", "swb-server", "--example", "replay_controls")
    climb_replay()
    drift_replay()
    roll_response()
    candidate = mixer("Steady")
    for key in ("t_lf", "t_lr", "pitch_lf", "pitch_lr"):
        variation = sum(abs(candidate[t][key]-candidate[t-3][key]) for t in range(958,1018,3))/20
        if variation >= 0.02 or not any(candidate[t][key] > 0 for t in range(958,1018,3)):
            raise SystemExit(f"Cal flight feedback regression on {key}")
    fixed, boosted = limited_collective(True), limited_collective(False)
    print(f"Pitch limited, height after 8 s: fixed {fixed[0]:.2f}, adaptive {boosted[0]:.2f}")
    if fixed[0] > 1.2 or boosted[0] < 5 or boosted[1] > 6 or boosted[2] < 16:
        raise SystemExit("Insufficient lift or unstable climb under pitch saturation")
    failed = []
    tests = [("clean",1,None)]
    for side in (1,0):
        tests.extend([("alternating",side,"clock%6<3 and 2.2 or -2.2"),
                      ("tick",side,"clock%2==1 and 2.2 or -2.2"),
                      ("step+",side,"1.2"), ("step-",side,"-1.2"), ("power",side,"power")])
    for name,side,fault in tests:
        tilt,low,high,speed,landed = hover("Steady",side,fault)
        print(f"{name:12} {'L' if side else 'R'}  max tilt {tilt:.2f}  hold min {low:.2f}  peak {high:.2f}  final speed {speed:.2f}")
        if tilt>=6 or low<=2 or high>=8 or speed>=1 or landed:
            failed.append((name,side))
    if failed:
        raise SystemExit(f"Failed: {failed}")


if __name__ == "__main__":
    main()
