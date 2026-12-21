"""Measure motion in the W-only interval of the drive scenario CSV."""
import csv
import math
import sys

with open(sys.argv[1], newline="") as stream:
    samples = [{key: float(value) for key, value in row.items()}
               for row in csv.DictReader(stream) if 3 <= float(row["t"]) <= 17]

first, last = samples[0], samples[-1]
distance = last["vehicle.z"] - first["vehicle.z"]
print(f'Forward {distance:.2f} m, mean {3.6 * distance / (last["t"] - first["t"]):.2f} km/h')
print(f'Peak offset {max(abs(row["vehicle.x"]) for row in samples):.2f} m, final {last["vehicle.x"]:.2f} m')
print(f'Peak chassis tilt {max(row["vehicle.tilt"] for row in samples):.2f} degrees')
for axis in ("pitch", "roll"):
    for part in ("body", "cab"):
        angles = [360 * row[f"gait.{part}_{axis}"] for row in samples]
        rms = math.sqrt(sum(x * x for x in angles) / len(angles))
        print(f"{part} {axis} RMS {rms:.2f} degrees, peak {max(map(abs, angles)):.2f}")
