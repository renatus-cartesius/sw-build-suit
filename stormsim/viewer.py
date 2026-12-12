"""Light 3D viewer: the vehicle as voxels over a grid floor, drawn on a plain
2D canvas (no WebGL, no libraries).

* replay: write one self-contained HTML file with one or more runs
  (simulator runs and/or real flight logs, overlaid for comparison)
* live:   run the simulator in real time behind a tiny local web server and
  fly it from the browser
"""
from __future__ import annotations

import itertools
import json
import math
import os
import threading
import time
import warnings
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

import numpy as np

from .physics import G, Params, matrix_from_euler
from .sim import TICK, Simulation

HERE = os.path.dirname(os.path.abspath(__file__))
DIRS = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
PALETTE = {  # part name prefix -> colour
    "fan_": "#3b4048", "motor_": "#d08a2e", "battery": "#4f9d55", "microprocessor": "#3d6fd6",
    "seat": "#8a5a3c", "physics_sensor": "#c94f9c", "altimeter": "#c94f9c",
    "digital_display": "#e0b030", "dial": "#e0b030", "button": "#e0b030", "gate_": "#7d8590",
    "rotation_sensor": "#c94f9c", "angular_speed_sensor": "#c94f9c",
}
BLOCK = "#c9ced4"
OTHER = "#9aa0a6"
RUN_COLOURS = ["#ff8c1a", "#2f8cff", "#2dbd6e", "#d04fd0"]


def _colour(name: str) -> str:
    if name in ("", "01_block") or name.endswith("block"):
        return BLOCK
    for k, v in PALETTE.items():
        if name.startswith(k):
            return v
    return OTHER


def geometry(sim: Simulation) -> dict:
    """Exposed voxel faces of the vehicle, relative to its centre of mass."""
    occ = {}
    fan_of = {f.comp: k for k, f in enumerate(sim.body.fans)}
    for c in sim.comps:
        lo, hi = c.definition.voxel_min, c.definition.voxel_max
        for local in itertools.product(*(range(lo[i], hi[i] + 1) for i in range(3))):
            v = tuple(int(round(a)) for a in c.vp + c.rot @ np.array(local, float))
            occ[v] = c
    colours = []
    faces = []
    for v, c in occ.items():
        col = _colour(c.name)
        if col not in colours:
            colours.append(col)
        for d, n in enumerate(DIRS):
            if (v[0] + n[0], v[1] + n[1], v[2] + n[2]) not in occ:
                faces += [v[0], v[1], v[2], d, colours.index(col), fan_of.get(c.index, -1)]
    lowest = (sim.body.contact_pts[:, 1] - sim.body.contact_r).min()
    return dict(com=[round(float(a), 4) for a in sim.body.com_voxel], voxel=0.25, faces=faces,
                colours=colours, fans=len(sim.body.fans), bottom=float(lowest))


def _lowest(body, x, R):
    return float((x[1] + (body.contact_pts @ R.T)[:, 1] - body.contact_r).min())


def _frame(body, t, x, R, fan_load, alt, target, throttle):
    tilt = math.degrees(math.acos(max(-1.0, min(1.0, R[1, 1]))))
    out = [t, *x, *R.flatten(), _lowest(body, x, R), tilt, alt, target, throttle, *fan_load]
    return [round(float(a), 4) for a in out]


FRAME_COLUMNS = ["t", "x", "y", "z", "r00", "r01", "r02", "r10", "r11", "r12", "r20", "r21", "r22",
                 "height", "tilt", "alt", "target", "throttle"]  # then one load value per fan


class Recorder:
    """Collects viewer frames from a running Simulation."""

    def __init__(self, sim: Simulation):
        self.sim = sim
        self.alt_comp = next((c for c in sim.comps if c.name == "altimeter"), None)
        self.hover_share = sim.body.mass * G / max(1, len(sim.body.fans))

    def frame(self):
        s, b = self.sim, self.sim.body
        alt = s.sensor_frame(self.alt_comp)[1][1] + s.p.ground_alt if self.alt_comp else b.x[1]
        target = next(iter(s.lever_value.values()), 0.0)
        thr = [s.motor_throttle.get(f.comp, 0.0) for f in b.fans]
        load = [f.thrust_full * f.speed ** 2 / self.hover_share for f in b.fans]
        return _frame(b, s.tick_count * TICK, b.x, b.R, load, alt, target, float(np.mean(thr)) if thr else 0.0)


