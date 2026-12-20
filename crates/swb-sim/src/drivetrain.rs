//! Drivetrain: modular engines, shafts (power networks), gearboxes, clutches and wheels.
//!
//! A model, not the game's code: its numbers are chosen to give plausible behaviour and are
//! all in [`DriveParams`], to be calibrated against the game.
//!
//! - **Shafts.** Each power network (parts touching through transfer surfaces, see
//!   `swbl::pipes`) is a shaft with its own speed. Gearboxes couple two shafts rigidly with the
//!   selected ratio, so shafts joined by gearboxes turn as one *group*; when a gearbox switches,
//!   the group is rebuilt and keeps its angular momentum.
//! - **Engines.** Adjacent `modular_engine_*` blocks with a crankshaft are one engine. Torque
//!   grows with the cylinder count and the air and fuel manifold throttles, and falls with speed;
//!   friction rises with speed. Cylinders fire above `fire_rps`; starters add torque below
//!   `starter_rps`. The engine's clutch couples it to the clutch's shaft with
//!   `clutch_torque × pressure`, slipping above that.
//! - **Wheels.** Advanced wheels are raycast against the ground: a spring-damper suspension,
//!   and tyre friction (longitudinal and lateral, within μ·N) solved together with the shafts as
//!   impulses each tick, then applied to the vehicle body as forces. A wheel on a shaft turns
//!   with it; brakes act on the wheel; steering turns its heading.
//!
//! Gearbox convention (unverified in game): `gear_ratio_*` index i means a:b from
//! [`RATIOS`]; the shaft on RPS A turns at `ω_B · b / a` (A is the slow side for a > b).
//! Set gearbox_a_fast for the opposite convention when testing shaft direction.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use swb_catalog::Catalog;
use swb_vehicle::{CompRef, Vehicle};

use crate::{DT, Quat as Rotation, Vector};

/// `gear_ratio_1/2` index -> (a, b).
pub const RATIOS: [(f32, f32); 8] = [(1.0, -1.0), (1.0, 1.0), (6.0, 5.0), (3.0, 2.0), (9.0, 5.0), (2.0, 1.0), (5.0, 2.0), (3.0, 1.0)];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DriveParams {
    /// Peak torque per 1x1 cylinder at full throttle, N·m.
    pub cylinder_torque: f32,
    /// Speed where combustion torque falls to zero, rps.
    pub engine_max_rps: f32,
    /// Below this the cylinders do not fire, rps.
    pub fire_rps: f32,
    /// Friction per cylinder: constant and per rps, N·m.
    pub friction_base: f32,
    pub friction_per_rps: f32,
    /// Best fuel/air throttle ratio (fuel throttle = ratio × air throttle).
    pub fuel_air_ratio: f32,
    /// Starter torque each, N·m, full below `starter_rps`, none above twice that.
    pub starter_torque: f32,
    pub starter_rps: f32,
    /// Inertia of a crankshaft block, a 1x1 flywheel, a shaft part, kg·m².
    pub crank_inertia: f32,
    pub flywheel_inertia: f32,
    pub shaft_inertia: f32,
    /// Torque a fully closed clutch transmits, N·m: well above engine torque, so a clutch closed
    /// at the wrong moment stalls the engine, as in the game.
    pub clutch_torque: f32,
    /// Wheels: inertia kg·m², tyre friction coefficient, brake torque N·m, steering angle rad.
    pub wheel_inertia: f32,
    pub tyre_mu: f32,
    pub brake_torque: f32,
    pub steer_angle: f32,
    /// Suspension: static compression as a fraction of travel, damping ratio.
    pub sag: f32,
    pub damping_ratio: f32,
    /// Rolling resistance coefficient.
    pub rolling: f32,
    /// Scale factor on catalog `max_motor_force` for electric motors driving shafts, N·m.
    pub electric_motor_torque_scale: f32,
    /// Impulse solver iterations per tick.
    pub iterations: usize,
}

impl Default for DriveParams {
    fn default() -> Self {
        DriveParams {
            cylinder_torque: 30.0,
            engine_max_rps: 30.0,
            fire_rps: 1.5,
            friction_base: 0.4,
            friction_per_rps: 0.15,
            fuel_air_ratio: 0.5,
            starter_torque: 30.0,
            starter_rps: 3.0,
            crank_inertia: 0.02,
            flywheel_inertia: 5.0,
            shaft_inertia: 0.01,
            clutch_torque: 8000.0,
            wheel_inertia: 1.2,
            tyre_mu: 1.0,
            brake_torque: 1500.0,
            steer_angle: 0.6,
            sag: 0.35,
            damping_ratio: 0.5,
            rolling: 0.015,
            electric_motor_torque_scale: 0.5,
            iterations: 10,
        }
    }
}

