//! One vehicle in the world: bodies, joints, parts, logic.

use crate::aero;
use crate::parts::{self, Behaviour, ButtonKind, Gate, JointDrive, Sensor};
use crate::world::SimConfig;
use crate::{DT, VOXEL, g2p, p2g};
use crate::{Mat3, Quat as Rotation, Vector};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::f32::consts::TAU;
use swb_catalog::{Catalog, NodeType};
use swb_logic::expr::{self, Expr};
use swb_logic::{Composite, McRuntime, Value};
use swb_vehicle::{CompRef, Rot, Vehicle};

/// Static geometry for viewers: per body, voxel boxes in body-local physics coordinates.
#[derive(Debug, Clone, Serialize)]
pub struct Geometry {
    pub bodies: Vec<BodyGeometry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BodyGeometry {
    /// Voxel centres (x, y, z) in body-local physics metres, and an RGB colour per voxel.
    pub voxels: Vec<[f32; 3]>,
    pub colors: Vec<[u8; 3]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ControlInfo {
    pub name: String,
    /// "axis", "button", "toggle", "lever", "keypad", "hotkey"
    pub kind: &'static str,
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

/// A part as the signals and controls name it, for driving the same vehicle in another engine.
#[derive(Debug, Clone, Serialize)]
pub struct PartLayout {
    /// Signal and control prefix (`driver`, `jeep_drivetrain`, `engine_1`).
    pub name: String,
    /// Catalog part id.
    pub part: String,
    pub body: usize,
    /// Voxel position in the vehicle file.
    pub vp: [i32; 3],
    pub custom_name: Option<String>,
    /// "seat", "button", "toggle", "lever", "keypad", "microcontroller" or "" (other parts).
    pub kind: &'static str,
    /// Logic nodes in definition order: (signal key, type, input).
    pub nodes: Vec<(String, NodeType, bool)>,
}

#[derive(Debug, Clone)]
struct Node {
    part: usize,
    key: String,
    ty: NodeType,
    input: bool,
}

struct PartSim {
    comp: CompRef,
    #[allow(dead_code)]
    id: String,
    name: String,
    /// Voxel position in the vehicle file, and the `custom_name` as written there.
    vp: [i32; 3],
    custom_name: Option<String>,
    body: usize,
    /// Part origin in body-local physics metres, and its orientation (physics frame).
    origin: Vector,
    rot: Mat3,
    beh: Behaviour,
    nodes: Vec<usize>,
    /// Behaviour state.
    value: f32,
    on: bool,
    min: f32,
    max: f32,
    inc: f32,
    expr: Option<Expr>,
    mc: Option<Box<McRuntime>>,
    joint: Option<usize>,
    prev_euler: Option<[f32; 3]>,
    prev_axes: Option<[[f32; 3]; 3]>,
    thrust_full: f32,
    /// Fan command history for `fan_delay`.
    delay: std::collections::VecDeque<f32>,
    /// Propellers: whether the part has a Collective input, the blade pitch it has reached
    /// (0-1) and the collective history for `prop_delay`.
    prop: bool,
    pitch: f32,
    pdelay: std::collections::VecDeque<f32>,
    /// Propellers: shaft speed (rps). Electric motors: max torque (max_motor_force).
    omega: f32,
    replay_rps: Option<f32>,
    wt: f32,
    torque: f32,
    /// Wing, control surface or fin: plate area (m^2), centre in part-local physics metres, and
    /// whether an input turns it.
    aero: Option<(f32, Vector, bool)>,
    /// Propellers and rotors: the game's blade model.
    blade: Option<Blade>,
    /// Electric motors: the inertia the motor brings to its shaft network
    /// (`force_emitter_max_force`: 2 small, 60 medium, 250 large).
    shaft_inertia: f32,
    /// Seats: the axis outputs, which move toward the pilot's input by sensitivity^2 of the
    /// remaining way every tick (the vehicle file's `<axis_sensitivity>`, 0.1 when absent).
    axes: [f32; 4],
    axis_sensitivity: [f32; 4],
    /// Seats: hotkeys 1-6 in toggle mode (`hotkey_N` other than 1: the output flips on every
    /// press), their outputs and the key states last tick.
    hotkey_toggle: [bool; 6],
    hotkeys: [bool; 6],
    hotkeys_held: [bool; 6],
}

/// A propeller's blades, as the game's force emitter computes them (re/README.md, "Propellers").
#[derive(Clone, Debug, Default)]
struct Blade {
    /// `blade_pitch` (an integer setting; the definition's default pitch when absent).
    pitch0: f32,
    blades: f32,
    /// Inertia on the shaft network: 0.125 x blades x force_emitter_max_force / 1000.
    inertia: f32,
    rotation_speed: f32,
    length: f32,
    blade_efficiency: f32,
    efficiency: f32,
    /// Air speed along the thrust axis (m/s, positive into the disc), from the last tick.
    inflow: f32,
    /// Shaft speed the blades took this tick (rps), which sets the thrust.
    drain: f32,
    /// Effective pitch, clamp(blade_pitch + collective, -1, 1).
    p: f32,
}

struct JointSim {
    #[allow(dead_code)]
    part: usize,
    handle: usize,
    drive: JointDrive,
    prismatic: bool,
    axis: Vector,
    anchor: Vector,
    b1: usize,
    b2: usize,
    max_speed: f32,
    max_force: f32,
    range: f32,
    target: f32,
}

pub(crate) struct MagAllSim {
    pub part: usize,
    pub body: usize,
    pub tip_local: Vector,
    pub active: bool,
    pub attached_body: Option<usize>,
    pub force: f32,
    /// Tip (magnet face) position, game coordinates, updated every tick.
    pub tip_world: [f32; 3],
}

pub struct VehicleSim {
    pub name: String,
    pub bodies: Vec<usize>,
    pub(crate) body_voxels: Vec<Vec<Vector>>,
    geometry: Geometry,
    /// Where the vehicle origin (voxel 0,0,0) was placed, game metres. `vehicle.x/y/z` are the
    /// first body's origin, which is this point at spawn.
    pub spawn: [f32; 3],
    parts: Vec<PartSim>,
    nodes: Vec<Node>,
    /// Output values by node (inputs read their source's value).
    vals: Vec<Value>,
    src: Vec<Option<usize>>,
    /// Power network id per node (power nodes only).
    power_net: Vec<Option<usize>>,
    net_rps: Vec<f32>,
    prop_meters: Vec<(usize, usize)>,
    motor_meters: Vec<(usize, usize)>,
    joints: Vec<JointSim>,
    pub(crate) magalls: Vec<MagAllSim>,
    pub controls: BTreeMap<String, f32>,
    control_info: Vec<ControlInfo>,
    /// HTTP requests scripts made: (tick, port, request).
    pub http_log: Vec<(u64, u16, String)>,
    pub script_errors: Vec<String>,
    tick: u64,
    pub warnings: Vec<String>,
    pub(crate) drive: crate::drivetrain::Drivetrain,
    jets: Vec<aero::Jet>,
    /// Main body: game position, velocity, speed along the vehicle's forward (+z) axis.
    kin: ([f32; 3], [f32; 3], f32),
    /// Main body's tilt from level, degrees.
    tilt: f32,
    /// Nose up and right side up in degrees: the elevation of the forward and right axes.
    attitude: [f32; 2],
    /// Height of the lowest voxel above the ground (or the world origin).
    clearance: f32,
}

/// The logic's current values, as the drivetrain reads them.
struct LogicView<'a> {
    parts: &'a [PartSim],
    nodes: &'a [Node],
    vals: &'a [Value],
    src: &'a [Option<usize>],
}

impl LogicView<'_> {
    fn value(&self, part: usize, key: &str) -> Value {
        self.parts[part]
            .nodes
            .iter()
            .find(|&&n| self.nodes[n].input && self.nodes[n].key == key)
            .and_then(|&n| self.src[n])
            .map(|s| self.vals[s])
            .unwrap_or_default()
    }
}

impl crate::drivetrain::Inputs for LogicView<'_> {
    fn num(&self, part: usize, key: &str) -> f32 {
        self.value(part, key).as_num()
    }
    fn on(&self, part: usize, key: &str) -> bool {
        self.value(part, key).as_bool()
    }
}

fn mat3(r: &Rot) -> Mat3 {
    // Game rotation -> physics frame: M R M with M = diag(1, 1, -1).
    let m = r.0;
    let g = |i: usize, j: usize| {
        let s = if (i == 2) != (j == 2) { -1.0 } else { 1.0 };
        m[i][j] as f32 * s
    };
    Mat3::from_cols(Vector::new(g(0, 0), g(1, 0), g(2, 0)), Vector::new(g(0, 1), g(1, 1), g(2, 1)), Vector::new(g(0, 2), g(1, 2), g(2, 2)))
}

pub(crate) fn mat3_pub(r: &Rot) -> Mat3 {
    mat3(r)
}

pub(crate) fn voxel_pub(v: [i32; 3]) -> Vector {
    voxel_p(v)
}

fn voxel_p(v: [i32; 3]) -> Vector {
    Vector::new(v[0] as f32, v[1] as f32, -(v[2] as f32)) * VOXEL
}

