//! The world: physics, environment, vehicles and loose objects.

use crate::vehicle::VehicleSim;
use crate::{DT, Quat as Rotation, VOXEL, Vector, g2p, p2g};
use std::collections::HashMap;
use swb_bullet::{BodyDesc, BoxShape, Inertia};
use serde::{Deserialize, Serialize};
use swb_catalog::Catalog;
use swb_vehicle::Vehicle;

/// Tunable physics parameters. Defaults: the game's constants plus the bird1 fan calibration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub gravity: f32,
    pub air_density: f32,
    pub water_density: f32,
    /// Base linear/angular damping (game: vehicle_linear_damping, vehicle_angular_damping).
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub friction: f32,
    /// Quadratic air drag per exposed square metre, N/(m/s)^2.
    pub air_drag: f32,
    /// Extra damping per submerged voxel, N/(m/s).
    pub water_drag: f32,
    /// Fraction of a submerged solid voxel's volume that displaces water.
    pub buoyancy_fill: f32,
    /// Inertia model: "compound" = Bullet's btCompoundShape inertia (bounding box, as the game
    /// gets by default), "exact" = summed per-voxel masses.
    pub inertia_model: String,
    /// Rotational inertia multiplier on top of the model (compound or exact).
    pub inertia_scale: f32,
    /// Bullet solver iterations (Bullet's default is 10).
    pub solver_iterations: i32,
    /// Steady thrust of a Large Ducted Fan at full drive, N; other emitters scale by
    /// `force_emitter_max_force` relative to it.
    pub fan_thrust_full: f32,
    pub fan_tau_up: f32,
    pub fan_tau_down: f32,
    /// Dead time (s) between a motor command and the fan starting to respond (chips, motor).
    pub fan_delay: f32,
    pub fan_exponent: f32,
    /// Aircraft propellers (force emitters with a Collective input) on electric motors. The
    /// shaft speed w (rps) is a state: the motor drives it towards throttle x max speed with
    /// a torque limited to its max_motor_force x `motor_torque_scale` (the speed loop's time
    /// below), the propeller's drag torque
    /// `prop_torque_k` x (`prop_drag` + a^2) x w^2 holds it back, and the thrust is
    /// `prop_thrust_k` x a x w^2 (N), a = `prop_base_pitch` + the blade pitch, which follows
    /// the collective with dead time `prop_delay` and lag `prop_tau`. The motor's torque is
    /// `motor_speed_gain` x its limit per rps of error from its speed target, which follows the
    /// throttle with lag `motor_tau` (s) after dead time `fan_delay` (a stiff speed servo until
    /// the torque limit); `prop_inertia` is the shaft's inertia (torque units per
    /// rps/s), which sets the spin-up time. The constants fit one reading of the cargo copter's
    /// twelfth game log (Medium motor at full throttle: about 12 kN at collective 0.01, 10.5 kN
    /// at 0.11, 8 kN at 0.25) that a later log questioned: placeholders until a log with
    /// working propellers fits them.
    /// Optional electric shaft acceleration (RPS/s at full throttle). Zero uses the speed servo.
    pub prop_accel: f32,
    /// Linear coast-down rate (1/s) for the acceleration model.
    pub prop_coast: f32,
    /// Optional cubic drag in the acceleration model (RPS loss per second per RPS cubed).
    pub prop_coast_cubic: f32,
    pub prop_thrust_k: f32,
    pub prop_torque_k: f32,
    pub prop_base_pitch: f32,
    pub prop_drag: f32,
    pub prop_inertia: f32,
    pub motor_torque_scale: f32,
    pub motor_speed_gain: f32,
    pub motor_tau: f32,
    pub prop_tau: f32,
    pub prop_delay: f32,
    /// Shaft RPS of an electric motor at throttle 1, when the part gives no `max_motor_speed`.
    pub motor_max_rps: f32,
    /// Propellers on electric motors (the game's model): the share of a motor's step towards
    /// 20 rps that its electric network supplies (0.758 measured on a full battery).
    pub motor_supply: f32,
    /// Wind: mean speed (m/s), the compass heading it blows towards (degrees, 0 = north = +z,
    /// 90 = east = +x), and gusts as a fraction of the mean speed (a fixed mix of slow and fast
    /// swells, so runs repeat). Wind pushes vehicle bodies through air drag on their speed
    /// relative to the air, at the centre of their voxels (not their centre of mass), so it
    /// also tips them.
    pub wind_speed: f32,
    pub wind_heading: f32,
    pub wind_gust: f32,
    /// Physics sensor dropouts, as seen in the game when its power runs low: for
    /// `sensor_glitch_len` seconds every `sensor_glitch_period` seconds (first one at
    /// `sensor_glitch_start`) the composite reports height 0 and roll and pitch at +-pi (the
    /// rates stay right). 0 = never.
    pub sensor_glitch_period: f32,
    pub sensor_glitch_len: f32,
    pub sensor_glitch_start: f32,
    /// What batteries report on their Charge output (the electric network is not simulated).
    pub battery_charge: f32,
    /// Jet engines: thrust of one exhaust at full spool at sea level (N), spool-up and
    /// spool-down time constants (s).
    pub jet_thrust_full: f32,
    pub jet_spool_up: f32,
    pub jet_spool_down: f32,
    /// Control surface deflection (rad) at an input of 1, and the air density's fall with
    /// height (scale height in m, 0 = constant density).
    pub control_surface_deflection: f32,
    pub air_scale_height: f32,
    /// m^2 per unit of a surface part's `rudder_surface_area`.
    pub surface_area_unit: f32,
    /// Camber lift of the main wing sections: the normal force coefficient at zero angle of
    /// attack (the aerofoil's lift; the game's value is not known).
    pub wing_camber: f32,
    /// Positive selects speed A / B = a / b, zero keeps the legacy B / A convention.
    pub gearbox_a_fast: f32,
    /// Engines, shafts, gearboxes, clutches, wheels.
    pub drive: crate::DriveParams,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            gravity: 10.0,
            air_density: 1.225,
            water_density: 1000.0,
            linear_damping: 0.1,
            angular_damping: 0.1,
            friction: 0.8,
            air_drag: 0.6,
            water_drag: 40.0,
            buoyancy_fill: 1.0,
            inertia_model: "compound".into(),
            inertia_scale: 1.0,
            solver_iterations: 10,
            fan_thrust_full: 22115.0,
            fan_tau_up: 0.5,
            fan_tau_down: 1.0,
            fan_delay: 0.0,
            fan_exponent: 0.5,
            prop_accel: 0.0,
            prop_coast: 0.0,
            prop_coast_cubic: 0.0,
            prop_thrust_k: 823.0,
            prop_torque_k: 430.0,
            prop_base_pitch: 0.17,
            prop_drag: 0.025,
            prop_inertia: 500.0,
            motor_torque_scale: 1.0,
            motor_speed_gain: 4.0,
            motor_tau: 0.3,
            prop_tau: 0.2,
            prop_delay: 0.1,
            motor_max_rps: 10.0,
            motor_supply: 0.758,
            wind_speed: 0.0,
            wind_heading: 90.0,
            wind_gust: 0.0,
            sensor_glitch_period: 0.0,
            sensor_glitch_len: 0.0,
            sensor_glitch_start: 15.0,
            battery_charge: 1.0,
            jet_thrust_full: 30000.0,
            jet_spool_up: 3.0,
            jet_spool_down: 2.0,
            control_surface_deflection: 0.5,
            air_scale_height: 0.0,
            surface_area_unit: 0.1,
            wing_camber: 0.25,
            gearbox_a_fast: 0.0,
            drive: crate::DriveParams::default(),
        }
    }
}