/// What the drivetrain reads from the logic each tick, by part index.
pub(crate) trait Inputs {
    fn num(&self, part: usize, key: &str) -> f32;
    fn on(&self, part: usize, key: &str) -> bool;
}

pub(crate) struct Engine {
    pub name: String,
    pub cylinders: f32,
    pub inertia: f32,
    /// rad/s
    pub omega: f32,
    pub air: Vec<usize>,
    pub fuel: Vec<usize>,
    pub starters: Vec<usize>,
    /// (clutch part, its shaft)
    pub clutch: Option<(usize, usize)>,
    /// Parts whose RPS output reports the engine speed (crankshafts, flywheels).
    pub rps_parts: Vec<usize>,
    pub torque: f32,
    pub firing: bool,
}

struct Gearbox {
    part: usize,
    a: usize,
    b: usize,
    r1: (f32, f32),
    r2: (f32, f32),
}

/// A clutch between two shafts (`torque_clutch`).
struct ShaftClutch {
    part: usize,
    a: usize,
    b: usize,
}

pub(crate) struct Wheel {
    pub name: String,
    pub part: usize,
    pub body: usize,
    pub shaft: Option<usize>,
    /// Hub (suspension top) in vehicle physics coordinates, and outward axle direction.
    pub hub: Vector,
    #[allow(dead_code)]
    pub out: Vector,
    pub radius: f32,
    pub travel: f32,
    /// Suspension stiffness and damping relative to the part's defaults (`stiffness_factor`
    /// 0.17, `damping_factor` 0.01 for the suspension wheels).
    pub stiffness: f32,
    pub damping: f32,
    pub steers: bool,
    /// Mirrored wheel (`t="2"`, the game's right-hand wheels): turns right for +1 steering, a
    /// plain one left (as in game).
    pub mirror: bool,
    /// Own spin (rad/s) when not on a shaft.
    pub omega: f32,
    pub compression: f32,
    /// Compression has been measured once (no damper kick from the spawn's compression).
    pub primed: bool,
    pub contact: bool,
    pub steer: f32,
    pub load: f32,
    /// Tyre force along the wheel's heading and sideways, N.
    pub force: f32,
    pub side: f32,
    /// Spin angle (rad), for viewers.
    pub angle: f32,
    pub width: f32,
}

/// An electric motor driving a power shaft (`motor_small`, `motor_medium`, `motor_large`).
pub(crate) struct ElectricMotor {
    pub name: String,
    pub part: usize,
    pub shaft: usize,
    pub max_rps: f32,
    pub max_torque: f32,
    pub rps: f32,
    pub torque: f32,
}

pub struct Drivetrain {
    pub(crate) engines: Vec<Engine>,
    pub(crate) electric_motors: Vec<ElectricMotor>,
    gearboxes: Vec<Gearbox>,
    prop_shafts: Vec<(usize, usize)>,
    /// Propeller part, electric motor part, and signed output/input speed ratio.
    pub(crate) geared_props: Vec<(usize, usize, f32)>,
    /// Every electric motor that turns a propeller: propeller part, motor part, propeller speed
    /// over motor speed, and whether a gearbox lies between them.
    pub(crate) prop_drive: Vec<(usize, usize, f32, bool)>,
    clutches: Vec<ShaftClutch>,
    pub(crate) wheels: Vec<Wheel>,
    /// Per shaft: inertia and speed (rad/s).
    shaft_j: Vec<f32>,
    pub(crate) shaft_w: Vec<f32>,
}

impl Drivetrain {
    pub fn is_empty(&self) -> bool {
        self.engines.is_empty() && self.electric_motors.is_empty() && self.wheels.is_empty()
    }