fn hex_color(s: Option<&str>) -> [u8; 3] {
    let s = s.unwrap_or("C2C3C7");
    let s = if s.len() == 8 { &s[..6] } else { s };
    let v = u32::from_str_radix(s, 16).unwrap_or(0xC2C3C7);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn prop_num(c: &swb_vehicle::Component, name: &str) -> Option<f32> {
    c.prop_element(name).and_then(|e| e.attr("text")).and_then(|t| t.trim().parse().ok()).or_else(|| c.prop(name).and_then(|t| t.trim().parse().ok()))
}

impl VehicleSim {
    pub fn build(v: &Vehicle, cat: &Catalog, name: &str, phys: &mut swb_bullet::World, cfg: &SimConfig) -> anyhow::Result<VehicleSim> {
        let prm = &cfg.params;
        // ---- parts, names, behaviours
        let mut parts: Vec<PartSim> = vec![];
        let mut part_of: HashMap<CompRef, usize> = HashMap::new();
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut warnings = vec![];
        let mut used_names = std::collections::HashSet::new();
        for (r, c) in v.components() {
            let Some(p) = cat.part(&c.part) else {
                warnings.push(format!("unknown part {} ignored", c.part));
                continue;
            };
            let beh = parts::behaviour(p);
            let base = c
                .prop("custom_name")
                .filter(|s| !s.trim().is_empty())
                .map(|s| swbl_key(s))
                .or_else(|| c.microcontroller.as_ref().map(|m| swbl_key(&m.name)).filter(|n| n != "node"))
                .unwrap_or_else(|| {
                let n = counts.entry(c.part.clone()).or_default();
                *n += 1;
                format!("{}_{}", c.part, n)
            });
            let mut pname = base.clone();
            let mut k = 2;
            while !used_names.insert(pname.clone()) {
                pname = format!("{base}_{k}");
                k += 1;
            }
            let origin = voxel_p(c.vp);
            let mut ps = PartSim {
                comp: r,
                id: c.part.clone(),
                name: pname,
                vp: c.vp,
                custom_name: c.prop("custom_name").filter(|s| !s.trim().is_empty()).map(|s| s.to_string()),
                body: r.0,
                origin,
                rot: mat3(&c.rot),
                beh: beh.clone(),
                nodes: vec![],
                value: 0.0,
                on: false,
                min: 0.0,
                max: 1.0,
                inc: 0.01,
                expr: None,
                mc: None,
                joint: None,
                prev_euler: None,
                prev_axes: None,
                thrust_full: 0.0,
                delay: Default::default(),
                prop: false,
                pitch: 0.0,
                pdelay: Default::default(),
                omega: 0.0,
                replay_rps: None,
                wt: 0.0,
                torque: 0.0,
                aero: None,
                blade: None,
                shaft_inertia: 0.0,
                axes: [0.0; 4],
                hotkey_toggle: std::array::from_fn(|k| c.prop(&format!("hotkey_{k}")).map(str::trim) != Some("1")),
                hotkeys: [false; 6],
                hotkeys_held: [false; 6],
                axis_sensitivity: {
                    let e = c.prop_element("axis_sensitivity");
                    let a = |k: &str| e.and_then(|e| e.attr(k)).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.1);
                    [a("x"), a("y"), a("z"), a("w")]
                },
            };
            match &beh {
                Behaviour::Lever => {
                    ps.min = prop_num(c, "min_lever_value").unwrap_or(0.0);
                    ps.max = prop_num(c, "max_lever_value").unwrap_or(1.0);
                    ps.value = prop_num(c, "starting_lever_value").unwrap_or(0.0);
                    ps.inc = prop_num(c, "increment_value").unwrap_or((ps.max - ps.min) / 100.0);
                }
                Behaviour::ConstNum => ps.value = prop_num(c, "property_output_float_val").unwrap_or(0.0),
                Behaviour::Gate(Gate::Func(_)) => {
                    let text = c.prop("property_text").unwrap_or("x").to_string();
                    match expr::parse(&text, false) {
                        Ok(e) => ps.expr = Some(e),
                        Err(e) => warnings.push(format!("{}: {e}", ps.name)),
                    }
                }
                Behaviour::Gate(Gate::Clamp) | Behaviour::Gate(Gate::Threshold) => {
                    ps.min = prop_num(c, "min_threshold").unwrap_or(0.0);
                    ps.max = prop_num(c, "max_threshold").unwrap_or(1.0);
                }
                Behaviour::Button(ButtonKind::Toggle) => ps.on = c.prop("default_state") == Some("true"),
                Behaviour::Microcontroller => {
                    if let Some(m) = &c.microcontroller {
                        let (rt, w) = McRuntime::new(m);
                        warnings.extend(w.into_iter().map(|w| w.0));
                        ps.mc = Some(Box::new(rt));
                    }
                }
                Behaviour::ForceEmitter => {
                    let maxf = p.param("force_emitter_max_force").unwrap_or(10000.0) as f32;
                    ps.thrust_full = prm.fan_thrust_full * maxf / 10000.0;
                    if p.nodes.iter().any(|n| n.input && n.label.to_lowercase().starts_with("collective")) {
                        ps.prop = true;
                        ps.thrust_full = 0.0;
                        let attr = |k: &str| c.prop(k).and_then(|v| v.trim().parse::<f32>().ok());
                        let def = |k: &str, d: f64| p.param(k).unwrap_or(d) as f32;
                        let blades = attr("blade_count").unwrap_or(4.0).max(1.0);
                        ps.blade = Some(Blade {
                            pitch0: attr("blade_pitch").unwrap_or(def("force_emitter_default_pitch", 0.0)).trunc(),
                            blades,
                            inertia: 0.125 * blades * maxf / 1000.0,
                            rotation_speed: def("force_emitter_rotation_speed", 1.0),
                            length: def("force_emitter_blade_physics_length", 1.0),
                            blade_efficiency: def("force_emitter_blade_efficiency", 0.01),
                            efficiency: def("force_emitter_efficiency", 1.0),
                            ..Default::default()
                        });
                    }
                    let d = p.vectors.get("force_dir").copied().unwrap_or([0.0, 1.0, 0.0]);
                    ps.min = 0.0;
                    ps.inc = 0.0; // spool state lives in `value`
                    ps.max = 0.0;
                    let _ = d;
                }
                Behaviour::Motor => {
                    ps.max = p.param("max_motor_speed").map(|x| x as f32).unwrap_or(prm.motor_max_rps);
                    ps.torque = p.param("max_motor_force").map(|x| x as f32).unwrap_or(2000.0);
                    ps.shaft_inertia = p.param("force_emitter_max_force").unwrap_or(60.0) as f32;
                }
                _ => {}
            }
            part_of.insert(r, parts.len());
            parts.push(ps);
        }

        // ---- wings and jet engines
        let mut jet_parts = vec![];
        for (pi, ps) in parts.iter_mut().enumerate() {
            let c = v.component(ps.comp);
            let Some(p) = cat.part(&c.part) else { continue };
            if p.kind == 18 {
                let solid: Vec<[i32; 3]> = p.voxels.iter().filter(|x| x.flags & 1 != 0).map(|x| x.pos).collect();
                // The game gives every surface an abstract area (`rudder_surface_area`: 4 for a
                // small wing front, 120 for an XXL wing, 10 for a small control surface).
                let area = p.param("rudder_surface_area").map(|a| a as f32 * prm.surface_area_unit).unwrap_or_else(|| aero::plate_area(&solid));
                let n = solid.len().max(1) as f32;
                let mean = solid.iter().fold([0.0f32; 3], |a, x| [a[0] + x[0] as f32, a[1] + x[1] as f32, a[2] + x[2] as f32]);
                let centre = ps.rot * (Vector::new(mean[0], mean[1], -mean[2]) / n * VOXEL);
                let control = c.part.starts_with("control_") || c.part.starts_with("rudder_");
                ps.aero = Some((area, centre, control));
            }
            if p.kind == 34 {
                if let Some(t) = p.param("jet_engine_component_type") {
                    jet_parts.push(aero::JetPart { index: pi, kind: t as i64, body: ps.body, origin: ps.origin });
                }
            }
        }
        let jets = aero::find_jets(&jet_parts, 8.0);

        // ---- drivetrain (engines, shafts, wheels)
        let info: Vec<(CompRef, usize, String)> = parts.iter().map(|p| (p.comp, p.body, p.name.clone())).collect();
        let drive = crate::drivetrain::Drivetrain::build(v, cat, &info, &prm.drive, prm.gearbox_a_fast > 0.0);

        // ---- rigid bodies
        let mut solid: Vec<Vec<([i32; 3], usize)>> = vec![vec![]; v.bodies.len()];
        for (pi, ps) in parts.iter().enumerate() {
            let c = v.component(ps.comp);
            let local: Vec<[i32; 3]> = match &c.microcontroller {
                Some(m) => (0..m.width).flat_map(|x| (0..m.length).map(move |z| [x, 0, z])).collect(),
                None => {
                    let p = cat.part(&c.part).unwrap();
                    let s: Vec<[i32; 3]> = p.voxels.iter().filter(|x| x.flags & 1 != 0).map(|x| x.pos).collect();
                    if s.is_empty() { vec![[0, 0, 0]] } else { s }
                }
            };
            for l in local {
                solid[ps.body].push((c.to_vehicle(l), pi));
            }
        }
        let all_voxels: Vec<[i32; 3]> = solid.iter().flatten().map(|(v, _)| *v).collect();
        anyhow::ensure!(!all_voxels.is_empty(), "vehicle has no parts");
        let mut min_y = all_voxels.iter().map(|v| v[1]).min().unwrap() as f32 * VOXEL - VOXEL / 2.0;
        // Wheels rest on the ground at spawn, their suspension at its static sag.
        for w in &drive.wheels {
            let sag = (prm.drive.sag / w.stiffness.max(0.1)).min(1.0);
            min_y = min_y.min(w.hub.y - w.travel * (1.0 - sag) - w.radius);
        }
        let cx = all_voxels.iter().map(|v| v[0] as f32).sum::<f32>() / all_voxels.len() as f32 * VOXEL;
        let cz = all_voxels.iter().map(|v| v[2] as f32).sum::<f32>() / all_voxels.len() as f32 * VOXEL;
        let spawn = cfg.spawn.unwrap_or_else(|| {
            let floor = cfg.ground.or(cfg.water).unwrap_or(0.0);
            [-cx, floor - min_y + 0.02, -cz]
        });
        let t = g2p(spawn);

        let mut bodies = vec![];
        let mut body_voxels = vec![];
        let mut geometry = Geometry { bodies: vec![] };
        for vox in solid.iter() {
            let mut per_part: HashMap<usize, usize> = HashMap::new();
            for (_, pi) in vox {
                *per_part.entry(*pi).or_default() += 1;
            }
            // Mass, centre of mass and the exact (summed) inertia diagonal.
            let mut mass = 0.0f32;
            let mut moment = Vector::ZERO;
            let mut centers = vec![];
            let mut masses = vec![];
            let mut colors = vec![];
            let mut cells = std::collections::HashSet::new();
            for (gv, pi) in vox {
                let c = v.component(parts[*pi].comp);
                let m = (cat.part(&c.part).map(|p| p.mass as f32).unwrap_or(1.0) / per_part[pi] as f32).max(1e-3);
                let center = voxel_p(*gv);
                mass += m;
                moment += center * m;
                centers.push(center);
                masses.push(m);
                colors.push(hex_color(c.prop("bc")));
                cells.insert([gv[0], gv[1], -gv[2]]);
            }
            let com = if mass > 0.0 { moment / mass } else { Vector::ZERO };
            let mut inertia = Vector::ZERO;
            for (c, m) in centers.iter().zip(&masses) {
                let r = *c - com;
                let own = VOXEL * VOXEL / 6.0 * m;
                inertia += Vector::new(r.y * r.y + r.z * r.z, r.x * r.x + r.z * r.z, r.x * r.x + r.y * r.y) * *m + Vector::splat(own);
            }
            let boxes = merge_boxes(&cells);
            let boxes = if boxes.is_empty() { vec![swb_bullet::BoxShape { center: [0.0; 3], half: [VOXEL / 2.0; 3] }] } else { boxes };
            let inertia_model = match prm.inertia_model.as_str() {
                "exact" => swb_bullet::Inertia::Explicit((inertia * prm.inertia_scale).to_array()),
                _ => swb_bullet::Inertia::Compound,
            };
            let h = phys.add_body(&swb_bullet::BodyDesc {
                boxes: &boxes,
                mass: mass.max(1e-3),
                com: com.to_array(),
                origin: t.to_array(),
                linear_damping: prm.linear_damping,
                angular_damping: prm.angular_damping,
                friction: prm.friction,
                restitution: 0.0,
                inertia: inertia_model,
            });
            if prm.inertia_model != "exact" && prm.inertia_scale != 1.0 {
                phys.scale_inertia(h, prm.inertia_scale);
            }
            bodies.push(h);
            body_voxels.push(centers.clone());
            geometry.bodies.push(BodyGeometry { voxels: centers.iter().map(|c| [c.x, c.y, c.z]).collect(), colors });
        }

        // ---- nodes and links
        let mut nodes: Vec<Node> = vec![];
        let mut node_at: HashMap<(CompRef, usize), usize> = HashMap::new();
        let mut node_voxel: Vec<([i32; 3], [i32; 3])> = vec![];
        for (pi, ps) in parts.iter_mut().enumerate() {
            let c = v.component(ps.comp);
            let list: Vec<(String, NodeType, bool, [i32; 3], [i32; 3])> = match &c.microcontroller {
                Some(m) => m.nodes.iter().map(|n| (n.label.clone(), n.ty, n.input, [n.pos[0], 0, n.pos[1]], [0, -1, 0])).collect(),
                None => cat
                    .part(&c.part)
                    .map(|p| p.nodes.iter().map(|n| (n.label.clone(), n.ty, n.input, n.pos, swb_catalog::orientation_vec(n.orientation))).collect())
                    .unwrap_or_default(),
            };
            let keys = swbl_keys(&list.iter().map(|x| (x.0.clone(), x.2)).collect::<Vec<_>>());
            for (k, (_, ty, input, pos, face)) in list.into_iter().enumerate() {
                node_at.insert((ps.comp, k), nodes.len());
                ps.nodes.push(nodes.len());
                node_voxel.push((c.to_vehicle(pos), c.effective_rot().apply(face)));
                nodes.push(Node { part: pi, key: keys[k].clone(), ty, input });
            }
        }
        let n = nodes.len();
        let mut src = vec![None; n];
        let mut uf: Vec<usize> = (0..n).collect();
        fn find(uf: &mut Vec<usize>, x: usize) -> usize {
            let mut r = x;
            while uf[r] != r {
                r = uf[r];
            }
            let mut c = x;
            while uf[c] != r {
                let nx = uf[c];
                uf[c] = r;
                c = nx;
            }
            r
        }
        let (links, unresolved) = v.resolve_links(cat);
        if !unresolved.is_empty() {
            warnings.push(format!("{} links reach no node", unresolved.len()));
        }
        for l in &links {
            let (Some(&a), Some(&b)) = (node_at.get(&(l.a.comp, l.a.node)), node_at.get(&(l.b.comp, l.b.node))) else { continue };
            if l.ty.is_signal() {
                let (o, i) = if nodes[a].input { (b, a) } else { (a, b) };
                if nodes[i].input && !nodes[o].input {
                    src[i] = Some(o);
                }
            } else {
                let (ra, rb) = (find(&mut uf, a), find(&mut uf, b));
                uf[ra] = rb;
            }
        }
        // Power: nodes touching face to face, and transmissions joining their own nodes.
        let mut by_voxel: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
        for (i, nd) in nodes.iter().enumerate() {
            if nd.ty == NodeType::Power {
                by_voxel.entry(node_voxel[i].0).or_default().push(i);
            }
        }
        for i in 0..n {
            if nodes[i].ty != NodeType::Power {
                continue;
            }
            let (p, f) = node_voxel[i];
            let q = [p[0] + f[0], p[1] + f[1], p[2] + f[2]];
            for &j in by_voxel.get(&q).map(|v| v.as_slice()).unwrap_or(&[]) {
                let fj = node_voxel[j].1;
                if [q[0] + fj[0], q[1] + fj[1], q[2] + fj[2]] == p {
                    let (ra, rb) = (find(&mut uf, i), find(&mut uf, j));
                    uf[ra] = rb;
                }
            }
        }
        for ps in &parts {
            if ps.beh == Behaviour::Transmission {
                let pn: Vec<usize> = ps.nodes.iter().copied().filter(|&k| nodes[k].ty == NodeType::Power).collect();
                for w in pn.windows(2) {
                    let (ra, rb) = (find(&mut uf, w[0]), find(&mut uf, w[1]));
                    uf[ra] = rb;
                }
            }
        }
        // Connect power nodes through pipe networks.  Pipes (trans_*) have transfer surfaces
        // but no logic nodes; their networks carry RPS between the logic nodes they touch.
        let pnets = swbl::pipes::networks(v, cat);
        let mut pn_pipe: HashMap<usize, Vec<usize>> = HashMap::new();
        // First: pipe ends that already carry a matching power node.
        for (ei, end) in pnets.ends.iter().enumerate() {
            if end.kind == 1 {
                if let Some(nk) = end.node {
                    if let Some(&ni) = node_at.get(&(end.comp, nk)) {
                        if nodes[ni].ty == NodeType::Power {
                            pn_pipe.entry(pnets.net[ei]).or_default().push(ni);
                        }
                    }
                }
            }
        }
        // Second: power nodes whose component+face matches a pipe end (the node may be at a
        // different voxel than the surface, e.g. aircraft_propeller's power node at [0,-2,0]
        // while its trans_type=1 surface is at [0,0,0]).
        for (i, nd) in nodes.iter().enumerate() {
            if nd.ty != NodeType::Power { continue; }
            let (_p, f) = node_voxel[i];
            let comp = parts[nd.part].comp;
            for (ei, end) in pnets.ends.iter().enumerate() {
                if end.comp == comp && end.dir == f && end.kind == 1 {
                    pn_pipe.entry(pnets.net[ei]).or_default().push(i);
                    break;
                }
            }
        }
        // Union all power nodes sharing a pipe network.
        for (_net, nids) in &pn_pipe {
            for w in nids.windows(2) {
                let (ra, rb) = (find(&mut uf, w[0]), find(&mut uf, w[1]));
                uf[ra] = rb;
            }
        }

        let mut net_ids: HashMap<usize, usize> = HashMap::new();
        let mut power_net = vec![None; n];
        for i in 0..n {
            if nodes[i].ty == NodeType::Power {
                let r = find(&mut uf, i);
                let k = net_ids.len();
                power_net[i] = Some(*net_ids.entry(r).or_insert(k));
            }
        }
        let net_rps = vec![0.0; net_ids.len()];
        // Each meter on a propeller shaft reads actual speed, including coast-down.
        let mut prop_meters = Vec::new();
        let mut motor_meters = Vec::new();
        for meter in parts.iter().filter(|p| p.id == "torque_meter") {
            let Some(net) = meter.nodes.iter().find_map(|&n| power_net[n]) else { continue };
            let on_shaft = |p: &PartSim| p.nodes.iter().any(|&n| power_net[n] == Some(net));
            let (pi, meters) = if let Some(pi) = parts.iter().position(|p| p.prop && on_shaft(p)) {
                (pi, &mut prop_meters)
            } else if let Some(pi) = parts.iter().position(|p| p.beh == Behaviour::Motor && on_shaft(p)) {
                (pi, &mut motor_meters)
            } else {
                continue;
            };
            for &n in &meter.nodes {
                if nodes[n].ty == NodeType::Number && nodes[n].key.starts_with("rps") {
                    meters.push((pi, n));
                }
            }
        }

        // ---- joints
        let mut joints = vec![];
        let mut by_pos: HashMap<([i32; 3], String), CompRef> = HashMap::new();
        for (r, c) in v.components() {
            by_pos.insert((c.vp, c.part.clone()), r);
        }
        for pi in 0..parts.len() {
            let c = v.component(parts[pi].comp);
            let Some(p) = cat.part(&c.part) else { continue };
            let Some(ch) = &p.child else { continue };
            let at = c.to_vehicle(ch.voxel_location);
            let child = by_pos.get(&(at, ch.part.clone())).copied().or_else(|| {
                v.components()
                    .filter(|(r, cc)| cc.part == ch.part && r.0 != parts[pi].comp.0)
                    .min_by_key(|(_, cc)| (0..3).map(|k| (cc.vp[k] - at[k]).abs()).sum::<i32>())
                    .map(|(r, _)| r)
            });
            let Some(child) = child else { continue };
            let (b1, b2) = (parts[pi].comp.0, child.0);
            if b1 == b2 {
                continue;
            }
            let cpp = ch.constraint_pos_parent;
            let anchor = parts[pi].origin + parts[pi].rot * Vector::new(cpp[0] as f32, cpp[1] as f32, -(cpp[2] as f32));
            let local_axis = match p.param("constraint_axis").map(|x| x.round() as i32).unwrap_or(1) {
                0 => Vector::X,
                2 => -Vector::Z,
                _ => Vector::Y,
            };
            let prismatic = p.param("constraint_type") == Some(1.0);
            // In game a positive speed turns a turret or velocity pivot clockwise looking along
            // its axis (port crane: every arm axis came out mirrored under the opposite
            // convention), and Current Rotation counts the same way: rotate about -axis.
            let local_axis = if prismatic { local_axis } else { -local_axis };
            let axis = (parts[pi].rot * local_axis).normalize();
            let drive = match &parts[pi].beh {
                Behaviour::Joint(d) => *d,
                _ => JointDrive::Free,
            };
            let gear_ratio = prop_num(c, "gear_ratio").unwrap_or(1.0).max(0.1);
            let force_scalar = prop_num(c, "max_force_scalar").unwrap_or(1.0).clamp(0.05, 10.0);
            let vel_scalar = prop_num(c, "input_velocity").unwrap_or(1.0).clamp(0.05, 10.0);
            let max_force = p.param("max_motor_force").unwrap_or(100.0) as f32 * gear_ratio * force_scalar;
            // `max_motor_speed` (turret rings: 0.5) is likely rad/s: the port crane's large turret
            // turned about a turn a minute in game at 0.2 input. Parts without it: 1 turn/s.
            let max_speed = p.param("max_motor_speed").map(|x| x as f32 / TAU).unwrap_or(1.0) * vel_scalar / gear_ratio;
            let range = p.param("constraint_range_of_motion").unwrap_or(0.0) as f32;
            // Bullet constraints, as the game: btHingeConstraint for pivots and hinges,
            // btSliderConstraint for pistons.
            let handle = if prismatic {
                let lim = if range > 0.0 { range } else { 1.0 };
                phys.slider(bodies[b1], bodies[b2], anchor.to_array(), axis.to_array(), 0.0, lim)
            } else {
                phys.hinge(bodies[b1], bodies[b2], anchor.to_array(), axis.to_array())
            };
            parts[pi].joint = Some(joints.len());
            joints.push(JointSim { part: pi, handle, drive, prismatic, axis, anchor, b1, b2, max_speed, max_force, range, target: 0.0 });
        }

        let magalls: Vec<MagAllSim> = parts
            .iter()
            .enumerate()
            .filter(|(_, ps)| ps.beh == Behaviour::MagAll)
            .map(|(pi, ps)| MagAllSim {
                part: pi,
                body: ps.body,
                tip_local: ps.origin + ps.rot * Vector::new(0.0, 2.5 * VOXEL, 0.0),
                active: false,
                attached_body: None,
                force: 0.0,
                tip_world: [0.0; 3],
            })
            .collect();

        // ---- controls
        let mut control_info = vec![];
        for ps in &parts {
            match &ps.beh {
                Behaviour::Seat => {
                    for k in 1..=4 {
                        control_info.push(ControlInfo { name: format!("{}.axis_{k}", ps.name), kind: "axis", min: -1.0, max: 1.0, value: 0.0 });
                    }
                    for k in 1..=6 {
                        control_info.push(ControlInfo { name: format!("{}.hotkey_{k}", ps.name), kind: "hotkey", min: 0.0, max: 1.0, value: 0.0 });
                    }
                }
                Behaviour::Button(ButtonKind::Push) => control_info.push(ControlInfo { name: ps.name.clone(), kind: "button", min: 0.0, max: 1.0, value: 0.0 }),
                Behaviour::Button(ButtonKind::Toggle) => {
                    control_info.push(ControlInfo { name: ps.name.clone(), kind: "toggle", min: 0.0, max: 1.0, value: ps.on as i32 as f32 })
                }
                Behaviour::Lever => control_info.push(ControlInfo { name: ps.name.clone(), kind: "lever", min: ps.min, max: ps.max, value: ps.value }),
                Behaviour::Keypad => control_info.push(ControlInfo { name: ps.name.clone(), kind: "keypad", min: -1e6, max: 1e6, value: 0.0 }),
                _ => {}
            }
        }
        let controls = control_info.iter().map(|c| (c.name.clone(), c.value)).collect();

        let mut sim = VehicleSim {
            name: name.to_string(),
            bodies,
            body_voxels,
            geometry,
            spawn,
            parts,
            nodes,
            vals: vec![Value::None; n],
            src,
            power_net,
            net_rps,
            prop_meters,
            motor_meters,
            joints,
            magalls,
            controls,
            control_info,
            http_log: vec![],
            script_errors: vec![],
            tick: 0,
            warnings,
            drive,
            jets,
            kin: ([0.0; 3], [0.0; 3], 0.0),
            tilt: 0.0,
            attitude: [0.0; 2],
            clearance: 0.0,
        };
        sim.init_values();
        Ok(sim)
    }

    fn init_values(&mut self) {
        for i in 0..self.nodes.len() {
            if !self.nodes[i].input {
                self.vals[i] = match self.nodes[i].ty {
                    NodeType::Bool => Value::Bool(false),
                    NodeType::Number => Value::Num(0.0),
                    NodeType::Composite => Value::Comp(Composite::default()),
                    _ => Value::None,
                };
            }
        }
    }

    /// Wheels for viewers: centre, orientation, radius, width (physics world frame).
    pub fn wheel_poses(&self, phys: &swb_bullet::World, cfg: &SimConfig) -> Vec<([f32; 3], [f32; 4], f32, f32)> {
        self.drive.wheel_poses(phys, &self.bodies, &cfg.params.drive)
    }

    pub fn geometry(&self) -> &Geometry {
        &self.geometry
    }

    /// Parts with their names, positions and logic nodes, as the signals and controls use them.
    pub fn layout(&self) -> Vec<PartLayout> {
        self.parts
            .iter()
            .map(|ps| PartLayout {
                name: ps.name.clone(),
                part: ps.id.clone(),
                body: ps.body,
                vp: ps.vp,
                custom_name: ps.custom_name.clone(),
                kind: match ps.beh {
                    Behaviour::Seat => "seat",
                    Behaviour::Button(ButtonKind::Push) => "button",
                    Behaviour::Button(ButtonKind::Toggle) => "toggle",
                    Behaviour::Lever => "lever",
                    Behaviour::Keypad => "keypad",
                    Behaviour::Microcontroller => "microcontroller",
                    _ => "",
                },
                nodes: ps.nodes.iter().map(|&i| (self.nodes[i].key.clone(), self.nodes[i].ty, self.nodes[i].input)).collect(),
            })
            .collect()
    }

    /// Signals the simulator computes from its own models that a part's logic output also
    /// reports in the game: (signal, `part.node`). `engine_N.rps` is its crankshaft's RPS output.
    pub fn aliases(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        for e in &self.drive.engines {
            let Some(&pi) = e.rps_parts.iter().find(|&&pi| self.parts[pi].id.starts_with("modular_engine_crankshaft")) else { continue };
            let ps = &self.parts[pi];
            if let Some(&n) = ps.nodes.iter().find(|&&n| !self.nodes[n].input && self.nodes[n].ty == NodeType::Number) {
                out.push((format!("{}.rps", e.name), format!("{}.{}", ps.name, self.nodes[n].key)));
            }
        }
        out
    }

    pub fn control_list(&self) -> Vec<ControlInfo> {
        self.control_info
            .iter()
            .map(|c| ControlInfo { value: self.controls.get(&c.name).copied().unwrap_or(c.value), ..c.clone() })
            .collect()
    }

    /// Sets a control (axis/button/lever/keypad) by name. Returns false if there is none.
    pub fn set_control(&mut self, name: &str, value: f32) -> bool {
        match self.controls.get_mut(name) {
            Some(v) => {
                *v = value;
                true
            }
            None => false,
        }
    }

    /// Supply one measured propeller speed for the next physics tick only.
    /// This bypasses shaft dynamics for replay while preserving pitch, forces and feedback.
    pub fn replay_propeller_rps(&mut self, name: &str, speed: f32) -> bool {
        if !speed.is_finite() || speed < 0.0 {
            return false;
        }
        let Some(p) = self.parts.iter_mut().find(|p| p.prop && p.name == name) else { return false };
        p.replay_rps = Some(speed);
        true
    }

    /// Every output signal as `part.node` -> number (bools 0/1). Composites are left out.
    pub fn signals(&self) -> BTreeMap<String, f32> {
        let mut m = BTreeMap::new();
        for (i, nd) in self.nodes.iter().enumerate() {
            let val = if nd.input { self.src[i].map(|s| self.vals[s]).unwrap_or_default() } else { self.vals[i] };
            let x = match val {
                Value::Num(x) => x,
                Value::Bool(b) => b as i32 as f32,
                _ => continue,
            };
            if nd.input && !matches!(self.parts[nd.part].beh, Behaviour::Display | Behaviour::Motor) {
                continue;
            }
            m.insert(format!("{}.{}", self.parts[nd.part].name, nd.key), x);
        }
        for (ji, j) in self.jets.iter().enumerate() {
            m.insert(format!("jet_{}.spool", ji + 1), j.n);
        }
        for e in &self.drive.engines {
            m.insert(format!("{}.rps", e.name), e.omega / TAU);
            m.insert(format!("{}.torque", e.name), e.torque);
            m.insert(format!("{}.firing", e.name), e.firing as i32 as f32);
        }
        for mg in &self.magalls {
            let n = &self.parts[mg.part].name;
            m.insert(format!("{n}.x"), mg.tip_world[0]);
            m.insert(format!("{n}.y"), mg.tip_world[1]);
            m.insert(format!("{n}.z"), mg.tip_world[2]);
        }
        for em in &self.drive.electric_motors {
            m.insert(format!("{}.rps", em.name), em.rps);
            m.insert(format!("{}.torque", em.name), em.torque);
        }
        for (wi, w) in self.drive.wheels.iter().enumerate() {
            m.insert(format!("{}.rps", w.name), self.drive.wheel_omega(wi) / TAU);
            m.insert(format!("{}.load", w.name), w.load);
            m.insert(format!("{}.contact", w.name), w.contact as i32 as f32);
            m.insert(format!("{}.force", w.name), w.force);
            m.insert(format!("{}.side", w.name), w.side);
        }
        let (p, v, fwd) = self.kin;
        for (k, x) in ["x", "y", "z"].iter().zip(p) {
            m.insert(format!("vehicle.{k}"), x);
        }
        m.insert("vehicle.speed".into(), (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt());
        m.insert("vehicle.forward_speed".into(), fwd);
        m.insert("vehicle.kmh".into(), fwd * 3.6);
        m.insert("vehicle.clearance".into(), self.clearance);
        m.insert("vehicle.tilt".into(), self.tilt);
        m.insert("vehicle.pitch".into(), self.attitude[0]);
        m.insert("vehicle.roll".into(), self.attitude[1]);
        for (k, ps) in self.parts.iter().enumerate() {
            if ps.beh == Behaviour::ForceEmitter {
                m.insert(format!("{}.spool", ps.name), ps.value);
                if ps.prop {
                    m.insert(format!("{}.pitch", ps.name), ps.pitch);
                    m.insert(format!("{}.rps", ps.name), ps.omega);
                }
                // As the game engine reads them: the blades' speed after this tick's drag, the
                // network's speed, and the inflow.
                if let Some(b) = &ps.blade {
                    m.insert(format!("{}.rps", ps.name), 0.9999 * ps.omega - b.drain);
                    m.insert(format!("{}.net_rps", ps.name), ps.omega);
                    m.insert(format!("{}.inflow", ps.name), b.inflow);
                    m.insert(format!("{}.thrust", ps.name), b.drain * b.inertia * 1500.0 * b.efficiency);
                }
            }
            let _ = k;
        }
        m
    }

    fn input(&self, part: usize, k: usize) -> Value {
        let ins: Vec<usize> = self.parts[part].nodes.iter().copied().filter(|&n| self.nodes[n].input && self.nodes[n].ty.is_signal()).collect();
        ins.get(k).and_then(|&n| self.src[n]).map(|s| self.vals[s]).unwrap_or_default()
    }

    fn input_named(&self, part: usize, key: &str) -> Value {
        self.parts[part]
            .nodes
            .iter()
            .find(|&&n| self.nodes[n].input && self.nodes[n].key.starts_with(key))
            .and_then(|&n| self.src[n])
            .map(|s| self.vals[s])
            .unwrap_or_default()
    }

    fn outputs(&self, part: usize, ty: Option<NodeType>) -> Vec<usize> {
        self.parts[part].nodes.iter().copied().filter(|&n| !self.nodes[n].input && ty.is_none_or(|t| self.nodes[n].ty == t)).collect()
    }

    fn body_pose(&self, phys: &swb_bullet::World, b: usize) -> (Vector, Rotation, Vector, Vector) {
        let st = phys.state(self.bodies[b]);
        (Vector::from(st.pos), Rotation::from_array(st.rot), Vector::from(st.linvel), Vector::from(st.angvel))
    }

    /// Logic tick, actuators and forces, before the physics step.
    pub fn pre_step(&mut self, phys: &mut swb_bullet::World, cfg: &SimConfig) {
        let prm = &cfg.params;
        let mut next = self.vals.clone();
        let set = |next: &mut Vec<Value>, outs: &[usize], v: Value| {
            if let Some(&o) = outs.first() {
                next[o] = v;
            }
        };
        for net in self.net_rps.iter_mut() {
            *net = 0.0;
        }
        let mut new_rps = vec![0.0f32; self.net_rps.len()];
        let mut net_throttle = vec![0.0f32; self.net_rps.len()];
        let mut net_torque = vec![0.0f32; self.net_rps.len()];
        for pi in 0..self.parts.len() {
            let beh = self.parts[pi].beh.clone();
            let outs = self.outputs(pi, None);
            let b = |s: &Self, k: usize| s.input(pi, k).as_bool();
            let num = |s: &Self, k: usize| s.input(pi, k).as_num();
            match beh {
                Behaviour::Seat => {
                    let name = self.parts[pi].name.clone();
                    for &o in &outs {
                        let key = self.nodes[o].key.clone();
                        let v = if key == "occupied" {
                            Value::Bool(true)
                        } else if let Some(k) = key.strip_prefix("axis_") {
                            let target = self.controls.get(&format!("{name}.axis_{k}")).copied().unwrap_or(0.0);
                            match k.parse::<usize>().ok().filter(|i| (1..=4).contains(i)) {
                                Some(i) => {
                                    let ps = &mut self.parts[pi];
                                    let s = ps.axis_sensitivity[i - 1];
                                    ps.axes[i - 1] += (target - ps.axes[i - 1]) * s * s;
                                    Value::Num(ps.axes[i - 1])
                                }
                                None => Value::Num(target),
                            }
                        } else if let Some(k) = key.strip_prefix("hotkey_") {
                            let held = self.controls.get(&format!("{name}.hotkey_{k}")).copied().unwrap_or(0.0) > 0.5;
                            match k.parse::<usize>().ok().filter(|i| (1..=6).contains(i)) {
                                Some(i) => {
                                    let ps = &mut self.parts[pi];
                                    let i = i - 1;
                                    if !ps.hotkey_toggle[i] {
                                        ps.hotkeys[i] = held;
                                    } else if held && !ps.hotkeys_held[i] {
                                        ps.hotkeys[i] = !ps.hotkeys[i];
                                    }
                                    ps.hotkeys_held[i] = held;
                                    Value::Bool(ps.hotkeys[i])
                                }
                                None => Value::Bool(held),
                            }
                        } else {
                            continue;
                        };
                        next[o] = v;
                    }
                }
                Behaviour::Button(kind) => {
                    let c = self.controls.get(&self.parts[pi].name).copied().unwrap_or(0.0) > 0.5;
                    let external = b(self, 0);
                    let on = match kind {
                        ButtonKind::Push => c || external,
                        ButtonKind::Toggle => c ^ external,
                    };
                    set(&mut next, &self.outputs(pi, Some(NodeType::Bool)), Value::Bool(on));
                }
                Behaviour::Lever => {
                    let name = self.parts[pi].name.clone();
                    let (up, down) = (self.input_named(pi, "up").as_bool(), self.input_named(pi, "down").as_bool());
                    let ps = &mut self.parts[pi];
                    if let Some(c) = self.controls.get_mut(&name) {
                        if up {
                            *c += ps.inc;
                        }
                        if down {
                            *c -= ps.inc;
                        }
                        *c = c.clamp(ps.min, ps.max);
                        ps.value = *c;
                    }
                    let v = ps.value;
                    set(&mut next, &self.outputs(pi, Some(NodeType::Number)), Value::Num(v));
                }
                Behaviour::Keypad => {
                    let v = self.controls.get(&self.parts[pi].name).copied().unwrap_or(0.0);
                    set(&mut next, &self.outputs(pi, Some(NodeType::Number)), Value::Num(v));
                }
                Behaviour::ConstNum => set(&mut next, &outs, Value::Num(self.parts[pi].value)),
                Behaviour::ConstBool => set(&mut next, &outs, Value::Bool(true)),
                Behaviour::Gate(g) => {
                    let v = match g {
                        Gate::Not => Value::Bool(!b(self, 0)),
                        Gate::And => Value::Bool(b(self, 0) && b(self, 1)),
                        Gate::Or => Value::Bool(b(self, 0) || b(self, 1)),
                        Gate::Xor => Value::Bool(b(self, 0) ^ b(self, 1)),
                        Gate::Nand => Value::Bool(!(b(self, 0) && b(self, 1))),
                        Gate::Nor => Value::Bool(!(b(self, 0) || b(self, 1))),
                        Gate::Add => Value::Num(num(self, 0) + num(self, 1)),
                        Gate::Sub => Value::Num(num(self, 0) - num(self, 1)),
                        Gate::Mul => Value::Num(num(self, 0) * num(self, 1)),
                        Gate::Div => Value::Num(num(self, 0) / num(self, 1)),
                        Gate::Invert => Value::Num(-num(self, 0)),
                        Gate::Abs => Value::Num(num(self, 0).abs()),
                        Gate::Gt => Value::Bool(num(self, 0) > num(self, 1)),
                        Gate::Lt => Value::Bool(num(self, 0) < num(self, 1)),
                        Gate::Clamp => Value::Num(num(self, 0).clamp(self.parts[pi].min, self.parts[pi].max.max(self.parts[pi].min))),
                        Gate::Threshold => {
                            let x = num(self, 0);
                            Value::Bool(x >= self.parts[pi].min && x <= self.parts[pi].max)
                        }
                        Gate::Switch => Value::Num(if b(self, 1) { num(self, 0) } else { 0.0 }),
                        Gate::Func(_) => {
                            let xs: [f32; 8] = std::array::from_fn(|k| num(self, k));
                            Value::Num(self.parts[pi].expr.as_ref().map(|e| e.eval(&xs)).unwrap_or(0.0))
                        }
                    };
                    set(&mut next, &outs, v);
                }
                Behaviour::Microcontroller => {
                    let port_vals: Vec<Value> =
                        self.parts[pi].nodes.iter().map(|&nd| if self.nodes[nd].input { self.src[nd].map(|s| self.vals[s]).unwrap_or_default() } else { Value::None }).collect();
                    let node_ids = self.parts[pi].nodes.clone();
                    let tick = self.tick;
                    if let Some(mc) = self.parts[pi].mc.as_mut() {
                        mc.tick(&port_vals);
                        for (k, &nd) in node_ids.iter().enumerate() {
                            if !self.nodes[nd].input {
                                next[nd] = mc.port(k);
                            }
                        }
                        // Requests are answered at once with an empty body, like a local
                        // telemetry server; scripts that wait for replies keep going.
                        for (port, req) in mc.take_http_requests() {
                            mc.http_reply(port, &req, "");
                            self.http_log.push((tick, port, req));
                        }
                        for (id, e) in mc.script_errors() {
                            let msg = format!("{} script #{id}: {e}", self.parts[pi].name);
                            if !self.script_errors.contains(&msg) {
                                self.script_errors.push(msg);
                            }
                        }
                    }
                }
                Behaviour::Motor => {
                    let throttle = self.input_named(pi, "throttle").as_num().clamp(-1.0, 1.0);
                    let rps = throttle * self.parts[pi].max;
                    for &nd in &self.parts[pi].nodes {
                        if let Some(net) = self.power_net[nd] {
                            net_torque[net] += self.parts[pi].torque;
                            if rps.abs() > new_rps[net].abs() {
                                new_rps[net] = rps;
                                net_throttle[net] = throttle;
                            }
                        }
                    }
                }
                Behaviour::Battery => {
                    set(&mut next, &self.outputs(pi, Some(NodeType::Number)), Value::Num(prm.battery_charge));
                }
                Behaviour::Joint(drive) => {
                    if let Some(j) = self.parts[pi].joint {
                        let x = self.input(pi, 0).as_num();
                        self.joints[j].target = match drive {
                            JointDrive::Free | JointDrive::Spring => 0.0,
                            _ => x,
                        };
                    }
                }
                Behaviour::MagAll => {
                    let on = self.input_named(pi, "magnet_toggle").as_bool();
                    if let Some(m) = self.magalls.iter_mut().find(|m| m.part == pi) {
                        m.active = on;
                    }
                }
                _ => {}
            }
        }
        self.net_rps = new_rps;
        self.vals = next;

        // Engines, shafts and wheels, then the engine speed back to the RPS outputs.
        if !self.drive.is_empty() {
            let view = LogicView { parts: &self.parts, nodes: &self.nodes, vals: &self.vals, src: &self.src };
            self.drive.step(phys, &self.bodies, cfg.ground, &prm.drive, &view);
            // Reflect the electric speed target and torque limit across a gearbox.
            // Direct drives have already populated their own power networks.
            for &(prop, motor, ratio) in &self.drive.geared_props {
                let throttle = self.input_named(motor, "throttle").as_num().clamp(-1.0, 1.0);
                let rps = throttle * self.parts[motor].max * ratio;
                for &nd in &self.parts[prop].nodes {
                    if let Some(net) = self.power_net[nd] {
                        net_torque[net] += self.parts[motor].torque / ratio.abs();
                        if rps.abs() > self.net_rps[net].abs() {
                            self.net_rps[net] = rps;
                            net_throttle[net] = throttle * ratio.signum();
                        }
                    }
                }
            }
            for e in &self.drive.engines {
                let rps = e.omega / TAU;
                for &p in &e.rps_parts {
                    for &nd in &self.parts[p].nodes {
                        if !self.nodes[nd].input && self.nodes[nd].ty == NodeType::Number {
                            self.vals[nd] = Value::Num(rps);
                        }
                    }
                }
            }
        }

        // Propellers: the game's shaft and blade model (re/README.md, "Propellers"). The shaft is
        // one network: every electric motor on it moves its own speed towards 20 rps by
        // `throttle` x the gap (at most 2 rps a tick, scaled by the electric supply), then keeps
        // 0.995 of it; the blades take a share of the shaft's speed that grows with pitch and
        // speed, and that share is the thrust. Speeds mix by inertia (a motor's and the
        // blades'); through a gearbox the game passes speed across every other tick, which
        // halves the mean rate.
        for pi in 0..self.parts.len() {
            let Some(b) = self.parts[pi].blade.clone() else { continue };
            let collective = self.input_named(pi, "collective").as_num();
            let p = (b.pitch0 + collective).clamp(-1.0, 1.0);
            if let Some(measured) = self.parts[pi].replay_rps.take() {
                self.parts[pi].omega = measured;
                self.parts[pi].value = measured / prm.motor_max_rps;
                continue;
            }
            let n = self.parts[pi].omega;
            let mut inertia = b.inertia;
            let mut impulse = 0.0;
            let mut geared = false;
            for &(_, m, ratio, g) in self.drive.prop_drive.iter().filter(|d| d.0 == pi) {
                let r = if ratio.abs() < 1e-3 { 1.0 } else { ratio };
                let im = self.parts[m].shaft_inertia;
                let thr = self.input_named(m, "throttle").as_num().clamp(-1.0, 1.0);
                let ms = n / r;
                let target = if thr >= 0.0 { 20.0 } else { -20.0 };
                let mut d = ((target - ms) * thr.abs()).clamp(-2.0 * thr.abs(), 2.0 * thr.abs());
                if d * thr < 0.0 {
                    d = 0.0;
                }
                let next = 0.995 * (ms + prm.motor_supply * d);
                impulse += im * (next - ms) / r;
                inertia += im / (r * r);
                geared |= g;
            }
            let s0 = 0.9999 * n;
            let c = (2.0 * s0 * b.rotation_speed * std::f32::consts::PI * b.length * p * 0.75 + p * b.inflow)
                * b.blade_efficiency
                * b.blades
                * 0.32;
            let x = (0.5 * c / b.inertia).clamp(-10.0, 10.0);
            let e = (1.0 - 1.0 / (x * x + 1.0)) * s0;
            impulse -= b.inertia * (n - (s0 - e));
            let ps = &mut self.parts[pi];
            ps.omega = n + impulse / (inertia * if geared { 2.0 } else { 1.0 });
            ps.pitch = p;
            ps.value = ps.omega / prm.motor_max_rps;
            if let Some(bl) = ps.blade.as_mut() {
                bl.drain = e;
                bl.p = p;
            }
        }

        // Force emitters spool towards their drive (thrust is applied in apply_environment).
        for pi in 0..self.parts.len() {
            if self.parts[pi].beh != Behaviour::ForceEmitter || self.parts[pi].blade.is_some() {
                continue;
            }
            let rps = self.parts[pi].nodes.iter().filter_map(|&nd| self.power_net[nd]).map(|n| self.net_rps[n]).fold(0.0f32, |a, x| if x.abs() > a.abs() { x } else { a });
            let qmax = self.parts[pi].nodes.iter().filter_map(|&nd| self.power_net[nd]).map(|n| net_torque[n]).fold(0.0f32, f32::max) * prm.motor_torque_scale;
            let mut u = (rps / prm.motor_max_rps).clamp(0.0, 1.0);
            if prm.prop_accel > 0.0 && self.parts[pi].prop {
                u = self.parts[pi].nodes.iter().filter_map(|&nd| self.power_net[nd])
                    .map(|n| net_throttle[n]).fold(0.0, f32::max);
            }
            let lag = (prm.fan_delay / DT).round() as usize;
            if lag > 0 {
                let ps = &mut self.parts[pi];
                ps.delay.push_back(u);
                u = if ps.delay.len() > lag { ps.delay.pop_front().unwrap_or(u) } else { 0.0 };
            }
            let target = u.powf(prm.fan_exponent);
            if self.parts[pi].prop {
                // The blade pitch follows the collective after `prop_delay`, with lag `prop_tau`.
                let mut c = self.input_named(pi, "collective").as_num().clamp(-1.0, 1.0);
                let lag = (prm.prop_delay / DT).round() as usize;
                let ps = &mut self.parts[pi];
                if lag > 0 {
                    ps.pdelay.push_back(c);
                    c = if ps.pdelay.len() > lag { ps.pdelay.pop_front().unwrap_or(c) } else { 0.0 };
                }
                ps.pitch += (c - ps.pitch) * (DT / prm.prop_tau.max(DT));
                if let Some(measured) = ps.replay_rps.take() {
                    ps.omega = measured;
                    ps.value = measured / prm.motor_max_rps;
                    continue;
                }
                if prm.prop_accel > 0.0 {
                    ps.wt += (u - ps.wt) * (DT / prm.motor_tau.max(DT));
                    // In the single-motor acceleration model a speed-increasing
                    // gearbox raises the output limit but reduces available torque.
                    let ratio = self.drive.geared_props.iter()
                        .find(|&&(prop, _, _)| prop == pi)
                        .map_or(1.0, |&(_, _, r)| r.abs());
                    let loss = prm.prop_coast + prm.prop_coast_cubic * ps.omega * ps.omega;
                    let accel = ps.wt * prm.prop_accel / ratio - loss * ps.omega;
                    ps.omega = (ps.omega + accel * DT).clamp(0.0, prm.motor_max_rps * ratio);
                    ps.value = ps.omega / prm.motor_max_rps;
                    continue;
                }
                // The motor drives the shaft towards its delayed target speed within its torque
                // limit; the blades' drag torque grows with their angle and the speed squared.
                let a = prm.prop_base_pitch + ps.pitch;
                ps.wt += (u * prm.motor_max_rps - ps.wt) * (DT / prm.motor_tau.max(DT));
                let j = prm.prop_inertia.max(1.0);
                let drive = (prm.motor_speed_gain * qmax * (ps.wt - ps.omega)).clamp(-qmax, qmax);
                let drag = prm.prop_torque_k * (prm.prop_drag + a * a) * ps.omega * ps.omega;
                ps.omega = (ps.omega + (drive - drag) / j * DT).max(0.0);
                ps.value = ps.omega / prm.motor_max_rps;
                continue;
            }
            let ps = &mut self.parts[pi];
            let s2 = ps.value * ps.value;
            let tau = if target > s2 { prm.fan_tau_up } else { prm.fan_tau_down };
            ps.value = (ps.value + (target - s2) / tau * DT).max(0.0);
        }

        for &(pi, node) in &self.prop_meters {
            self.vals[node] = Value::Num(self.parts[pi].omega);
        }

        // The meter upstream of the gearbox reads actual rotor speed divided
        // by the engaged ratio, even after the motor command drops to zero.
        for &(motor, node) in &self.motor_meters {
            if let Some(&(prop, _, ratio)) = self.drive.geared_props.iter().find(|&&(_, m, _)| m == motor) {
                self.vals[node] = Value::Num(self.parts[prop].omega / ratio);
            }
        }

        // Joint motors (Bullet hinge/slider motors; position targets become a velocity towards
        // the target, as btHingeConstraint::setMotorTarget does).
        for j in &self.joints {
            let max_speed = j.max_speed.max(0.01) * TAU;
            let impulse = j.max_force * DT;
            if j.prismatic {
                let pos = phys.slider_position(j.handle);
                match j.drive {
                    JointDrive::Extension => {
                        let lim = if j.range > 0.0 { j.range } else { 1.0 };
                        let v = ((j.target.clamp(0.0, lim) - pos) / (DT * 4.0)).clamp(-j.max_speed, j.max_speed);
                        phys.slider_motor(j.handle, true, v, j.max_force);
                    }
                    JointDrive::Spring => {
                        let v = (-pos / (DT * 8.0)).clamp(-j.max_speed, j.max_speed);
                        phys.slider_motor(j.handle, true, v, j.max_force);
                    }
                    _ => phys.slider_motor(j.handle, false, 0.0, 0.0),
                }
            } else {
                match j.drive {
                    JointDrive::Position => {
                        let range = if j.range > 0.0 { (j.range * TAU).min(0.495 * TAU) } else { f32::INFINITY };
                        let target = (j.target * TAU).clamp(-range, range);
                        let angle = phys.hinge_angle(j.handle);
                        let v = ((target - angle) / (DT * 4.0)).clamp(-max_speed, max_speed);
                        phys.hinge_motor(j.handle, true, v, impulse * 10.0);
                    }
                    JointDrive::Velocity => phys.hinge_motor(j.handle, true, j.target * max_speed, impulse * 10.0),
                    _ => phys.hinge_motor(j.handle, false, 0.0, 0.0),
                }
            }
        }

        // Bullet clears forces after every step: thrust, drag and buoyancy are re-applied each tick.
        self.apply_environment(phys, cfg);
        self.tick += 1;
    }

    fn apply_environment(&mut self, phys: &mut swb_bullet::World, cfg: &SimConfig) {
        let prm = &cfg.params;
        let wind = crate::g2p(prm.wind_at(self.tick as f32 * DT));
        for pi in 0..self.parts.len() {
            let ps = &self.parts[pi];
            if ps.beh != Behaviour::ForceEmitter {
                continue;
            }
            let (t, q, _, _) = self.body_pose(phys, ps.body);
            let axis = q * (ps.rot * Vector::Y);
            let at = t + q * ps.origin;
            // Propellers: the shaft speed the blades took, times their inertia and 1500 (the
            // game's force emitter), along the axis for positive pitch. The inflow for the next
            // tick: the air's speed through the disc along the axis.
            let thrust = match &ps.blade {
                Some(b) => {
                    let air = wind - Vector::from(phys.velocity_at(self.bodies[ps.body], at.to_array()));
                    let sign = if b.p >= 0.0 { 1.0 } else { -1.0 };
                    let inflow = air.dot(axis) * sign;
                    let thrust = b.drain * b.inertia * 1500.0 * b.efficiency * sign;
                    if let Some(bl) = self.parts[pi].blade.as_mut() {
                        bl.inflow = inflow;
                    }
                    thrust
                }
                None => ps.thrust_full * ps.value * ps.value,
            };
            if thrust == 0.0 {
                continue;
            }
            phys.force(self.bodies[self.parts[pi].body], (axis * thrust).to_array(), at.to_array());
        }
        // Wings, control surfaces and fins: plate forces from the air across them.
        let rho = if prm.air_scale_height > 0.0 {
            let y = self.kin.0[1];
            prm.air_density * (-(y.max(0.0)) / prm.air_scale_height).exp()
        } else {
            prm.air_density
        };
        for pi in 0..self.parts.len() {
            let Some((area, centre, control)) = self.parts[pi].aero else { continue };
            let ps = &self.parts[pi];
            let (t, q, _, _) = self.body_pose(phys, ps.body);
            let at = t + q * (ps.origin + centre);
            let vel = Vector::from(phys.velocity_at(self.bodies[ps.body], at.to_array())) - wind;
            let delta = if control { self.input_named(pi, "rotation").as_num().clamp(-1.0, 1.0) * prm.control_surface_deflection } else { 0.0 };
            // Wings: chord along local z, span along y; control surfaces and fins: chord along y,
            // span along z (as the game's aircraft place them). The normal is local x.
            let (chord, span) = if control { (Vector::Y, Vector::Z) } else { (Vector::Z, Vector::Y) };
            // Main wing sections (area 6 m^2 and up) with a mostly vertical normal have camber lift.
            let up = (ps.rot * Vector::X).dot(Vector::Y);
            let camber = if !control && area >= 6.0 * prm.surface_area_unit / 0.1 && up.abs() > 0.7 { prm.wing_camber * up.signum() } else { 0.0 };
            let f = aero::plate_force(q * (ps.rot * Vector::X), q * (ps.rot * chord), q * (ps.rot * span), delta, vel, rho, area, camber);
            if f.is_finite() && f.length() > 0.0 {
                phys.force(self.bodies[ps.body], f.to_array(), at.to_array());
            }
        }
        // Jet engines: spool towards the throttle; every exhaust pushes the vehicle.
        for ji in 0..self.jets.len() {
            let (chamber, comps, exhausts, body) = {
                let j = &self.jets[ji];
                (j.chamber, j.compressors.clone(), j.exhausts.clone(), j.body)
            };
            let throttle = self.input_named(chamber, "throttle").as_num();
            let starter = comps.iter().any(|&c| self.input_named(c, "compressor").as_bool());
            let n = aero::spool(self.jets[ji].n, throttle, starter, DT, prm.jet_spool_up, prm.jet_spool_down);
            self.jets[ji].n = n;
            // The engine's RPS (30 rps at full spool) and air pressure on the chamber and compressors.
            for &pi in std::iter::once(&chamber).chain(comps.iter()) {
                for k in 0..self.parts[pi].nodes.len() {
                    let nd = self.parts[pi].nodes[k];
                    if self.nodes[nd].input || self.nodes[nd].ty != NodeType::Number {
                        continue;
                    }
                    match self.nodes[nd].key.as_str() {
                        "rps" => self.vals[nd] = Value::Num(n * 30.0),
                        "air_pressure" => self.vals[nd] = Value::Num(n),
                        _ => {}
                    }
                }
            }
            let (t, q, v, _) = self.body_pose(phys, body);
            let thin = rho / prm.air_density.max(1e-3);
            let thrust = prm.jet_thrust_full * n * n * thin.powf(0.8);
            let _ = v;
            // An exhaust blows out along its local +y: the vehicle is pushed the other way.
            for &e in &exhausts {
                let at = t + q * self.parts[e].origin;
                let push = -(self.parts[e].rot * Vector::Y);
                phys.force(self.bodies[body], (q * push * thrust).to_array(), at.to_array());
            }
        }
        for bi in 0..self.bodies.len() {
            let h = self.bodies[bi];
            let n = self.body_voxels[bi].len();
            if n == 0 {
                continue;
            }
            let (t, q, v, _) = self.body_pose(phys, bi);
            let com = Vector::from(phys.com_world(h));
            // Drag on the speed through the air; with wind it acts at the voxels' centre.
            let wind = crate::g2p(prm.wind_at(self.tick as f32 * DT));
            let rel = v - wind;
            let speed = rel.length();
            let area = (n as f32).powf(2.0 / 3.0) * VOXEL * VOXEL;
            let f_air = -rel * speed * prm.air_drag * area;
            let at = if wind == Vector::ZERO {
                com
            } else {
                t + q * (self.body_voxels[bi].iter().copied().sum::<Vector>() / n as f32)
            };
            if f_air.is_finite() && speed > 0.0 {
                phys.force(h, f_air.to_array(), at.to_array());
            }
            if let Some(sea) = cfg.water {
                // Sample at most ~2000 voxels per body; scale forces accordingly.
                let stride = (n / 2000).max(1);
                let scale = stride as f32;
                let vol = VOXEL * VOXEL * VOXEL * prm.buoyancy_fill;
                let mut forces = vec![];
                for c in self.body_voxels[bi].iter().step_by(stride) {
                    let p = t + q * *c;
                    let depth = sea - p.y;
                    if depth <= -VOXEL / 2.0 {
                        continue;
                    }
                    let frac = ((depth + VOXEL / 2.0) / VOXEL).clamp(0.0, 1.0);
                    let up = Vector::Y * prm.water_density * prm.gravity * vol * frac * scale;
                    let pv = Vector::from(phys.velocity_at(h, p.to_array()));
                    let drag = -pv * prm.water_drag * frac * scale;
                    forces.push((up + drag, p));
                }
                for (f, p) in forces {
                    phys.force(h, f.to_array(), p.to_array());
                }
            }
        }
    }

    /// Sensors read the new physics state.
    pub fn post_step(&mut self, phys: &swb_bullet::World, cfg: &SimConfig) {
        let _ = cfg;
        let time = self.tick as f32 * DT;
        if let Some(&h) = self.bodies.first() {
            let st = phys.state(h);
            let q = Rotation::from_array(st.rot);
            let fwd = q * Vector::new(0.0, 0.0, -1.0);
            let vel = Vector::from(st.linvel);
            self.kin = (p2g(Vector::from(st.pos)), p2g(vel), vel.dot(fwd));
            self.tilt = (q * Vector::Y).y.clamp(-1.0, 1.0).acos().to_degrees();
            self.attitude = [fwd.y.clamp(-1.0, 1.0).asin().to_degrees(), (q * Vector::X).y.clamp(-1.0, 1.0).asin().to_degrees()];
        }
        let mut low = f32::INFINITY;
        for (bi, vox) in self.body_voxels.iter().enumerate() {
            let (t, q, _, _) = self.body_pose(phys, bi);
            for c in vox {
                low = low.min((t + q * *c).y - VOXEL / 2.0);
            }
        }
        self.clearance = low - cfg.ground.unwrap_or(0.0);
        for pi in 0..self.parts.len() {
            let beh = self.parts[pi].beh.clone();
            match beh {
                Behaviour::Sensor(s) => {
                    let ps = &self.parts[pi];
                    let (t, q, _, w) = self.body_pose(phys, ps.body);
                    let pos_p = t + q * ps.origin;
                    let rot_p = Mat3::from_quat(q) * ps.rot;
                    // Game-frame axes of the part.
                    let gx = p2g(rot_p * Vector::X);
                    let gy = p2g(rot_p * Vector::Y);
                    let gz = p2g(rot_p * Vector::Z);
                    // Physics Z is mirrored: the part's game +z axis is physics -Z rotated.
                    let gz = [-gz[0], -gz[1], -gz[2]];
                    let pos = p2g(pos_p);
                    let vel = p2g(Vector::from(phys.velocity_at(self.bodies[ps.body], pos_p.to_array())));
                    let wg = p2g(w);
                    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                    let outs = self.outputs(pi, None);
                    let numout = |vals: &mut Vec<Value>, k: usize, x: f32| {
                        if let Some(&o) = outs.get(k) {
                            vals[o] = Value::Num(x);
                        }
                    };
                    match s {
                        Sensor::Altimeter => numout(&mut self.vals, 0, pos[1]),
                        Sensor::Gps => {
                            numout(&mut self.vals, 0, pos[0]);
                            numout(&mut self.vals, 1, pos[2]);
                        }
                        Sensor::Compass => numout(&mut self.vals, 0, -(gz[0].atan2(gz[2])) / TAU),
                        Sensor::Tilt => numout(&mut self.vals, 0, gy[1].clamp(-1.0, 1.0).asin() / TAU),
                        Sensor::AngularSpeed => numout(&mut self.vals, 0, dot(wg, gy) / TAU),
                        Sensor::LinearSpeed => numout(&mut self.vals, 0, dot(vel, gy)),
                        Sensor::Clock => numout(&mut self.vals, 0, 0.5),
                        Sensor::Physics => {
                            // The game's Euler angles (a tilt about the world x axis, the heading, a
                            // roll about the sensor's forward axis) and the angular rates about the
                            // sensor's own axes, in turns per second.
                            let (a, heading, b) = aero::game_euler(gx, gy, gz);
                            // Positive heading turns the nose to the left, like the compass. The
                            // game's yaw-rate channel has the opposite sign (right turn positive),
                            // as the fifth flight log confirmed; the heading and rate signs must
                            // therefore be converted independently in the controller.
                            let yaw = -heading;
                            let e = [a, yaw, b];
                            // Body rates from the change of the axes (R_prev^T R), so they follow the
                            // same frame as the angles.
                            let rates = match self.parts[pi].prev_axes {
                                Some(p) => {
                                    let m = |i: usize, j: usize| dot(p[i], [gx, gy, gz][j]);
                                    [(m(2, 1) - m(1, 2)) / 2.0 / DT / TAU, (m(0, 2) - m(2, 0)) / 2.0 / DT / TAU, (m(1, 0) - m(0, 1)) / 2.0 / DT / TAU]
                                }
                                None => [0.0; 3],
                            };
                            self.parts[pi].prev_axes = Some([gx, gy, gz]);
                            self.parts[pi].prev_euler = Some(e);
                            let mut c = Composite::default();
                            for (k, x) in pos.iter().enumerate() {
                                c.set_num(1 + k, *x);
                            }
                            for (k, x) in e.iter().enumerate() {
                                c.set_num(4 + k, *x);
                            }
                            c.set_num(7, dot(vel, gx));
                            c.set_num(8, dot(vel, gy));
                            c.set_num(9, dot(vel, gz));
                            // Channels 10 and 12 are not body rates: the game rotates them with the
                            // heading (ninth and tenth flight logs: nose-up tilt rate =
                            // -(cos h * ch10 + sin h * ch12), h the compass, r = 0.985). Built
                            // here from the body's tilt rates (nose-up p, right-side-up q, the
                            // derivatives of channels 15 and 16) by that rotation.
                            let (p, q) = (-rates[0], rates[2]);
                            let (sh, ch) = yaw.sin_cos();
                            c.set_num(10, -ch * p + sh * q);
                            c.set_num(11, rates[1]);
                            c.set_num(12, -sh * p - ch * q);
                            c.set_num(13, (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt());
                            c.set_num(14, w.length() / TAU);
                            // The game also exposes direct local-axis tilt and compass outputs.
                            // Unlike the Euler channels, these do not jump through a +-pi branch.
                            c.set_num(15, gz[1].clamp(-1.0, 1.0).asin() / TAU);
                            c.set_num(16, gx[1].clamp(-1.0, 1.0).asin() / TAU);
                            c.set_num(17, yaw / TAU);
                            let prm = &cfg.params;
                            let t = self.tick as f32 * DT;
                            if prm.sensor_glitch_period > 0.0 && t >= prm.sensor_glitch_start && (t - prm.sensor_glitch_start) % prm.sensor_glitch_period < prm.sensor_glitch_len {
                                c.set_num(2, 0.0);
                                c.set_num(4, std::f32::consts::PI);
                                c.set_num(6, -std::f32::consts::PI);
                            }
                            let comp_outs: Vec<usize> = outs.iter().copied().filter(|&o| self.nodes[o].ty == NodeType::Composite).collect();
                            if let Some(&o) = comp_outs.first() {
                                self.vals[o] = Value::Comp(c);
                            }
                        }
                    }
                }
                Behaviour::Joint(_) => {
                    let Some(j) = self.parts[pi].joint else { continue };
                    let js = &self.joints[j];
                    let (t1, q1, _, _) = self.body_pose(phys, js.b1);
                    let (t2, q2, _, _) = self.body_pose(phys, js.b2);
                    let x = if js.prismatic {
                        let a1 = t1 + q1 * js.anchor;
                        let a2 = t2 + q2 * js.anchor;
                        (a2 - a1).dot(q1 * js.axis)
                    } else {
                        // The angle the motor drives (Bullet's hinge angle), so a servo at rest
                        // reports its own target, as in game.
                        phys.hinge_angle(js.handle) / TAU
                    };
                    let outs = self.outputs(pi, Some(NodeType::Number));
                    if let Some(&o) = outs.first() {
                        self.vals[o] = Value::Num(x);
                    }
                }
                Behaviour::MagAll => {
                    if let Some(m) = self.magalls.iter().find(|m| m.part == pi) {
                        let conn = m.attached_body.is_some();
                        let force = m.force;
                        if let Some(&o) = self.outputs(pi, Some(NodeType::Bool)).first() {
                            self.vals[o] = Value::Bool(conn);
                        }
                        if let Some(&o) = self.outputs(pi, Some(NodeType::Number)).first() {
                            self.vals[o] = Value::Num(force);
                        }
                    }
                }
                _ => {}
            }
        }
        let _ = time;
    }
}

/// SWBL-style names (see swbl::compile::node_key), kept local to avoid a dependency.
fn swbl_key(label: &str) -> String {
    let mut s = String::new();
    let mut depth = 0;
    for c in label.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ if depth > 0 => {}
            c if c.is_ascii_alphanumeric() => s.push(c.to_ascii_lowercase()),
            _ => {
                if !s.ends_with('_') {
                    s.push('_')
                }
            }
        }
    }
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "node".into()
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        format!("n{s}")
    } else {
        s
    }
}

