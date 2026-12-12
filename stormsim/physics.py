"""Rigid-body physics for a whole vehicle treated as one body.

Frames: vehicle (voxel) axes are body axes; world y is up and the ground is
the plane y = 0. Rotations follow the right-hand rule, which matches the
signs the in-game physics sensor reports (checked against flight logs).
"""
from __future__ import annotations

import math
from dataclasses import dataclass, field

import numpy as np

from .vehicle import VOXEL, Vehicle

G = 9.81


# ---- quaternion helpers (w, x, y, z) -----------------------------------
def q_mul(a, b):
    aw, ax, ay, az = a
    bw, bx, by, bz = b
    return np.array([aw * bw - ax * bx - ay * by - az * bz,
                     aw * bx + ax * bw + ay * bz - az * by,
                     aw * by - ax * bz + ay * bw + az * bx,
                     aw * bz + ax * by - ay * bx + az * bw])


def q_to_mat(q):
    w, x, y, z = q
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)],
                     [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)],
                     [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)]])


def q_from_axis_angle(axis, angle):
    axis = np.asarray(axis, float)
    n = np.linalg.norm(axis)
    if n < 1e-12 or abs(angle) < 1e-12:
        return np.array([1.0, 0, 0, 0])
    axis = axis / n
    s = math.sin(angle / 2)
    return np.array([math.cos(angle / 2), *(axis * s)])


def euler_from_matrix(m):
    """Angles the way the physics sensor reports them (radians):
    x: about the x axis, positive lowers the +z side,
    y: heading about the vertical axis,
    z: about the z axis, positive raises the +x side."""
    xb, yb, zb = m[:, 0], m[:, 1], m[:, 2]
    ex = math.atan2(-zb[1], yb[1])
    ez = math.asin(max(-1.0, min(1.0, xb[1])))
    ey = math.atan2(-xb[2], xb[0])
    return ex, ey, ez


def matrix_from_euler(ex, ey, ez):
    """Inverse of euler_from_matrix for building initial states from logs."""
    ry = q_from_axis_angle([0, 1, 0], ey)
    rz = q_from_axis_angle([0, 0, 1], ez)
    rx = q_from_axis_angle([1, 0, 0], ex)
    return q_to_mat(q_mul(q_mul(ry, rz), rx))


@dataclass
class Fan:
    comp: int              # component index of the fan
    motor: int | None      # component index of the motor driving it
    pos: np.ndarray        # body-frame position relative to the centre of mass (m)
    axis: np.ndarray       # body-frame thrust direction
    thrust_full: float     # steady thrust at motor throttle 1 (N)
    speed: float = 0.0     # normalised rotor speed, steady state speed^2 = throttle^p
    spin: float = 0.0      # +1/-1 rotation sense for reaction torque, 0 = ignore


@dataclass
class Params:
    # fan_large model, see Fan; tau_* are the spin-up / spin-down time scales (s)
    fan_thrust_full: float = 60000.0
    fan_tau_up: float = 1.5
    fan_tau_down: float = 3.0
    fan_exponent: float = 1.0
    fan_yaw_torque: float = 0.0       # reaction torque per newton of thrust (N*m/N)
    drag_lin: float = 50.0            # N per m/s
    drag_quad: float = 20.0           # N per (m/s)^2
    rot_drag_lin: float = 2000.0      # N*m per rad/s
    rot_drag_quad: float = 0.0
    ground_k: float = 2.0e6           # total ground stiffness (N/m), spread over contact points
    ground_damping: float = 0.5       # damping ratio of the ground contact
    ground_friction: float = 0.8
    ground_alt: float = 0.0           # altitude (m above sea level) of the ground plane
    substeps: int = 4
    inertia_scale: float = 1.0
    com_shift_x: float = 0.0          # calibrated correction of the centre of mass (m)
    com_shift_z: float = 0.0

    @classmethod
    def from_dict(cls, d):
        p = cls()
        for k, v in d.items():
            if hasattr(p, k):
                setattr(p, k, type(getattr(p, k))(v))
        return p


