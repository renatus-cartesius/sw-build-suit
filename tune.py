"""Search controller gains for the v3 script in the simulator.

Every candidate flies the same test in three versions of the fan model, because
the calibration cannot pin down the hover throttle and spool time exactly:
  calibrated  - params.json
  slow        - slow spool, hover at script 0.62 (fits v2's long wait on the ground)
  linear      - other good fit: 1 s spool both ways, linear curve
Test: lever 30 (about 11 m above the tarmac) from the ground, at 30 s step to
25, at 45 s back to 32; 60 s total. Cost = altitude error + overshoot + tilt,
big penalty for flipping or hitting the ground.
"""
import itertools
import json
import math
import os
import random
import sys
import warnings
from multiprocessing import Pool

import numpy as np

VEH = os.path.expandvars(r"%APPDATA%\Stormworks\data\vehicles\bird1_log_v2.xml")
TEMPLATE = open("copter_v3_template.lua").read()
BASE = json.load(open("params.json"))
G = 9.81
MASS = 2299.0


def model(name):
    p = dict(BASE)
    if name == "slow":
        p.update(fan_tau_up=2.0, fan_tau_down=2.0, fan_exponent=0.5)
        hover = 0.62 * 0.14
    elif name == "linear":
        p.update(fan_tau_up=1.0, fan_tau_down=1.0, fan_exponent=1.0)
        hover = 0.07
    else:
        return p
    p["fan_thrust_full"] = MASS * G / (4 * hover ** p["fan_exponent"])
    return p


MODELS = ["calibrated", "slow", "linear"]
SCHEDULE = [(0, 30.0), (30, 25.0), (45, 32.0)]
SECONDS = 60


def lua_for(gains):
    s = TEMPLATE
    for k, v in gains.items():
        s = s.replace("{" + k + "}", repr(float(v)))
    return s


def fly(gains, model_name, record=False):
    warnings.simplefilter("ignore")
    from stormsim.physics import Params
    from stormsim.sim import Simulation
    sim = Simulation(VEH, Params.from_dict(model(model_name)), lua_override=lua_for(gains))
    alt_comp = next(c for c in sim.comps if c.name == "altimeter")
    rows = []
    sched = list(SCHEDULE)
    target = None
    for tick in range(SECONDS * 60):
        if sched and tick >= sched[0][0] * 60:
            target = sched.pop(0)[1]
            for c in sim.lever_value:
                sim.lever_value[c] = target
        sim.tick()
        if tick % 6 == 0:
            alt = sim.sensor_frame(alt_comp)[1][1] + sim.p.ground_alt
            tilt = math.degrees(math.acos(max(-1, min(1, sim.body.R[1, 1]))))
            rows.append((tick / 60, target, alt, tilt, sim.body.x[1]))
    a = np.array(rows)
    t, tgt, alt, tilt = a[:, 0], a[:, 1], a[:, 2], a[:, 3]
    err = alt - tgt
    settle = np.zeros(len(t), bool)
    for t0, _ in SCHEDULE:  # give each step 8 s to get there
        settle |= (t >= t0 + 8) & (t < t0 + 15 if t0 == 0 else t >= t0 + 8)
    settle = np.zeros(len(t), bool)
    bounds = [s[0] for s in SCHEDULE] + [SECONDS]
    for (t0, _), t1 in zip(SCHEDULE, bounds[1:]):
        settle |= (t >= t0 + 8) & (t < t1)
    over = 0.0
    for (t0, v), t1 in zip(SCHEDULE, bounds[1:]):
        seg = (t >= t0) & (t < t1)
        prev = SCHEDULE[SCHEDULE.index((t0, v)) - 1][1] if t0 > 0 else alt[0]
        sign = 1 if v > prev else -1
        over += max(0.0, (sign * err[seg]).max())
    rms = float(np.sqrt((err[settle] ** 2).mean()))
    flipped = bool((tilt > 60).any())
    crashed = bool(t[(a[:, 4] < 1.0)].max() > 10) if ((a[:, 4] < 1.0) & (t > 10)).any() else False
    cost = rms + 0.5 * over + 0.03 * tilt.max() + (100 if flipped else 0) + (20 if crashed else 0)
    out = dict(cost=cost, rms=rms, over=over, max_tilt=float(tilt.max()), flipped=flipped, crashed=crashed)
    if record:
        out["rows"] = rows
    return out


def evaluate(gains):
    res = {m: fly(gains, m) for m in MODELS}
    return gains, res, max(r["cost"] for r in res.values()) + 0.3 * np.mean([r["cost"] for r in res.values()])


SPACE = dict(HOVER=[0.45, 0.5, 0.55, 0.6], KP_ALT=[0.2, 0.3, 0.5, 0.8], VUP=[1.5, 2.5], VDN=[1.0, 1.5, 2.0],
             KP_VY=[0.05, 0.1, 0.15, 0.25], KI_VY=[0.02, 0.05, 0.1, 0.2],
             KP_ATT=[0.6, 0.8, 1.2, 1.6], KD_ATT=[1.0, 2.0, 3.0, 4.0], KI_ATT=[0.0, 0.1, 0.3], ATT_MAX=[0.25, 0.35, 0.5])

if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 96
    random.seed(1)
    cands = [{k: random.choice(v) for k, v in SPACE.items()} for _ in range(n)]
    cands.insert(0, dict(HOVER=0.5, KP_ALT=0.4, VUP=2.0, VDN=1.5, KP_VY=0.12, KI_VY=0.06,
                         KP_ATT=0.8, KD_ATT=2.0, KI_ATT=0.0, ATT_MAX=0.35))
    results = []
    with Pool(11) as pool:
        for k, (g, res, score) in enumerate(pool.imap_unordered(evaluate, cands)):
            results.append((score, g, res))
            if (k + 1) % 12 == 0:
                print(f"{k + 1}/{len(cands)} done, best so far {min(r[0] for r in results):.2f}", flush=True)
    results.sort(key=lambda r: r[0])
    json.dump([dict(score=s, gains=g, res=r) for s, g, r in results], open("tune_results.json", "w"), indent=1)
    for s, g, r in results[:8]:
        print(f"{s:7.2f}", " ".join(f"{k}={v}" for k, v in g.items()))
        for m, x in r.items():
            print(f"         {m:10s} rms {x['rms']:.2f} over {x['over']:.2f} tilt {x['max_tilt']:.0f}"
                  + (" FLIP" if x["flipped"] else "") + (" CRASH" if x["crashed"] else ""))
