"""Fit the fan model and rotational damping to real flight logs.

Method: multiple shooting. The logged motor commands drive a simplified model
of the vehicle; every second the model's height/velocity (or angles/rates) are
reset to the logged values and the model predicts the next second. Fan speeds
are carried through the whole log, because the fans' slow response is exactly
what the fit has to capture. Thousands of candidate settings run at once
(numpy arrays), and the one whose predictions match the log best wins.
"""
from __future__ import annotations

import csv
import itertools
import json

import numpy as np

from .mc import Composite
from .physics import G, matrix_from_euler
from .sim import TICK, TWO_PI, Simulation

LOG_SCRIPT_CH = ["m1_x_plus", "m2_z_plus", "m3_x_minus", "m4_z_minus"]
HORIZON = 10          # samples per shooting window (10 samples = 1 s at 10 Hz)


def load_log(path):
    rows = [r for r in csv.DictReader(open(path)) if r.get("tick")]
    cols = rows[0].keys()
    return {k: np.array([float(r[k]) for r in rows]) for k in cols if k != "wall_time"}


def motor_transfer(sim: Simulation):
    """For each fan: which script output channel drives it, and how the logic
    between the script and the motor maps script values to motor throttle.
    Found by probing the vehicle's real microcontroller logic."""
    (mc_idx, mc), = sim.mcs.items()
    mc_comp = sim.comps[mc_idx]
    (lua_id, script), = mc.scripts.items()
    fan_by_motor = {f.motor: k for k, f in enumerate(sim.body.fans)}
    out_node_to_motor = {}
    for (i_c, i_n), (o_c, o_n) in sim.vehicle.wires.items():
        if o_c == mc_idx and i_c in fan_by_motor:
            out_node_to_motor[mc_comp.nodes[o_n].bridge_id] = i_c
    probes = np.array([0.0, 0.25, 0.5, 1.0, 2.0])
    mapping = {}
    orig_tick = script.tick
    for ch in range(1, 9):
        res = {}
        for probe in probes:
            comp = Composite()
            comp.numbers[ch - 1] = probe
            script.tick = lambda inp, c=comp: c
            for _ in range(12):
                out = mc.tick({})
            for bid, motor in out_node_to_motor.items():
                res.setdefault(motor, []).append(float(out.get(bid, 0.0)))
        for motor, vals in res.items():
            if vals[3] != vals[0]:
                mapping[fan_by_motor[motor]] = (ch, probes, np.array(vals))
    script.tick = orig_tick
    return mapping


def prepare(log, sim: Simulation, transfer, ground_reading, max_tilt=60):
    """Log -> arrays about the centre of mass. Cut at the first big tilt
    (after a flip the data says nothing about flying)."""
    b = sim.body
    phys = next(c for c in sim.comps if c.name == "physics_sensor")
    r_s = b.body_point(phys.vp)
    n = len(log["tick"])
    R = np.array([matrix_from_euler(log["roll"][k], log["yaw"][k], log["pitch"][k]) for k in range(n)])
    tilt = np.degrees(np.arccos(np.clip(R[:, 1, 1], -1, 1)))
    cut = int(np.argmax(tilt > max_tilt)) if (tilt > max_tilt).any() else n
    sl = slice(0, cut)
    w_b = np.stack([log["rate_roll"], log["rate_yaw"], log["rate_pitch"]], 1) * TWO_PI
    v_s = np.stack([log["vel_x"], log["vel_y"], log["vel_z"]], 1)
    v_w = np.einsum("nij,nj->ni", R, v_s - np.cross(w_b, r_s))
    cmds = np.zeros((n, len(b.fans)))
    for fan_k, (ch, xs, ys) in transfer.items():
        cmds[:, fan_k] = np.interp(log[LOG_SCRIPT_CH[ch - 1]], xs, ys)
    up = np.einsum("nij,fj->nfi", R, np.array([f.axis for f in b.fans]))[:, :, 1]
    return dict(tick=log["tick"][sl].astype(int), R=R[sl], w_b=w_b[sl], v_w=v_w[sl], cmds=cmds[sl],
                up=up[sl], height=(log["alt"] - ground_reading)[sl], tilt=tilt[sl],
                roll=log["roll"][sl], pitch=log["pitch"][sl], cut=cut, n=n)


def _per_tick(d, delays):
    """Commands per game tick (held between 10 Hz samples), for each delay."""
    tick = d["tick"]
    ticks = np.arange(tick[0], tick[-1] + 1)
    idx = np.searchsorted(tick, ticks, side="right") - 1
    out = {}
    for dl in set(int(x) for x in delays):
        j = np.searchsorted(tick, ticks - dl, side="right") - 1
        out[dl] = d["cmds"][np.clip(j, 0, None)]
    return ticks, idx, out