impl Params {
    /// Overrides number parameters by field name (`fan_delay`, `wind_speed`, ...); an unknown
    /// name or a non-number field is an error and changes nothing.
    pub fn set_numbers<'a>(&mut self, kv: impl IntoIterator<Item = (&'a String, &'a f32)>) -> Result<(), String> {
        let mut p = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        for (k, x) in kv {
            if p.get(k).is_none_or(|v| !v.is_number()) {
                return Err(format!("no number parameter `{k}`"));
            }
            p[k] = serde_json::json!(x);
        }
        *self = serde_json::from_value(p).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Wind velocity at a time (s), game coordinates (m/s).
    pub fn wind_at(&self, t: f32) -> [f32; 3] {
        if self.wind_speed == 0.0 {
            return [0.0; 3];
        }
        let swell = (t * 0.83).sin() * 0.5 + (t * 2.03 + 1.0).sin() * 0.3 + (t * 5.1 + 2.0).sin() * 0.2;
        let speed = self.wind_speed * (1.0 + self.wind_gust * swell);
        let heading = (self.wind_heading + 15.0 * self.wind_gust * (t * 0.37).sin()).to_radians();
        [speed * heading.sin(), 0.0, speed * heading.cos()]
    }

    /// Defaults with the catalog's world constants applied.
    pub fn from_catalog(cat: &Catalog) -> Self {
        let d = Params::default();
        Params {
            gravity: cat.constant("gravity", d.gravity as f64) as f32,
            air_density: cat.constant("air_density", d.air_density as f64) as f32,
            water_density: cat.constant("water_density", d.water_density as f64) as f32,
            linear_damping: cat.constant("vehicle_linear_damping", d.linear_damping as f64) as f32,
            angular_damping: cat.constant("vehicle_angular_damping", d.angular_damping as f64) as f32,
            friction: cat.constant("vehicle_friction", d.friction as f64) as f32,
            ..d
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SimConfig {
    /// Ground height (game y), or none for open water/air.
    pub ground: Option<f32>,
    /// Sea level (game y), or none.
    pub water: Option<f32>,
    /// Where the vehicle's origin starts (game coordinates); `None` = on the ground at (0, 0).
    pub spawn: Option<[f32; 3]>,
    pub params: Params,
}

impl Default for SimConfig {
    fn default() -> Self {
        SimConfig { ground: Some(0.0), water: None, spawn: None, params: Params::default() }
    }
}

/// A loose object (a dropped box).
pub struct Object {
    pub body: usize,
    pub half: [f32; 3],
    pub color: [u8; 3],
}

/// A snapshot for viewers and logs.
#[derive(Debug, Clone, Serialize)]
pub struct Frame {
    pub tick: u64,
    pub time: f64,
    /// Per vehicle, per body: physics-space position and rotation quaternion (x, y, z, w).
    pub vehicles: Vec<Vec<([f32; 3], [f32; 4])>>,
    pub objects: Vec<([f32; 3], [f32; 4])>,
    /// Per vehicle, per wheel: centre, orientation, radius, width.
    pub wheels: Vec<Vec<([f32; 3], [f32; 4], f32, f32)>>,
}

pub struct World {
    pub phys: swb_bullet::World,
    pub cfg: SimConfig,
    pub vehicles: Vec<VehicleSim>,
    pub objects: Vec<Object>,
    pub tick: u64,
    ground: Option<usize>,
    /// Active Mag-All fixed constraints keyed by `(vehicle_body, target_body)` -> `(joint, refcount)`.
    mag_locks: HashMap<(usize, usize), (usize, usize)>,
}

impl World {
    pub fn new(cfg: SimConfig) -> World {
        let mut phys = swb_bullet::World::new([0.0, -cfg.params.gravity, 0.0]);
        phys.set_solver_iterations(cfg.params.solver_iterations);
        let ground = cfg.ground.map(|h| phys.add_ground(h, cfg.params.friction));
        World { phys, cfg, vehicles: vec![], objects: vec![], tick: 0, ground, mag_locks: HashMap::new() }
    }

    pub fn time(&self) -> f64 {
        self.tick as f64 * DT as f64
    }

    /// Adds a vehicle; returns its index.
    pub fn spawn(&mut self, v: &Vehicle, cat: &Catalog, name: &str) -> anyhow::Result<usize> {
        let sim = VehicleSim::build(v, cat, name, &mut self.phys, &self.cfg)?;
        self.vehicles.push(sim);
        Ok(self.vehicles.len() - 1)
    }

    /// Drops a box (half extents in metres) at a game-space position.
    pub fn drop_box(&mut self, at: [f32; 3], half: [f32; 3], mass: f32, vel: [f32; 3]) -> usize {
        let p = g2p(at);
        let body = self.phys.add_body(&BodyDesc {
            boxes: &[BoxShape { center: [0.0; 3], half }],
            mass,
            com: [0.0; 3],
            origin: [p.x, p.y, p.z],
            linear_damping: 0.0,
            angular_damping: 0.0,
            friction: self.cfg.params.friction,
            restitution: 0.0,
            inertia: Inertia::Compound,
        });
        let v = g2p(vel);
        if v.length() > 0.0 {
            self.phys.impulse(body, (v * mass).to_array(), [p.x, p.y, p.z]);
        }
        let colors = [[230, 120, 40], [60, 160, 220], [120, 200, 90], [220, 70, 110]];
        self.objects.push(Object { body, half, color: colors[self.objects.len() % colors.len()] });
        self.objects.len() - 1
    }

    /// Pushes a vehicle body: an impulse (N·s, game space) at a game-space point.
    pub fn push(&mut self, vehicle: usize, impulse: [f32; 3], at: Option<[f32; 3]>) {
        let Some(v) = self.vehicles.get(vehicle) else { return };
        let Some(&h) = v.bodies.first() else { return };
        let at = match at {
            Some(p) => g2p(p).to_array(),
            None => self.phys.com_world(h),
        };
        self.phys.impulse(h, g2p(impulse).to_array(), at);
    }

    /// Whether the world has run `MAX_TICKS` (an hour of game time) and stopped.
    pub fn at_limit(&self) -> bool {
        self.tick >= crate::MAX_TICKS
    }

    /// One 1/60 s tick (logic, forces, physics, sensors); does nothing once the world has run `MAX_TICKS`.
    pub fn step(&mut self) {
        if self.at_limit() {
            return;
        }
        for v in &mut self.vehicles {
            v.pre_step(&mut self.phys, &self.cfg);
        }
        self.update_magalls();
        // Bullet clears applied forces after each internal step: exactly one 1/60 s step here.
        self.phys.step(DT, 1, DT);
        for v in &mut self.vehicles {
            v.post_step(&self.phys, &self.cfg);
        }
        self.tick += 1;
    }

    fn update_magalls(&mut self) {
        for v in &mut self.vehicles {
            for m in &mut v.magalls {
                let st = self.phys.state(v.bodies[m.body]);
                m.tip_world = p2g(Vector::from(st.pos) + Rotation::from_array(st.rot) * m.tip_local);
            }
        }
        for v in &mut self.vehicles {
            for m in &mut v.magalls {
                if !m.active {
                    if let Some(tb) = m.attached_body.take() {
                        m.force = 0.0;
                        let key = (v.bodies[m.body], tb);
                        if let Some(entry) = self.mag_locks.get_mut(&key) {
                            entry.1 -= 1;
                            if entry.1 == 0 {
                                let (j, _) = self.mag_locks.remove(&key).unwrap();
                                self.phys.remove_joint(j);
                            }
                        }
                    }
                }
            }
        }
        let needs_attach = self.vehicles.iter().any(|v| v.magalls.iter().any(|m| m.active && m.attached_body.is_none()));
        if !needs_attach {
            return;
        }
        let obj_poses: Vec<(usize, Vector, Rotation, [f32; 3])> = self
            .objects
            .iter()
            .map(|o| {
                let st = self.phys.state(o.body);
                (o.body, Vector::from(st.pos), Rotation::from_array(st.rot), o.half)
            })
            .collect();
        let mut veh_bodies: Vec<(usize, usize, Vector, Rotation, Vec<Vector>)> = vec![];
        for (vi, v) in self.vehicles.iter().enumerate() {
            for (bi, &bh) in v.bodies.iter().enumerate() {
                let st = self.phys.state(bh);
                veh_bodies.push((vi, bh, Vector::from(st.pos), Rotation::from_array(st.rot), v.body_voxels[bi].clone()));
            }
        }
        for (vi, v) in self.vehicles.iter_mut().enumerate() {
            for m in &mut v.magalls {
                if !m.active || m.attached_body.is_some() {
                    continue;
                }
                let vb = v.bodies[m.body];
                let st = self.phys.state(vb);
                let tip_w = Vector::from(st.pos) + Rotation::from_array(st.rot) * m.tip_local;
                let mut best: Option<(f32, usize)> = None;
                for &(ob, op, oq, half) in &obj_poses {
                    let pl = oq.inverse() * (tip_w - op);
                    let d = (pl.abs() - Vector::from(half)).max(Vector::ZERO).length();
                    if d <= 0.45 && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, ob));
                    }
                }
                for (ovi, ob, op, oq, vox) in &veh_bodies {
                    if *ovi == vi {
                        continue;
                    }
                    let pl = oq.inverse() * (tip_w - *op);
                    let mut min_d = f32::INFINITY;
                    for c in vox {
                        let d = ((pl - *c).abs() - Vector::splat(VOXEL * 0.5)).max(Vector::ZERO).length();
                        if d < min_d {
                            min_d = d;
                        }
                    }
                    if min_d <= 0.45 && best.is_none_or(|(bd, _)| min_d < bd) {
                        best = Some((min_d, *ob));
                    }
                }
                if let Some((_, tb)) = best {
                    let key = (vb, tb);
                    match self.mag_locks.get_mut(&key) {
                        Some(entry) => entry.1 += 1,
                        None => {
                            let j = self.phys.fixed(vb, tb);
                            self.mag_locks.insert(key, (j, 1));
                        }
                    }
                    m.attached_body = Some(tb);
                    m.force = self.phys.mass(tb) * self.cfg.params.gravity;
                }
            }
        }
    }