class Body:
    def __init__(self, vehicle: Vehicle, params: Params):
        self.p = params
        comps = vehicle.components
        masses = np.array([c.definition.mass for c in comps])
        cents = np.array([c.voxel_centroid() for c in comps]) * VOXEL
        self.mass = float(masses.sum())
        self.com_voxel = (cents * masses[:, None]).sum(0) / self.mass / VOXEL
        self.com_voxel += np.array([params.com_shift_x, 0.0, params.com_shift_z]) / VOXEL
        com = self.com_voxel * VOXEL
        inertia = np.zeros((3, 3))
        for c, m, x in zip(comps, masses, cents):
            r = x - com
            inertia += m * (np.dot(r, r) * np.eye(3) - np.outer(r, r))
            size = (np.array(c.definition.voxel_max) - np.array(c.definition.voxel_min) + 1) * VOXEL
            box = m / 12 * np.diag([size[1] ** 2 + size[2] ** 2, size[0] ** 2 + size[2] ** 2, size[0] ** 2 + size[1] ** 2])
            inertia += c.rot @ box @ c.rot.T
        self.inertia = inertia * params.inertia_scale
        self.inv_inertia = np.linalg.inv(self.inertia)

        # contact spheres: every voxel centre of small parts, box corners of large ones
        pts = []
        for c in comps:
            lo, hi = np.array(c.definition.voxel_min), np.array(c.definition.voxel_max)
            if np.all(hi == lo):
                pts.append(c.vp)
            else:
                pts.extend(c.voxel_corners())
        self.contact_pts = (np.array(pts) - self.com_voxel) * VOXEL
        self.contact_r = VOXEL / 2

        self.fans: list[Fan] = []
        self.reset()

    def body_point(self, voxel_pos) -> np.ndarray:
        return (np.asarray(voxel_pos, float) - self.com_voxel) * VOXEL

    def reset(self, height_clearance=0.0):
        """Place the vehicle level with its lowest point on the ground."""
        self.q = np.array([1.0, 0, 0, 0])
        self.R = np.eye(3)
        lowest = (self.contact_pts[:, 1] - self.contact_r).min()
        self.n_bottom = int((self.contact_pts[:, 1] - self.contact_r < lowest + 1e-6).sum())
        self.x = np.array([0.0, -lowest + height_clearance, 0.0])
        self.v = np.zeros(3)
        self.w = np.zeros(3)  # angular velocity, world frame (rad/s)
        for f in self.fans:
            f.speed = 0.0

    # ---- state helpers --------------------------------------------------
    def point_world(self, body_pt):
        return self.x + self.R @ body_pt

    def point_velocity(self, body_pt):
        return self.v + np.cross(self.w, self.R @ body_pt)

    # ---- simulation -------------------------------------------------------
    def fan_target(self, throttle):
        u = max(0.0, min(1.0, throttle))
        return u ** self.p.fan_exponent

    def step(self, dt, motor_throttle: dict):
        p = self.p
        n = max(1, p.substeps)
        h = dt / n
        for _ in range(n):
            force = np.array([0.0, -G * self.mass, 0.0])
            torque = np.zeros(3)  # world frame, about the centre of mass
            for f in self.fans:
                target = self.fan_target(motor_throttle.get(f.comp, 0.0))
                s2 = f.speed * f.speed
                tau = p.fan_tau_up if target > s2 else p.fan_tau_down
                f.speed = max(0.0, f.speed + (target - s2) / tau * h)
                thrust = f.thrust_full * f.speed * f.speed
                axis_w = self.R @ f.axis
                r_w = self.R @ f.pos
                force = force + thrust * axis_w
                torque = torque + np.cross(r_w, thrust * axis_w) + f.spin * p.fan_yaw_torque * thrust * axis_w
            speed = np.linalg.norm(self.v)
            force -= (p.drag_lin + p.drag_quad * speed) * self.v
            wn = np.linalg.norm(self.w)
            torque -= (p.rot_drag_lin + p.rot_drag_quad * wn) * self.w

            # ground contact
            rw = self.contact_pts @ self.R.T
            py = self.x[1] + rw[:, 1] - self.contact_r
            hit = py < 0
            if hit.any():
                k = p.ground_k / self.n_bottom  # resting on its base gives the full stiffness
                c = 2 * p.ground_damping * math.sqrt(p.ground_k * self.mass) / max(1, hit.sum())
                r_hit = rw[hit]
                vel = self.v + np.cross(self.w, r_hit)
                normal = np.maximum(0.0, -k * py[hit] - c * vel[:, 1])
                f_pts = np.zeros_like(r_hit)
                f_pts[:, 1] = normal
                vt = vel.copy()
                vt[:, 1] = 0
                vt_n = np.linalg.norm(vt, axis=1)
                f_pts -= (p.ground_friction * normal / np.maximum(vt_n, 0.05))[:, None] * vt
                force = force + f_pts.sum(0)
                torque = torque + np.cross(r_hit, f_pts).sum(0)

            # integrate (semi-implicit Euler)
            self.v = self.v + force / self.mass * h
            self.x = self.x + self.v * h
            i_world = self.R @ self.inertia @ self.R.T
            i_world_inv = self.R @ self.inv_inertia @ self.R.T
            alpha = i_world_inv @ (torque - np.cross(self.w, i_world @ self.w))
            self.w = self.w + alpha * h
            self.q = q_mul(q_from_axis_angle(self.w, np.linalg.norm(self.w) * h), self.q)
            self.q /= np.linalg.norm(self.q)
            self.R = q_to_mat(self.q)