def fit_vertical(datas, mass, n_fans, grid):
    combos = np.array(list(itertools.product(*grid.values())), float)
    tau_up, tau_dn, expo, hover, delay = (combos[:, i] for i in range(5))
    thrust_per_s2 = G / (n_fans * hover ** expo)        # thrust_full / mass, per fan
    err = np.zeros(len(combos))
    base = 0.0
    count = 0
    for d in datas:
        ticks, idx, cmds_by_delay = _per_tick(d, delay)
        sample_at = {int(t): k for k, t in enumerate(d["tick"])}
        s = np.zeros((len(combos), n_fans))
        h = np.full(len(combos), d["height"][0])
        v = np.full(len(combos), d["v_w"][0, 1])
        groups = {dl: np.where(delay == dl)[0] for dl in cmds_by_delay}
        valid = False
        for t_i, t in enumerate(ticks):
            k = sample_at.get(int(t))
            if k is not None:
                if k % HORIZON == 0:
                    h[:] = d["height"][k]
                    v[:] = d["v_w"][k, 1]
                    k0 = k
                    # only windows spent fully in the air: ground contact
                    # (and the engine resting bodies) is not what we fit here
                    win = slice(k, min(k + HORIZON, len(d["height"])))
                    valid = bool((d["height"][win] > 0.15).all() and (d["tilt"][win] < 35).all())
                elif valid:
                    err += (h - d["height"][k]) ** 2
                    # baseline: constant-velocity extrapolation from the window start
                    base += (d["height"][k0] + d["v_w"][k0, 1] * (k - k0) * 0.1 - d["height"][k]) ** 2
                    count += 1
            u = np.empty_like(s)
            for dl, rows in groups.items():
                u[rows] = cmds_by_delay[dl][t_i]
            target = np.clip(u, 0, 1) ** expo[:, None]
            s2 = s * s
            tau = np.where(target > s2, tau_up[:, None], tau_dn[:, None])
            s = np.maximum(0.0, s + (target - s2) / tau * TICK)
            up = d["up"][idx[t_i]]
            a = thrust_per_s2 * (s * s * up).sum(1) - G
            v = v + a * TICK
            h = h + v * TICK
            on_ground = h <= 0
            h[on_ground] = 0
            v[on_ground & (v < 0)] = 0
    rms = np.sqrt(err / max(1, count))
    return combos, rms, float(np.sqrt(base / max(1, count))), count


def fit_attitude(datas, body, fan_params, inertia_scales, dampings, shifts):
    """Roll and pitch predictions with the fitted fan model. Per axis, grid over
    inertia scale, rotational damping and a shift of the centre of mass along
    the lever arm (the mass model of each part is only approximate).
    Uses only windows where the vehicle stays airborne."""
    tau_up, tau_dn, expo, hover, delay = fan_params
    thrust_full = body.mass * G / (len(body.fans) * hover ** expo)
    pos = np.array([f.pos for f in body.fans])
    axes = np.array([f.axis for f in body.fans])
    torque_per_thrust = np.cross(pos, axes)              # body frame, per fan
    combos = np.array(list(itertools.product(inertia_scales, dampings, shifts)), float)
    base_i = np.array([body.inertia[0, 0], body.inertia[2, 2]]) / body.p.inertia_scale
    inertia = combos[:, 0][:, None] * base_i[None]       # (combo, 2)
    damp = combos[:, 1][:, None]
    shift = combos[:, 2]
    err = np.zeros((len(combos), 2))
    base = np.zeros(2)
    count = 0
    for d in datas:
        ticks, idx, cmds = _per_tick(d, [delay])
        cmds = cmds[int(delay)]
        sample_at = {int(t): k for k, t in enumerate(d["tick"])}
        s = np.zeros(len(body.fans))
        ang = np.zeros((len(combos), 2))   # roll (about x), pitch (about z)
        rate = np.zeros((len(combos), 2))
        valid = False
        for t_i, t in enumerate(ticks):
            k = sample_at.get(int(t))
            if k is not None:
                obs = np.array([d["roll"][k], d["pitch"][k]])
                if k % HORIZON == 0:
                    ang[:] = obs
                    rate[:] = (d["w_b"][k, 0], d["w_b"][k, 2])
                    k0, a0, r0 = k, obs, np.array([d["w_b"][k, 0], d["w_b"][k, 2]])
                    win = slice(k, min(k + HORIZON, len(d["height"])))
                    valid = bool((d["height"][win] > 0.4).all() and (d["tilt"][win] < 35).all())
                elif valid:
                    err += (ang - obs) ** 2
                    base += (a0 + r0 * (k - k0) * 0.1 - obs) ** 2
                    count += 1
            target = np.clip(cmds[t_i], 0, 1) ** expo
            s2 = s * s
            tau = np.where(target > s2, tau_up, tau_dn)
            s = np.maximum(0.0, s + (target - s2) / tau * TICK)
            thrust = thrust_full * s * s
            tq = thrust @ torque_per_thrust                   # (3,) body torque about the model CoM
            total = thrust.sum()
            # moving the CoM by shift along z (roll) or x (pitch) changes the lever arms
            tq_x = tq[0] + shift * total
            tq_z = tq[2] - shift * total
            acc = (np.stack([tq_x, tq_z], 1) - damp * rate) / inertia
            rate += acc * TICK
            ang += rate * TICK
    rms = np.sqrt(err / max(1, count))                  # (combo, axis)
    return combos, rms, np.sqrt(base / max(1, count)), count