    /// `parts[i]` = (component, body index, part name).
    pub(crate) fn build(v: &Vehicle, cat: &Catalog, parts: &[(CompRef, usize, String)], prm: &DriveParams, gearbox_a_fast: bool) -> Drivetrain {
        let nets = swbl::pipes::networks(v, cat);
        // Shafts: power networks, numbered compactly.
        let mut shaft_of_root: HashMap<usize, usize> = HashMap::new();
        let mut shaft_j = vec![];
        for (i, e) in nets.ends.iter().enumerate() {
            if e.kind != 1 {
                continue;
            }
            let root = nets.net[i];
            if !shaft_of_root.contains_key(&root) {
                shaft_of_root.insert(root, shaft_j.len());
                shaft_j.push(prm.shaft_inertia * (1 + nets.pipe_count(root)) as f32);
            }
        }
        // Shaft of a part's power node end(s), preferring ends that reach other parts.
        let end_shafts = |comp: CompRef, label: Option<&str>| -> Vec<usize> {
            let p = cat.part(&v.component(comp).part);
            let mut out = vec![];
            for (i, e) in nets.ends.iter().enumerate() {
                if e.comp != comp || e.kind != 1 {
                    continue;
                }
                if let (Some(l), Some(p), Some(n)) = (label, p, e.node) {
                    if !p.nodes[n].label.eq_ignore_ascii_case(l) {
                        continue;
                    }
                }
                let root = nets.net[i];
                let shared = nets.ends.iter().enumerate().any(|(j, f)| nets.net[j] == root && f.comp != comp);
                let s = shaft_of_root[&root];
                if shared {
                    out.insert(0, s);
                } else {
                    out.push(s);
                }
            }
            out
        };

        // Engines: adjacent modular engine blocks (gearboxes are separate parts).
        let is_engine_part = |id: &str| id.starts_with("modular_engine_") && !id.starts_with("modular_engine_gearbox");
        let mut cell: HashMap<(usize, [i32; 3]), usize> = HashMap::new();
        for (pi, (comp, _, _)) in parts.iter().enumerate() {
            let c = v.component(*comp);
            if !is_engine_part(&c.part) {
                continue;
            }
            let Some(p) = cat.part(&c.part) else { continue };
            let vox: Vec<[i32; 3]> = p.voxels.iter().filter(|x| x.flags & 1 != 0).map(|x| x.pos).collect();
            for l in if vox.is_empty() { vec![[0, 0, 0]] } else { vox } {
                cell.insert((comp.0, c.to_vehicle(l)), pi);
            }
        }
        let mut uf: Vec<usize> = (0..parts.len()).collect();
        fn find(uf: &mut [usize], mut x: usize) -> usize {
            while uf[x] != x {
                uf[x] = uf[uf[x]];
                x = uf[x];
            }
            x
        }
        for (&(b, p), &pi) in &cell {
            for d in [[1, 0, 0], [0, 1, 0], [0, 0, 1]] {
                if let Some(&pj) = cell.get(&(b, [p[0] + d[0], p[1] + d[1], p[2] + d[2]])) {
                    let (ra, rb) = (find(&mut uf, pi), find(&mut uf, pj));
                    uf[ra] = rb;
                }
            }
        }
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        let members: HashSet<usize> = cell.values().copied().collect();
        let mut members: Vec<usize> = members.into_iter().collect();
        members.sort();
        for pi in members {
            let r = find(&mut uf, pi);
            groups.entry(r).or_default().push(pi);
        }
        let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
        groups.sort();
        let mut engines = vec![];
        for g in groups {
            let id = |pi: usize| v.component(parts[pi].0).part.clone();
            if !g.iter().any(|&pi| id(pi).starts_with("modular_engine_crankshaft")) {
                continue;
            }
            let mut e = Engine {
                name: format!("engine_{}", engines.len() + 1),
                cylinders: 0.0,
                inertia: 0.0,
                omega: 0.0,
                air: vec![],
                fuel: vec![],
                starters: vec![],
                clutch: None,
                rps_parts: vec![],
                torque: 0.0,
                firing: false,
            };
            for &pi in &g {
                let pid = id(pi);
                match pid.as_str() {
                    "modular_engine_cylinder_straight" => e.cylinders += 1.0,
                    "modular_engine_piston_3x3" => e.cylinders += 9.0,
                    "modular_engine_piston_5x5" => e.cylinders += 25.0,
                    "modular_engine_air_manifold" => e.air.push(pi),
                    "modular_engine_intake_manifold" => e.fuel.push(pi),
                    "modular_engine_starter" => e.starters.push(pi),
                    "modular_engine_clutch" | "modular_engine_clutch_3x3" | "modular_engine_clutch_5x5" => {
                        if let Some(&s) = end_shafts(parts[pi].0, None).first() {
                            e.clutch = Some((pi, s));
                        }
                    }
                    _ => {}
                }
                if pid.starts_with("modular_engine_crankshaft") {
                    e.inertia += prm.crank_inertia;
                    e.rps_parts.push(pi);
                }
                if pid.starts_with("modular_engine_flywheel") {
                    let k = if pid.ends_with("5x5") { 25.0 } else if pid.ends_with("3x3") { 9.0 } else { 1.0 };
                    e.inertia += prm.flywheel_inertia * k;
                    e.rps_parts.push(pi);
                }
            }
            e.inertia = e.inertia.max(0.05) + 0.005 * e.cylinders;
            engines.push(e);
        }

        let mut electric_motors = vec![];
        let mut gearboxes = vec![];
        let mut prop_shafts = vec![];
        let mut clutches = vec![];
        let mut wheels = vec![];
        for (pi, (comp, body, name)) in parts.iter().enumerate() {
            let c = v.component(*comp);
            let ratio = |k: &str, d: usize| -> (f32, f32) {
                let i = c.prop(k).and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(d);
                let (a, b) = RATIOS.get(i).copied().unwrap_or((1.0, 1.0));
                if gearbox_a_fast { (b, a) } else { (a, b) }
            };
            if c.part == "aircraft_propeller" {
                if let Some(&shaft) = end_shafts(*comp, None).first() {
                    prop_shafts.push((pi, shaft));
                }
            } else if c.part.starts_with("motor_") {
                if let (Some(p), Some(&shaft)) = (cat.part(&c.part), end_shafts(*comp, None).first()) {
                    let max_rps = p.param("max_motor_speed").unwrap_or(10.0) as f32;
                    let max_torque = p.param("max_motor_force").unwrap_or(400.0) as f32 * prm.electric_motor_torque_scale;
                    electric_motors.push(ElectricMotor {
                        name: name.clone(),
                        part: pi,
                        shaft,
                        max_rps,
                        max_torque,
                        rps: 0.0,
                        torque: 0.0,
                    });
                }
            } else if c.part == "modular_engine_gearbox_1x1" || c.part.starts_with("torque_gearbox") || c.part.starts_with("modular_engine_gearbox") {
                let (a, b) = (end_shafts(*comp, Some("RPS A")), end_shafts(*comp, Some("RPS B")));
                if let (Some(&a), Some(&b)) = (a.first(), b.first()) {
                    if a != b {
                        gearboxes.push(Gearbox { part: pi, a, b, r1: ratio("gear_ratio_1", 7), r2: ratio("gear_ratio_2", 1) });
                    }
                }
            } else if c.part == "torque_clutch" {
                let s = end_shafts(*comp, None);
                if s.len() >= 2 && s[0] != s[1] {
                    clutches.push(ShaftClutch { part: pi, a: s[0], b: s[1] });
                }
            } else if c.part.starts_with("wheel_advanced") {
                let Some(p) = cat.part(&c.part) else { continue };
                let radius = p.param("wheel_radius").unwrap_or(0.5) as f32;
                let travel = if c.part.ends_with("_sus") { p.param("wheel_suspension_height").unwrap_or(0.5) as f32 * 0.6 } else { 0.08 };
                let side = if c.vp[0] >= 0 { 1.0 } else { -1.0 };
                // Axle along the part's local x, the wheel outward of its mount voxel.
                let rot = crate::vehicle::mat3_pub(&c.rot);
                let axle = rot * Vector::X;
                let axle = if axle.x * side < 0.0 { -axle } else { axle };
                let hub = crate::vehicle::voxel_pub(c.vp) + axle * (crate::VOXEL * 1.5);
                let shaft = end_shafts(*comp, None).first().copied().filter(|s| {
                    // Only a shaft that reaches something else drives the wheel.
                    nets.ends.iter().enumerate().any(|(j, f)| f.kind == 1 && f.comp != *comp && shaft_of_root.get(&nets.net[j]) == Some(s))
                });
                wheels.push(Wheel {
                    name: name.clone(),
                    part: pi,
                    body: *body,
                    shaft,
                    hub,
                    out: axle,
                    radius,
                    travel,
                    stiffness: {
                        let d = p.props.get("stiffness_factor").and_then(|s| s.default.as_deref()).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.17);
                        c.prop("stiffness_factor").and_then(|s| s.parse::<f32>().ok()).map(|x| (x / d).max(0.1)).unwrap_or(1.0)
                    },
                    damping: {
                        let d = p.props.get("damping_factor").and_then(|s| s.default.as_deref()).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.01);
                        c.prop("damping_factor").and_then(|s| s.parse::<f32>().ok()).map(|x| ((x + 0.1) / (d + 0.1)).max(0.1)).unwrap_or(1.0)
                    },
                    steers: true,
                    mirror: c.c_attrs.iter().any(|(k, v)| k == "t" && v == "2"),
                    omega: 0.0,
                    compression: 0.0,
                    primed: false,
                    contact: false,
                    steer: 0.0,
                    load: 0.0,
                    force: 0.0,
                    side: 0.0,
                    angle: 0.0,
                    width: p.param("wheel_width").unwrap_or(0.4) as f32,
                });
            }
        }
        let n = shaft_j.len();
        Drivetrain { engines, electric_motors, gearboxes, prop_shafts, geared_props: vec![], prop_drive: vec![], clutches, wheels, shaft_j, shaft_w: vec![0.0; n] }
    }

    /// Groups of shafts joined by gearboxes: per shaft (group, factor k) with ω_shaft = k·ω_group.
    fn groups(&self, inp: &dyn Inputs) -> (Vec<usize>, Vec<f32>, usize) {
        let n = self.shaft_j.len();
        let mut adj: Vec<Vec<(usize, f32)>> = vec![vec![]; n];
        for g in &self.gearboxes {
            let (a, b) = if inp.on(g.part, "gear_switch") { g.r2 } else { g.r1 };
            if a == 0.0 {
                continue;
            }
            // ω_A = ω_B · b / a
            let r = b / a;
            adj[g.b].push((g.a, r));
            adj[g.a].push((g.b, 1.0 / r));
        }
        let mut group = vec![usize::MAX; n];
        let mut k = vec![1.0; n];
        let mut count = 0;
        for s in 0..n {
            if group[s] != usize::MAX {
                continue;
            }
            group[s] = count;
            k[s] = 1.0;
            let mut stack = vec![s];
            while let Some(x) = stack.pop() {
                for &(y, r) in &adj[x] {
                    if group[y] == usize::MAX {
                        group[y] = count;
                        k[y] = k[x] * r;
                        stack.push(y);
                    }
                }
            }
            count += 1;
        }
        (group, k, count)
    }

    /// One tick: engine torque, shafts, clutches, brakes and tyres. Forces go to the bodies.
    pub(crate) fn step(&mut self, phys: &mut swb_bullet::World, bodies: &[usize], ground: Option<f32>, prm: &DriveParams, inp: &dyn Inputs) {
        for w in &mut self.wheels {
            let s = inp.num(w.part, "steering").clamp(-1.0, 1.0);
            // In game a plain (left-hand) wheel turns left for +1, a mirrored one right.
            w.steer = if w.mirror { s } else { -s };
        }
        let (group, k, ng) = self.groups(inp);
        self.geared_props.clear();
        self.prop_drive.clear();
        for &(part, shaft) in &self.prop_shafts {
            for motor in &self.electric_motors {
                if group[shaft] == group[motor.shaft] {
                    let ratio = k[shaft] / k[motor.shaft];
                    self.prop_drive.push((part, motor.part, ratio, shaft != motor.shaft));
                    if shaft != motor.shaft {
                        self.geared_props.push((part, motor.part, ratio));
                    }
                }
            }
        }
        if std::env::var_os("SWB_DEBUG_DRIVE").is_some() && self.shaft_w.iter().all(|w| *w == 0.0) {
            eprintln!("shafts {} inertia {:?}", self.shaft_j.len(), self.shaft_j);
            for g in &self.gearboxes {
                eprintln!("gearbox part {} A shaft {} B shaft {} r1 {:?} r2 {:?} on {}", g.part, g.a, g.b, g.r1, g.r2, inp.on(g.part, "gear_switch"));
            }
            for e in &self.engines {
                eprintln!("{} cyl {} J {} clutch {:?}", e.name, e.cylinders, e.inertia, e.clutch);
            }
            for w in &self.wheels {
                eprintln!("wheel {} shaft {:?} r {} travel {}", w.name, w.shaft, w.radius, w.travel);
            }
            eprintln!("group {group:?} k {k:?}");
        }
        // Group inertia and speed (momentum kept across gear changes).
        let mut gj = vec![0.0f32; ng];
        let mut gl = vec![0.0f32; ng];
        for s in 0..self.shaft_j.len() {
            gj[group[s]] += self.shaft_j[s] * k[s] * k[s];
            gl[group[s]] += self.shaft_j[s] * k[s] * self.shaft_w[s];
        }
        for w in &self.wheels {
            if let Some(s) = w.shaft {
                gj[group[s]] += prm.wheel_inertia * k[s] * k[s];
                gl[group[s]] += prm.wheel_inertia * k[s] * self.shaft_w[s];
            }
        }
        let mut gw: Vec<f32> = (0..ng).map(|g| if gj[g] > 0.0 { gl[g] / gj[g] } else { 0.0 }).collect();

        // Engines: combustion, friction and starters.
        for e in &mut self.engines {
            let rps = e.omega / TAU;
            let avg = |ps: &[usize], key: &str| if ps.is_empty() { 0.0 } else { ps.iter().map(|&p| inp.num(p, key).clamp(0.0, 1.0)).sum::<f32>() / ps.len() as f32 };
            let air = avg(&e.air, "throttle");
            let fuel = avg(&e.fuel, "throttle");
            let mix = air.min(fuel / prm.fuel_air_ratio.max(1e-3)).clamp(0.0, 1.0);
            e.firing = rps > prm.fire_rps && mix > 0.0;
            let comb = if e.firing { e.cylinders * prm.cylinder_torque * mix * (1.0 - (rps / prm.engine_max_rps).powi(2)).max(0.0) } else { 0.0 };
            let starting = e.starters.iter().filter(|&&p| inp.on(p, "starter")).count() as f32;
            let st = starting * prm.starter_torque * (1.0 - ((rps - prm.starter_rps) / prm.starter_rps).clamp(0.0, 1.0));
            let fric = e.cylinders.max(1.0) * (prm.friction_base + prm.friction_per_rps * rps.abs());
            e.torque = comb + st;
            e.omega += (comb + st) * DT / e.inertia;
            // Friction stops the engine, never reverses it.
            let df = fric * DT / e.inertia;
            e.omega = if e.omega.abs() <= df { 0.0 } else { e.omega - df * e.omega.signum() };
        }

        // Body state at each wheel; suspension forces.
        struct Contact {
            at: Vector,
            fwd: Vector,
            lat: Vector,
            v_long: f32,
            v_lat: f32,
            mass: f32,
            n_dt: f32,
            p_long: f32,
            p_lat: f32,
        }
        let mut contacts: Vec<Option<Contact>> = vec![];
        // The wheels carry the whole vehicle, not just the body they sit on: a wheel on a
        // folding leg (a light sub-body on a hinge) still holds up the frame. Suspension rates and
        // tyre impulses use the vehicle's mass shared over its grounded wheels.
        let vehicle_mass: f32 = bodies.iter().map(|&b| phys.mass(b)).sum();
        let mut grounded = 0usize;
        let mut poses = HashMap::new();
        for w in &self.wheels {
            poses.entry(w.body).or_insert_with(|| {
                let st = phys.state(bodies[w.body]);
                (Vector::from(st.pos), Rotation::from_array(st.rot))
            });
        }
        for wi in 0..self.wheels.len() {
            let w = &mut self.wheels[wi];
            let (t, q) = poses[&w.body];
            let up = q * Vector::Y;
            let hub = t + q * w.hub;
            let Some(gy) = ground else {
                w.contact = false;
                contacts.push(None);
                continue;
            };
            let reach = w.travel + w.radius;
            let dist = if up.y > 0.2 { (hub.y - gy) / up.y } else { f32::INFINITY };
            let comp = (reach - dist).clamp(0.0, w.travel * 1.5);
            if comp <= 0.0 {
                w.contact = false;
                w.compression = 0.0;
                w.load = 0.0;
                contacts.push(None);
                continue;
            }
            grounded += 1;
            let rate = if w.primed { (comp - w.compression) / DT } else { 0.0 };
            w.primed = true;
            w.compression = comp;
            w.contact = true;
            let mass = vehicle_mass;
            let share = mass / 4.0;
            let k_s = share * 10.0 / (prm.sag * w.travel).max(0.01) * w.stiffness;
            let c_s = 2.0 * prm.damping_ratio * (k_s * share).sqrt() * w.damping;
            let bottom = if comp > w.travel { (comp - w.travel) * k_s * 3.0 } else { 0.0 };
            let n = (k_s * comp + c_s * rate + bottom).max(0.0);
            w.load = n;
            // Tyre forces act at the centre of mass's height: they steer and drive the body
            // without rolling it, which keeps the impulse solver stable.
            let com = Vector::from(phys.com_world(bodies[w.body]));
            let patch = hub - up * (reach - comp);
            let at = patch + up * (com - patch).dot(up);
            phys.force(bodies[w.body], (up * n).to_array(), hub.to_array());
            // Heading: the body's forward (game +z = physics -Z), steered about up.
            let fwd0 = q * Vector::new(0.0, 0.0, -1.0);
            // Game +x (east) is the driver's right when facing +z (north); physics keeps x.
            let right = q * Vector::X;
            let steer = if w.steers { w.steer * prm.steer_angle } else { 0.0 };
            let fwd = (fwd0 * steer.cos() + right * steer.sin()).normalize();
            let lat = up.cross(fwd).normalize();
            let vel = Vector::from(phys.velocity_at(bodies[w.body], at.to_array()));
            contacts.push(Some(Contact { at, fwd, lat, v_long: vel.dot(fwd), v_lat: vel.dot(lat), mass, n_dt: n * DT, p_long: 0.0, p_lat: 0.0 }));
        }
        for c in contacts.iter_mut() {
            if let Some(c) = c {
                c.mass /= grounded.max(1) as f32;
            }
        }

        // Sequential impulses: clutches, brakes, tyres.
        let brakes: Vec<f32> = self
            .wheels
            .iter()
            .map(|w| {
                let b = if inp.on(w.part, "brake") { 1.0 } else { inp.num(w.part, "variable_brake").clamp(0.0, 1.0) };
                b * prm.brake_torque * DT
            })
            .collect();
        let pressures: Vec<f32> = self.engines.iter().map(|e| e.clutch.map(|(p, _)| inp.num(p, "clutch_pressure").clamp(0.0, 1.0)).unwrap_or(0.0)).collect();
        let sc_press: Vec<f32> = self.clutches.iter().map(|c| inp.num(c.part, "clutch_pressure").clamp(0.0, 1.0)).collect();
        let mut acc_clutch = vec![0.0f32; self.engines.len()];
        let mut acc_em = vec![0.0f32; self.electric_motors.len()];
        let mut acc_sc = vec![0.0f32; self.clutches.len()];
        let mut acc_brake = vec![0.0f32; self.wheels.len()];
        let em_throttles: Vec<f32> = self.electric_motors.iter().map(|em| inp.num(em.part, "throttle").clamp(-1.0, 1.0)).collect();
        // Wheel speed and its inverse inertia, through its shaft's group or its own.
        for _ in 0..prm.iterations {
            for (mi, em) in self.electric_motors.iter().enumerate() {
                let g = group[em.shaft];
                let ks = k[em.shaft];
                if gj[g] <= 0.0 {
                    continue;
                }
                let th = em_throttles[mi];
                let target_w = th * em.max_rps * TAU;
                let rel = target_w - ks * gw[g];
                let m = gj[g] / (ks * ks);
                let max = if th.abs() < 1e-4 { 0.02 } else { th.abs().max(0.25) } * em.max_torque * DT;
                let old = acc_em[mi];
                acc_em[mi] = (old + rel * m).clamp(-max, max);
                let p = acc_em[mi] - old;
                gw[g] += p * ks / gj[g];
            }
            for (ei, e) in self.engines.iter_mut().enumerate() {
                let Some((_, s)) = e.clutch else { continue };
                let (g, ks) = (group[s], k[s]);
                if gj[g] <= 0.0 {
                    continue;
                }
                let rel = e.omega - ks * gw[g];
                let m = 1.0 / (1.0 / e.inertia + ks * ks / gj[g]);
                let max = pressures[ei] * prm.clutch_torque * DT;
                let old = acc_clutch[ei];
                acc_clutch[ei] = (old + rel * m).clamp(-max, max);
                let p = acc_clutch[ei] - old;
                e.omega -= p / e.inertia;
                gw[g] += p * ks / gj[g];
            }
            for (ci, c) in self.clutches.iter().enumerate() {
                let (ga, gb) = (group[c.a], group[c.b]);
                if ga == gb || gj[ga] <= 0.0 || gj[gb] <= 0.0 {
                    continue;
                }
                let rel = k[c.a] * gw[ga] - k[c.b] * gw[gb];
                let m = 1.0 / (k[c.a] * k[c.a] / gj[ga] + k[c.b] * k[c.b] / gj[gb]);
                let max = sc_press[ci] * prm.clutch_torque * DT;
                let old = acc_sc[ci];
                acc_sc[ci] = (old + rel * m).clamp(-max, max);
                let p = acc_sc[ci] - old;
                gw[ga] -= p * k[c.a] / gj[ga];
                gw[gb] += p * k[c.b] / gj[gb];
            }
            for wi in 0..self.wheels.len() {
                let (omega, inv_j) = match self.wheels[wi].shaft {
                    Some(s) => (k[s] * gw[group[s]], k[s] * k[s] / gj[group[s]]),
                    None => (self.wheels[wi].omega, 1.0 / prm.wheel_inertia),
                };
                let apply = |dl: f32, w: &mut Wheel, gw: &mut Vec<f32>| match w.shaft {
                    Some(s) => gw[group[s]] += dl * k[s] / gj[group[s]],
                    None => w.omega += dl / prm.wheel_inertia,
                };
                // Brake: angular impulse towards zero spin.
                if brakes[wi] > 0.0 {
                    let old = acc_brake[wi];
                    acc_brake[wi] = (old - omega / inv_j).clamp(-brakes[wi], brakes[wi]);
                    apply(acc_brake[wi] - old, &mut self.wheels[wi], &mut gw);
                }
                let Some(c) = contacts[wi].as_mut() else { continue };
                let r = self.wheels[wi].radius;
                let omega = match self.wheels[wi].shaft {
                    Some(s) => k[s] * gw[group[s]],
                    None => self.wheels[wi].omega,
                };
                // Longitudinal: tyre surface speed against ground speed.
                let rel = omega * r - (c.v_long + c.p_long / c.mass);
                let max = prm.tyre_mu * c.n_dt;
                let old = c.p_long;
                if brakes[wi] > 0.0 && omega.abs() < 0.05 {
                    // A stopped, braked wheel is locked: the tyre holds the body with its full
                    // mass and the brake takes the reaction, within its torque. (Through the
                    // light wheel the impulses would hardly converge and the body would creep.)
                    c.p_long = (old + rel * c.mass).clamp(-max, max);
                    let dp = c.p_long - old;
                    let ob = acc_brake[wi];
                    acc_brake[wi] = (ob + dp * r).clamp(-brakes[wi], brakes[wi]);
                    apply(-dp * r + (acc_brake[wi] - ob), &mut self.wheels[wi], &mut gw);
                } else {
                    let m = 1.0 / (1.0 / c.mass + r * r * inv_j);
                    c.p_long = (old + rel * m).clamp(-max, max);
                    let dp = c.p_long - old;
                    apply(-dp * r, &mut self.wheels[wi], &mut gw);
                }
                // Lateral: within what longitudinal grip leaves.
                let lmax = (max * max - c.p_long * c.p_long).max(0.0).sqrt();
                let rel = c.v_lat + c.p_lat / c.mass;
                c.p_lat = (c.p_lat - rel * c.mass * 0.5).clamp(-lmax, lmax);
            }
        }
        for (wi, c) in contacts.iter().enumerate() {
            self.wheels[wi].force = c.as_ref().map(|c| c.p_long / DT).unwrap_or(0.0);
            self.wheels[wi].side = c.as_ref().map(|c| c.p_lat / DT).unwrap_or(0.0);
            let Some(c) = c else { continue };
            let roll = -c.v_long.signum() * prm.rolling * c.n_dt / DT * (c.v_long.abs() / 0.5).min(1.0);
            let f = c.fwd * (c.p_long / DT + roll) + c.lat * (c.p_lat / DT);
            phys.force(bodies[self.wheels[wi].body], f.to_array(), c.at.to_array());
        }
        // Write group speeds back to shafts.
        for s in 0..self.shaft_w.len() {
            self.shaft_w[s] = k[s] * gw[group[s]];
        }
        for (mi, em) in self.electric_motors.iter_mut().enumerate() {
            em.rps = self.shaft_w[em.shaft] / TAU;
            em.torque = acc_em[mi] / DT;
        }
        for wi in 0..self.wheels.len() {
            let w = self.wheel_omega(wi);
            self.wheels[wi].angle = (self.wheels[wi].angle + w * DT) % TAU;
        }
    }

    /// Per wheel: centre (physics world), orientation (a cylinder's y axis along the axle,
    /// steered and spun), radius and width.
    pub fn wheel_poses(&self, phys: &swb_bullet::World, bodies: &[usize], prm: &DriveParams) -> Vec<([f32; 3], [f32; 4], f32, f32)> {
        self.wheels
            .iter()
            .map(|w| {
                let st = phys.state(bodies[w.body]);
                let q = Rotation::from_array(st.rot);
                let drop = if w.contact { w.travel - w.compression } else { w.travel };
                let centre = Vector::from(st.pos) + q * (w.hub - Vector::Y * drop.max(0.0));
                let steer = Rotation::from_rotation_y(-w.steer * prm.steer_angle);
                let spin = Rotation::from_rotation_x(-w.angle);
                let base = Rotation::from_rotation_z(-std::f32::consts::FRAC_PI_2);
                (centre.to_array(), (q * steer * spin * base).to_array(), w.radius, w.width)
            })
            .collect()
    }

    /// Wheel spin, rad/s.
    pub(crate) fn wheel_omega(&self, wi: usize) -> f32 {
        let w = &self.wheels[wi];
        w.shaft.map(|s| self.shaft_w[s]).unwrap_or(w.omega)
    }
}