def record_sim(sim: Simulation, seconds: float, every: int = 2) -> list:
    rec = Recorder(sim)
    frames = [rec.frame()]
    for _ in range(int(round(seconds * 60))):
        sim.tick()
        if sim.tick_count % every == 0:
            frames.append(rec.frame())
    return frames


def frames_from_log(log_path: str, sim: Simulation, ground_reading: float = 18.64, seconds: float | None = None) -> list:
    """Replay a real flight log (telemetry_server.py CSV) on the vehicle's
    geometry. Fan load is reconstructed from the logged commands with the
    calibrated fan model."""
    from .calibrate import load_log, motor_transfer, LOG_SCRIPT_CH
    L = load_log(log_path)
    if seconds:
        keep = L["tick"] - L["tick"][0] <= seconds * 60
        L = {k: v[keep] for k, v in L.items()}
    b, p = sim.body, sim.p
    phys = next(c for c in sim.comps if c.name == "physics_sensor")
    r_s = b.body_point(phys.vp)
    transfer = motor_transfer(sim)
    hover_share = b.mass * G / max(1, len(b.fans))
    n = len(L["tick"])
    cmds = np.zeros((n, len(b.fans)))
    for k, (ch, xs, ys) in transfer.items():
        cmds[:, k] = np.interp(L[LOG_SCRIPT_CH[ch - 1]], xs, ys)
    ground = ground_reading - (_altimeter_height(sim))
    origin = None
    s = np.zeros(len(b.fans))
    frames = []
    for k in range(n):
        R = matrix_from_euler(L["roll"][k], L["yaw"][k], L["pitch"][k]) @ phys.rot.T
        ps = np.array([L["pos_x"][k], L["pos_y"][k], L["pos_z"][k]])
        x = ps - R @ r_s
        if origin is None:
            origin = np.array([x[0], ground, x[2]])
        steps = int(L["tick"][k + 1] - L["tick"][k]) if k + 1 < n else 6
        load = list(p.fan_thrust_full * s ** 2 / hover_share)
        frames.append(_frame(b, L["tick"][k] / 60, x - origin, R, load, L["alt"][k], L["target_alt"][k],
                             float(cmds[k].mean())))
        for _ in range(max(1, min(steps, 600))):
            target = np.clip(cmds[k], 0, 1) ** p.fan_exponent
            s2 = s * s
            tau = np.where(target > s2, p.fan_tau_up, p.fan_tau_down)
            s = np.maximum(0.0, s + (target - s2) / tau * TICK)
    return frames


def _altimeter_height(sim):
    alt = next((c for c in sim.comps if c.name == "altimeter"), None)
    b = sim.body
    b.reset()
    return b.point_world(b.body_point(alt.vp))[1] if alt else 0.0


def _page(data: dict | None, live: bool) -> str:
    html = open(os.path.join(HERE, "viewer.html"), encoding="utf-8").read()
    return html.replace("/*DATA*/null", json.dumps(data, separators=(",", ":")) if data else "null") \
               .replace("/*LIVE*/false", "true" if live else "false")


def write_replay(path: str, runs: list, title: str = "stormsim replay"):
    """runs: list of dicts {name, sim (for geometry), frames}."""
    geoms, run_data = [], []
    for k, r in enumerate(runs):
        geoms.append(geometry(r["sim"]))
        run_data.append(dict(name=r["name"], colour=r.get("colour", RUN_COLOURS[k % len(RUN_COLOURS)]),
                             geom=k, frames=r["frames"]))
    data = dict(title=title, columns=FRAME_COLUMNS, geoms=geoms, runs=run_data)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(_page(data, live=False))
    return path