def calibrate(vehicle_path, logs, ground_reading=18.64, out_json="params.json", verbose=True):
    sim = Simulation(vehicle_path)
    b = sim.body
    transfer = motor_transfer(sim)
    if verbose:
        for k, (ch, xs, ys) in sorted(transfer.items()):
            print(f"fan {k} (part #{b.fans[k].comp}) <- script output {ch}; script 1.0 -> motor throttle {ys[3]:.3f}")
    datas = []
    for p in logs:
        d = prepare(load_log(p), sim, transfer, ground_reading)
        datas.append(d)
        if verbose:
            print(f"{p}: using {d['cut']} of {d['n']} samples" + (" (cut at the flip)" if d["cut"] < d["n"] else ""))

    grid = dict(tau_up=[0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0],
                tau_dn=[0.5, 1.0, 2.0, 3.0, 4.0, 6.0],
                expo=[0.5, 1.0, 1.5, 2.0],
                hover=list(np.round(np.arange(0.05, 0.1351, 0.005), 3)),
                delay=[0, 6])
    combos, rms, base_rms, n_vert = fit_vertical(datas, b.mass, len(b.fans), grid)
    order = np.argsort(rms)
    best = combos[order[0]]
    if verbose:
        print(f"\nvertical fit: {len(combos)} candidates, {n_vert} airborne samples; height error over 1 s predictions (RMS):")
        print("  spin-up spin-down curve hover  delay   RMS (m)")
        for i in order[:8]:
            c = combos[i]
            print(f"  {c[0]:6.1f} {c[1]:8.1f} {c[2]:5.1f} {c[3]:6.3f} {int(c[4]):4d}   {rms[i]:.3f}")
        print(f"  (baseline: continuing at the starting vertical speed gives RMS {base_rms:.3f} m)")

    a_combos, a_rms, a_base, n_att = fit_attitude(
        datas, b, best, inertia_scales=[1, 2, 3, 4, 6, 8, 10, 12, 16, 20],
        dampings=[0, 2000, 4000, 8000, 16000, 32000, 64000], shifts=list(np.round(np.arange(-0.4, 0.401, 0.05), 2)))
    a_best = [a_combos[int(np.argmin(a_rms[:, ax]))] for ax in (0, 1)]
    if verbose:
        print(f"\nattitude fit ({n_att} airborne samples): angle error over 1 s predictions (RMS, deg)")
        for ax, name, sh in ((0, "roll ", "z"), (1, "pitch", "x")):
            i = int(np.argmin(a_rms[:, ax]))
            print(f"  {name}: inertia x{a_combos[i,0]:.2f}, damping {a_combos[i,1]:5.0f}, CoM shift {a_combos[i,2]:+.2f} m along {sh}"
                  f"  -> {np.degrees(a_rms[i, ax]):.2f} deg (baseline: constant rotation {np.degrees(a_base[ax]):.2f})")

    tau_up, tau_dn, expo, hover, delay = best
    thrust_full = b.mass * G / (len(b.fans) * hover ** expo)
    altimeter = next(c for c in sim.comps if c.name == "altimeter")
    b.reset()
    alt_above_ground = b.point_world(b.body_point(altimeter.vp))[1]
    params = dict(fan_thrust_full=float(thrust_full), fan_tau_up=float(tau_up), fan_tau_down=float(tau_dn),
                  fan_exponent=float(expo), inertia_scale=float((a_best[0][0] + a_best[1][0]) / 2),
                  rot_drag_lin=float((a_best[0][1] + a_best[1][1]) / 2),
                  com_shift_z=float(a_best[0][2]), com_shift_x=float(a_best[1][2]),
                  ground_alt=float(ground_reading - alt_above_ground),
                  _fit=dict(hover_motor_throttle=float(hover), command_delay_ticks=int(delay),
                            height_rms_1s=float(rms[order[0]]), angle_rms_1s_deg=[float(np.degrees(a_rms[:, ax].min())) for ax in (0, 1)],
                            logs=list(logs)))
    with open(out_json, "w") as fh:
        json.dump(params, fh, indent=2)
    if verbose:
        sc = transfer[0][2][3]
        print(f"\nchosen fan model: spin-up {tau_up:g} s, spin-down {tau_dn:g} s, curve {expo:g}")
        print(f"  hover at motor throttle {hover:.3f} = script output {hover / sc:.2f}; "
              f"script 1.0 gives thrust/weight {(sc / hover) ** expo:.2f}")
        print(f"wrote {out_json}")
    return params
