//! The world: physics, environment, vehicles and loose objects.

use crate::vehicle::VehicleSim;
use crate::{DT, g2p, p2g};
use crate::Vector;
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
    /// Rotational inertia multiplier on top of the model.
    pub inertia_scale: f32,
    /// Bullet solver iterations (Bullet's default is 10).
    pub solver_iterations: i32,
    /// Steady thrust of a Large Ducted Fan at full drive, N; other emitters scale by
    /// `force_emitter_max_force` relative to it.
    pub fan_thrust_full: f32,
    pub fan_tau_up: f32,
    pub fan_tau_down: f32,
    pub fan_exponent: f32,
    /// Shaft RPS of an electric motor at throttle 1, when the part gives no `max_motor_speed`.
    pub motor_max_rps: f32,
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
            fan_exponent: 0.5,
            motor_max_rps: 10.0,
            drive: crate::DriveParams::default(),
        }
    }
}

impl Params {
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
}

impl World {
    pub fn new(cfg: SimConfig) -> World {
        let mut phys = swb_bullet::World::new([0.0, -cfg.params.gravity, 0.0]);
        phys.set_solver_iterations(cfg.params.solver_iterations);
        let ground = cfg.ground.map(|h| phys.add_ground(h, cfg.params.friction));
        World { phys, cfg, vehicles: vec![], objects: vec![], tick: 0, ground }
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

    /// One 1/60 s tick: logic, forces, physics, sensors.
    pub fn step(&mut self) {
        for v in &mut self.vehicles {
            v.pre_step(&mut self.phys, &self.cfg);
        }
        // Bullet clears applied forces after each internal step: exactly one 1/60 s step here.
        self.phys.step(DT, 1, DT);
        for v in &mut self.vehicles {
            v.post_step(&self.phys, &self.cfg);
        }
        self.tick += 1;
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

    pub fn has_ground(&self) -> bool {
        self.ground.is_some()
    }
}