# ---- live mode ---------------------------------------------------------------
class LiveSession:
    def __init__(self, make_sim, name):
        self.make_sim = make_sim
        self.name = name
        self.lock = threading.Lock()
        self.keys = set()
        self.paused = False
        self.speed = 1.0
        self.reset()

    def reset(self):
        with self.lock:
            self.sim = self.make_sim()
            self.rec = Recorder(self.sim)
            self.frames = [self.rec.frame()]
            self.generation = getattr(self, "generation", 0) + 1
            self.clock = 0.0

    def apply_controls(self):
        s = self.sim
        k = self.keys
        axis = lambda pos, neg: float(pos in k) - float(neg in k)
        s.seat_controls = {"Axis 1": axis("d", "a"), "Axis 2": axis("w", "s"),
                           "Axis 3": axis("arrowright", "arrowleft"), "Axis 4": axis("arrowup", "arrowdown"),
                           "Occupied": True}
        step = (float("pageup" in k or "+" in k or "=" in k) - float("pagedown" in k or "-" in k)) * 10 * TICK
        if step:
            for c in s.lever_value:
                s.lever_value[c] += step

    def run(self):
        last = time.perf_counter()
        while True:
            now = time.perf_counter()
            dt, last = now - last, now
            if not self.paused:
                with self.lock:
                    self.clock += dt * self.speed
                    n = 0
                    while self.sim.tick_count < self.clock * 60 and n < 30:
                        self.apply_controls()
                        self.sim.tick()
                        n += 1
                        if self.sim.tick_count % 2 == 0:
                            self.frames.append(self.rec.frame())
                    if n == 30:
                        self.clock = self.sim.tick_count / 60  # cannot keep up: slow down instead
                    if len(self.frames) > 30 * 600:
                        del self.frames[: len(self.frames) - 30 * 600]
            time.sleep(0.004)


def serve_live(make_sim, name: str, port: int = 8770):
    sess = LiveSession(make_sim, name)
    threading.Thread(target=sess.run, daemon=True).start()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def _send(self, body: str, ctype="application/json"):
            data = body.encode()
            self.send_response(200)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            u = urlparse(self.path)
            q = {k: v[0] for k, v in parse_qs(u.query).items()}
            if u.path == "/":
                with sess.lock:
                    data = dict(title=f"stormsim live: {name}", columns=FRAME_COLUMNS, geoms=[geometry(sess.sim)],
                                runs=[dict(name=name, colour=RUN_COLOURS[0], geom=0, frames=[])])
                return self._send(_page(data, live=True), "text/html; charset=utf-8")
            if u.path == "/frames":
                with sess.lock:
                    gen = int(q.get("gen", 0))
                    since = float(q.get("since", -1)) if gen == sess.generation else -1
                    new = [f for f in sess.frames if f[0] > since]
                    return self._send(json.dumps(dict(gen=sess.generation, frames=new, paused=sess.paused,
                                                      speed=sess.speed, keys=sorted(sess.keys))))
            if u.path == "/key":
                k = q.get("k", "").lower()
                if q.get("down") == "1":
                    sess.keys.add(k)
                    nudge = 1.0 if k in ("+", "=", "pageup") else -1.0 if k in ("-", "pagedown") else 0.0
                    if nudge:  # a tap moves the lever by 1; holding keeps moving it
                        with sess.lock:
                            for c in sess.sim.lever_value:
                                sess.sim.lever_value[c] += nudge
                else:
                    sess.keys.discard(k)
                return self._send("{}")
            if u.path == "/cmd":
                c = q.get("c")
                if c == "reset":
                    sess.reset()
                elif c == "pause":
                    sess.paused = not sess.paused
                elif c == "speed":
                    sess.speed = max(0.1, min(8.0, float(q.get("v", 1))))
                return self._send("{}")
            self.send_error(404)

    srv = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    print(f"live simulator: http://127.0.0.1:{port}/  (Ctrl+C to stop)")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