    pub fn run(&mut self, seconds: f64) {
        let n = (seconds / DT as f64).round() as u64;
        for _ in 0..n {
            self.step();
        }
    }

    pub fn frame(&self) -> Frame {
        let pose = |h: usize| -> ([f32; 3], [f32; 4]) {
            let s = self.phys.state(h);
            (s.pos, s.rot)
        };
        Frame {
            tick: self.tick,
            time: self.time(),
            vehicles: self.vehicles.iter().map(|v| v.bodies.iter().map(|h| pose(*h)).collect()).collect(),
            objects: self.objects.iter().map(|o| pose(o.body)).collect(),
            wheels: self.vehicles.iter().map(|v| v.wheel_poses(&self.phys, &self.cfg)).collect(),
        }
    }

    /// Game-space position of a vehicle's main body origin.
    pub fn vehicle_position(&self, i: usize) -> [f32; 3] {
        let h = self.vehicles[i].bodies[0];
        p2g(Vector::from(self.phys.state(h).pos))
    }

    /// Game-space position of a loose object's centre.
    pub fn object_position(&self, i: usize) -> [f32; 3] {
        let h = self.objects[i].body;
        p2g(Vector::from(self.phys.state(h).pos))
    }

    pub fn has_ground(&self) -> bool {
        self.ground.is_some()
    }
}