fn swbl_keys(nodes: &[(String, bool)]) -> Vec<String> {
    let base: Vec<String> = nodes.iter().map(|(l, _)| swbl_key(l)).collect();
    let mut keys: Vec<String> = base
        .iter()
        .zip(nodes)
        .map(|(k, (_, input))| if base.iter().filter(|b| *b == k).count() > 1 { format!("{k}_{}", if *input { "in" } else { "out" }) } else { k.clone() })
        .collect();
    for i in 0..keys.len() {
        let dups: Vec<usize> = (0..keys.len()).filter(|&j| keys[j] == keys[i]).collect();
        if dups.len() > 1 {
            for (n, &j) in dups.iter().enumerate().skip(1) {
                keys[j] = format!("{}_{}", keys[j], n + 1);
            }
        }
    }
    keys
}

/// Greedy merge of voxel cells (physics-space integer coordinates) into boxes: runs along x,
/// grown along z, then y. Bullet compounds stay small even for large hulls.
fn merge_boxes(cells: &std::collections::HashSet<[i32; 3]>) -> Vec<swb_bullet::BoxShape> {
    let mut sorted: Vec<[i32; 3]> = cells.iter().copied().collect();
    sorted.sort_by_key(|c| (c[1], c[2], c[0]));
    let mut used = std::collections::HashSet::new();
    let mut out = vec![];
    for &c in &sorted {
        if used.contains(&c) {
            continue;
        }
        let free = |p: [i32; 3], used: &std::collections::HashSet<[i32; 3]>| cells.contains(&p) && !used.contains(&p);
        let mut x1 = c[0];
        while free([x1 + 1, c[1], c[2]], &used) {
            x1 += 1;
        }
        let mut z1 = c[2];
        'z: loop {
            for x in c[0]..=x1 {
                if !free([x, c[1], z1 + 1], &used) {
                    break 'z;
                }
            }
            z1 += 1;
        }
        let mut y1 = c[1];
        'y: loop {
            for x in c[0]..=x1 {
                for z in c[2]..=z1 {
                    if !free([x, y1 + 1, z], &used) {
                        break 'y;
                    }
                }
            }
            y1 += 1;
        }
        for x in c[0]..=x1 {
            for y in c[1]..=y1 {
                for z in c[2]..=z1 {
                    used.insert([x, y, z]);
                }
            }
        }
        let lo = Vector::new(c[0] as f32, c[1] as f32, c[2] as f32) * VOXEL;
        let hi = Vector::new(x1 as f32, y1 as f32, z1 as f32) * VOXEL;
        let center = (lo + hi) / 2.0;
        let half = (hi - lo) / 2.0 + Vector::splat(VOXEL / 2.0);
        out.push(swb_bullet::BoxShape { center: center.to_array(), half: half.to_array() });
    }
    out
}
