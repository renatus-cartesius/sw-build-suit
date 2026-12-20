"""Offline regression for Cargo Cal 82. No network or game needed."""
import csv
import math
from pathlib import Path
import statistics
import tempfile

import bench
from compare_cal import FIELDS, parse, reference
from replay_medium import run

HERE = Path(__file__).parent / "replay"
DATA = (HERE / "cal82.csv").read_text()


def mixer(variant):
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        bench.generate(base, variant)
        result = run("lua", HERE/"mixer.lua", base/"mc/mixer.swmc", base/"lua/mixer.lua", data=DATA)
    return {int(r[0]): dict(zip(FIELDS[17:], map(float, r[1:]), strict=True))
            for r in csv.reader(result.splitlines())}


def main():
    game = {r["frame"]: r for r in map(parse, list(csv.reader(DATA.splitlines()))[1:])}
    if set(game) != set(range(1,1801,3)):
        raise ValueError("Incomplete fixture")
    old, calibrated = reference(), reference(calibrated=True)
    for start, stop, label in [(1,721,"ground"), (745,811,"spin-up")]:
        def error(model):
            return statistics.mean(abs(model[t][key]-game[t][key])
                                   for t in range(start,stop,3) for key in FIELDS[13:17])
        before, after = error(old), error(calibrated)
        print(f"{label} RPS MAE: {before:.3f} -> {after:.3f}")
        if after >= before:
            raise SystemExit("Drive calibration regression")
    baseline, damped = mixer("Medium"), mixer("Damped")
    # Final second before shutdown. Check adjacent differences rather than a
    # specific frequency: the underlying game data is sampled below tick rate.
    ticks = range(958,1018,3)
    for key in ("t_lf","pitch_lf","t_lr","pitch_lr"):
        def variation(trace):
            return statistics.mean(abs(trace[t][key]-trace[t-3][key]) for t in ticks)
        logged, original, filtered = map(variation, (game,baseline,damped))
        print(f"{key} mean absolute step: logged {logged:.4f}, replay {original:.4f}, damped {filtered:.4f}")
        if abs(logged-original) > 0.02 or filtered >= original/4:
            raise SystemExit("Alternating feedback regression")
    for key in ("t_lf", "t_lr"):
        if not any(damped[t][key] > 0 for t in ticks):
            raise SystemExit("Suppressed motor instead of stabilizing feedback")
    def peak(trace, stop):
        return math.degrees(max(abs(r["b"]) for t,r in trace.items() if 840 <= t < stop))
    print(f"Pre-abort roll: game {peak(game,1018):.2f}, calibrated {peak(calibrated,1018):.2f} deg")
    before = peak(reference(calibrated=True, disturbance=True),1140)
    after = peak(reference(damped=True, disturbance=True),1140)
    print(f"Synthetic left meter disturbance, peak roll: {before:.2f} -> {after:.2f} deg")
    if after >= before or after > 5:
        raise SystemExit("Closed-loop disturbance regression")
    for t in range(745,1018,3):
        if not all(0 <= damped[t][key] <= 1 for key in FIELDS[17::2]):
            raise SystemExit("Invalid throttle")
    print("These checks cover shaft dynamics and controller outputs, not flight parity.")


if __name__ == "__main__":
    main()
