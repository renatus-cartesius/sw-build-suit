"""Tick-by-tick simulation of a Stormworks vehicle (60 ticks per second)."""
from __future__ import annotations

import csv
import math
import os
import warnings
from urllib.parse import parse_qs, urlparse

import numpy as np

from .definitions import NODE_TORQUE, DefinitionLibrary
from .mc import Composite, Microcontroller, compile_function
from .physics import Body, Fan, Params, euler_from_matrix
from .vehicle import Component, load_vehicle

TICK = 1 / 60
TWO_PI = 2 * math.pi

TELEMETRY_COLUMNS = [
    "tick", "target_alt", "alt", "pos_x", "pos_y", "pos_z", "roll", "yaw", "pitch",
    "vel_x", "vel_y", "vel_z", "rate_roll", "rate_yaw", "rate_pitch",
    "throttle", "pitch_corr", "roll_corr", "m1_x_plus", "m2_z_plus", "m3_x_minus", "m4_z_minus",
]


def _f(el, default=0.0):
    if el is None:
        return default
    v = el.get("value")
    return float(v) if v not in (None, "") else default


class Simulation:
    def __init__(self, vehicle_path: str, params: Params | None = None, game_dir: str | None = None,
                 lua_override: str | None = None, property_overrides: dict | None = None,
                 origin=(0.0, 0.0)):
        self.p = params or Params()
        lib = DefinitionLibrary(game_dir) if game_dir else DefinitionLibrary()
        self.vehicle = load_vehicle(vehicle_path, lib)
        self.comps: list[Component] = self.vehicle.components
        self.body = Body(self.vehicle, self.p)
        self.origin = origin
        self.tick_count = 0
        self.http_rows: dict[str, list] = {}
        self.node_out: dict = {}          # (component, node) -> value, previous tick
        self.lever_value: dict = {}
        self.toggle_state: dict = {}
        self.toggle_prev_in: dict = {}
        self.seat_controls: dict = {}     # label prefix -> value, e.g. {"Axis 1": 0.5, "Occupied": True}
        self.displays: dict = {}          # component index -> last value shown
        self.motor_throttle: dict = {}    # fan component -> throttle
        self.on_tick = None               # optional callback(sim) run every tick

        self.mcs = {}
        self.funcs = {}
        for c in self.comps:
            n = c.name
            if n == "microprocessor":
                mdef = c.o.find("microprocessor_definition")
                mc = Microcontroller(mdef, f"mc#{c.index}", http_handler=self._http)
                if lua_override:
                    for bid, s in list(mc.scripts.items()):
                        from .mc import LuaScript
                        mc.scripts[bid] = LuaScript(lua_override, s.name, self._http, mc.properties)
                if property_overrides:
                    for k, v in property_overrides.items():
                        if k in mc.properties:
                            mc.properties[k] = v
                            for bid, (t, obj) in mc.blocks.items():
                                if t == 34 and obj.get("n") == k:
                                    obj.find("v").set("value", str(v))
                self.mcs[c.index] = mc
                for name, err in mc.script_errors().items():
                    warnings.warn(f"{name}: {err}")
            elif n.startswith("gate_function"):
                self.funcs[c.index] = compile_function(c.o.get("property_text", "0"))
            elif n.startswith("button_throttle_lever"):
                self.lever_value[c.index] = _f(c.o.find("starting_lever_value"))
            elif n == "button_toggle":
                self.toggle_state[c.index] = _f(c.o.find("starting_lever_value")) > 0.5

        self._build_fans()

    # ---- setup -------------------------------------------------------------
    def _build_fans(self):
        motors = [c for c in self.comps if c.name.startswith("motor_")]
        fans = [c for c in self.comps if c.name.startswith("fan_")]
        for fan in fans:
            fi = fan.node("RPS")
            fan_rps = np.array(fan.node_world[fi]) if fi is not None else fan.vp
            driver = None
            for m in motors:
                mi = m.node("RPS")
                if mi is not None and np.abs(np.array(m.node_world[mi]) - fan_rps).sum() <= 1:
                    driver = m.index
            if driver is None:
                warnings.warn(f"fan #{fan.index} has no motor next to its RPS input; it will not spin")
            self.body.fans.append(Fan(
                comp=fan.index, motor=driver,
                pos=self.body.body_point(fan.voxel_centroid()),
                axis=fan.rot @ np.array([0.0, 1.0, 0.0]),
                thrust_full=self.p.fan_thrust_full,
            ))

    # ---- helpers -------------------------------------------------------------
    def _http(self, port, url):
        u = urlparse(url)
        self.http_rows.setdefault(u.path, []).append(parse_qs(u.query).get("d", [""])[0])
        return "ok"

    def _in(self, comp: Component, label_prefix: str, default=0.0):
        i = comp.node(label_prefix)
        if i is None:
            return default
        src = self.vehicle.wires.get((comp.index, i))
        if src is None:
            return default
        return self.node_out.get(src, default)

    def sensor_frame(self, comp: Component):
        b = self.body
        rot = b.R @ comp.rot
        pos_b = b.body_point(comp.vp)
        return rot, b.point_world(pos_b), b.point_velocity(pos_b)

    def physics_composite(self, comp: Component) -> Composite:
        rot, pos, vel = self.sensor_frame(comp)
        ex, ey, ez = euler_from_matrix(rot)
        v_loc = rot.T @ vel
        w_loc = rot.T @ self.body.w / TWO_PI
        c = Composite()
        c.numbers[0:14] = [pos[0] + self.origin[0], pos[1] + self.p.ground_alt, pos[2] + self.origin[1],
                           ex, ey, ez, *v_loc, *w_loc,
                           float(np.linalg.norm(vel)), float(np.linalg.norm(self.body.w) / TWO_PI)]
        return c

    # ---- main loop -------------------------------------------------------------
    def tick(self):
        new = {}
        b = self.body
        for c in self.comps:
            n = c.name
            if not c.nodes:
                continue
            if n == "physics_sensor":
                new[(c.index, c.node("Composite"))] = self.physics_composite(c)
            elif n == "altimeter":
                _, pos, _ = self.sensor_frame(c)
                new[(c.index, c.node("Altitude"))] = pos[1] + self.p.ground_alt
            elif n == "rotation_sensor":
                rot, _, _ = self.sensor_frame(c)
                new[(c.index, c.node("Tilt"))] = math.asin(max(-1, min(1, rot[1, 2]))) / TWO_PI
            elif n == "angular_speed_sensor":
                rot, _, _ = self.sensor_frame(c)
                new[(c.index, c.node("Angular"))] = float((rot.T @ b.w)[1]) / TWO_PI
            elif n.startswith("battery"):
                new[(c.index, c.node("Charge"))] = 1.0
            elif n == "gate_float_constant":
                new[(c.index, c.node("Constant"))] = _f(c.o.find("property_output_float_val"))
            elif n.startswith("gate_function"):
                args = [float(self._in(c, f"Input {k}")) for k in range(1, 9)]
                new[(c.index, c.node("f("))] = self.funcs[c.index](*args)
            elif n.startswith("button_throttle_lever"):
                lo = _f(c.o.find("min_lever_value"))
                hi = _f(c.o.find("max_lever_value"), 1.0)
                rate = float(c.o.get("sensitivity", 0.1)) * (hi - lo) * TICK
                v = self.lever_value[c.index]
                v += rate * (bool(self._in(c, "Up", False)) - bool(self._in(c, "Down", False)))
                self.lever_value[c.index] = v = max(lo, min(hi, v))
                new[(c.index, c.node("Throttle"))] = v
            elif n == "button_toggle":
                cur = bool(self._in(c, "External", False))
                if cur and not self.toggle_prev_in.get(c.index, False):
                    self.toggle_state[c.index] = not self.toggle_state[c.index]
                self.toggle_prev_in[c.index] = cur
                new[(c.index, c.node("Toggled"))] = self.toggle_state[c.index]
            elif n == "seat":
                for i, node in enumerate(c.nodes):
                    if node.mode == 0 and node.type in (0, 1):
                        for key, val in self.seat_controls.items():
                            if node.label.startswith(key):
                                new[(c.index, i)] = val
            elif n in ("digital_display", "dial") or n.startswith("indicator"):
                self.displays[c.index] = self._in(c, "Value")
            elif n == "microprocessor":
                mc = self.mcs[c.index]
                bridge_in = {}
                for i, node in enumerate(c.nodes):
                    if node.mode == 1:
                        src = self.vehicle.wires.get((c.index, i))
                        if src is not None and src in self.node_out:
                            bridge_in[node.bridge_id] = self.node_out[src]
                out = mc.tick(bridge_in)
                for i, node in enumerate(c.nodes):
                    if node.mode == 0 and node.bridge_id in out:
                        new[(c.index, i)] = out[node.bridge_id]
        throttles = {}
        for f in b.fans:
            if f.motor is not None:
                throttles[f.comp] = float(self._in(self.comps[f.motor], "Throttle"))
        self.motor_throttle = throttles
        self.node_out = new
        if self.on_tick:
            self.on_tick(self)
        b.step(TICK, throttles)
        self.tick_count += 1

    def state_row(self) -> dict:
        b = self.body
        ex, ey, ez = euler_from_matrix(b.R)
        w_b = b.R.T @ b.w
        lowest = (b.x[1] + (b.contact_pts @ b.R.T)[:, 1] - b.contact_r).min()
        row = {"t": self.tick_count * TICK, "height": lowest,
               "x": b.x[0], "y": b.x[1], "z": b.x[2],
               "roll": ex, "yaw": ey, "pitch": ez,
               "tilt_deg": math.degrees(math.acos(max(-1, min(1, b.R[1, 1])))),
               "vx": b.v[0], "vy": b.v[1], "vz": b.v[2],
               "wx": w_b[0], "wy": w_b[1], "wz": w_b[2]}
        for k, f in enumerate(b.fans):
            row[f"fan{k}_throttle"] = self.motor_throttle.get(f.comp, 0.0)
            row[f"fan{k}_speed"] = f.speed
            row[f"fan{k}_thrust"] = f.thrust_full * f.speed ** 2
        return row

    def run(self, seconds: float, log_every: int = 6, progress=None) -> list:
        rows = []
        for _ in range(int(round(seconds * 60))):
            self.tick()
            if self.tick_count % log_every == 0:
                rows.append(self.state_row())
                if progress:
                    progress(self)
        return rows

    def write_http_logs(self, directory: str, prefix: str = "sim"):
        """Write requests to /log... paths as CSV files like telemetry_server.py does."""
        paths = []
        for path, items in self.http_rows.items():
            if not path.startswith("/log"):
                continue
            out = os.path.join(directory, f"flight_log_{prefix}{path[4:]}.csv")
            with open(out, "w", newline="") as fh:
                w = csv.writer(fh)
                w.writerow(["wall_time"] + TELEMETRY_COLUMNS)
                for k, d in enumerate(items):
                    w.writerow([f"{k * 0.1:.3f}"] + d.split(","))
            paths.append(out)
        return paths


def write_rows(path: str, rows: list):
    if not rows:
        return
    with open(path, "w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=list(rows[0].keys()))
        w.writeheader()
        for r in rows:
            w.writerow({k: (f"{v:.5f}" if isinstance(v, float) else v) for k, v in r.items()})
