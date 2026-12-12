//! One vehicle in the world: bodies, joints, parts, logic.

use crate::parts::{self, Behaviour, ButtonKind, Gate, JointDrive, Sensor};
use crate::world::SimConfig;
use crate::{DT, VOXEL, g2p, p2g};
use rapier3d::prelude::*;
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

#[derive(Debug, Clone)]
struct Node {
    part: usize,
    key: String,
    ty: NodeType,
    input: bool,
}

struct PartSim {
    comp: CompRef,
    id: String,
    name: String,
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
    thrust_full: f32,
}

struct JointSim {
    part: usize,
    handle: ImpulseJointHandle,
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

pub struct VehicleSim {
    pub name: String,
    pub bodies: Vec<RigidBodyHandle>,
    body_voxels: Vec<Vec<Vector>>,
    geometry: Geometry,
    parts: Vec<PartSim>,
    nodes: Vec<Node>,
    /// Output values by node (inputs read their source's value).
    vals: Vec<Value>,
    src: Vec<Option<usize>>,
    /// Power network id per node (power nodes only).
    power_net: Vec<Option<usize>>,
    net_rps: Vec<f32>,
    joints: Vec<JointSim>,
    pub controls: BTreeMap<String, f32>,
    control_info: Vec<ControlInfo>,
    /// HTTP requests scripts made: (tick, port, request).
    pub http_log: Vec<(u64, u16, String)>,
    pub script_errors: Vec<String>,
    tick: u64,
    pub warnings: Vec<String>,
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
    pub fn build(v: &Vehicle, cat: &Catalog, name: &str, phys: &mut PhysicsWorld, cfg: &SimConfig) -> anyhow::Result<VehicleSim> {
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
            let base = c.prop("custom_name").filter(|s| !s.trim().is_empty()).map(|s| swbl_key(s)).unwrap_or_else(|| {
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
                thrust_full: 0.0,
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
                    let d = p.vectors.get("force_dir").copied().unwrap_or([0.0, 1.0, 0.0]);
                    ps.min = 0.0;
                    ps.inc = 0.0; // spool state lives in `value`
                    ps.max = 0.0;
                    let _ = d;
                }
                Behaviour::Motor => ps.max = p.param("max_motor_speed").map(|x| x as f32).unwrap_or(prm.motor_max_rps),
                _ => {}
            }
            part_of.insert(r, parts.len());
            parts.push(ps);
        }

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
        let min_y = all_voxels.iter().map(|v| v[1]).min().unwrap() as f32 * VOXEL - VOXEL / 2.0;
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
        for (bi, vox) in solid.iter().enumerate() {
            let mut mp = MassProperties::default();
            let mut ivox = vec![];
            let mut centers = vec![];
            let mut colors = vec![];
            let mut per_part: HashMap<usize, usize> = HashMap::new();
            for (_, pi) in vox {
                *per_part.entry(*pi).or_default() += 1;
            }
            for (gv, pi) in vox {
                let c = v.component(parts[*pi].comp);
                let m = cat.part(&c.part).map(|p| p.mass as f32).unwrap_or(1.0) / per_part[pi] as f32;
                let center = voxel_p(*gv);
                let i = VOXEL * VOXEL / 6.0 * m;
                mp = mp + MassProperties::new(center, m.max(1e-3), Vector::new(i, i, i).max(Vector::splat(1e-6)));
                ivox.push(IVector::new(gv[0], gv[1], -gv[2]));
                centers.push(center);
                colors.push(hex_color(c.prop("bc")));
            }
            if mp.inv_mass > 0.0 {
                mp.inv_principal_inertia /= prm.inertia_scale.max(1e-3);
            }
            let rb = RigidBodyBuilder::dynamic()
                .translation(t)
                .additional_mass_properties(mp)
                .linear_damping(prm.linear_damping)
                .angular_damping(prm.angular_damping)
                .can_sleep(false);
            let h = phys.insert_body(rb);
            if !ivox.is_empty() {
                phys.insert_collider(
                    ColliderBuilder::voxels(Vector::splat(VOXEL), &ivox)
                        .translation(Vector::splat(-VOXEL / 2.0))
                        .density(0.0)
                        .friction(prm.friction),
                    Some(h),
                );
            }
            let _ = bi;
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
                node_voxel.push((c.to_vehicle(pos), c.rot.apply(face)));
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
            let axis = (parts[pi].rot * Vector::Y).normalize();
            let prismatic = p.param("constraint_type") == Some(1.0);
            let drive = match &parts[pi].beh {
                Behaviour::Joint(d) => *d,
                _ => JointDrive::Free,
            };
            let max_force = p.param("max_motor_force").unwrap_or(100.0) as f32;
            let max_speed = p.param("max_motor_speed").unwrap_or(1.0) as f32;
            let range = p.param("constraint_range_of_motion").unwrap_or(0.0) as f32;
            let data: GenericJoint = if prismatic {
                let mut j = PrismaticJointBuilder::new(axis).local_anchor1(anchor).local_anchor2(anchor);
                let lim = if range > 0.0 { range } else { 1.0 };
                j = j.limits([0.0, lim]);
                j.into()
            } else {
                RevoluteJointBuilder::new(axis).local_anchor1(anchor).local_anchor2(anchor).into()
            };
            let handle = phys.insert_impulse_joint(bodies[b1], bodies[b2], data);
            parts[pi].joint = Some(joints.len());
            joints.push(JointSim { part: pi, handle, drive, prismatic, axis, anchor, b1, b2, max_speed, max_force, range, target: 0.0 });
        }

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
            parts,
            nodes,
            vals: vec![Value::None; n],
            src,
            power_net,
            net_rps,
            joints,
            controls,
            control_info,
            http_log: vec![],
            script_errors: vec![],
            tick: 0,
            warnings,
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

    pub fn geometry(&self) -> &Geometry {
        &self.geometry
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
        for (k, ps) in self.parts.iter().enumerate() {
            if ps.beh == Behaviour::ForceEmitter {
                m.insert(format!("{}.spool", ps.name), ps.value);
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

    fn body_pose(&self, phys: &PhysicsWorld, b: usize) -> (Vector, Rotation, Vector, Vector) {
        let rb = &phys.bodies[self.bodies[b]];
        (rb.translation(), *rb.rotation(), rb.linvel(), rb.angvel())
    }

    /// Logic tick, actuators and forces, before the physics step.
    pub fn pre_step(&mut self, phys: &mut PhysicsWorld, cfg: &SimConfig) {
        let prm = &cfg.params;
        let mut next = self.vals.clone();
        let mut set = |next: &mut Vec<Value>, outs: &[usize], v: Value| {
            if let Some(&o) = outs.first() {
                next[o] = v;
            }
        };
        for net in self.net_rps.iter_mut() {
            *net = 0.0;
        }
        let mut new_rps = vec![0.0f32; self.net_rps.len()];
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
                            Value::Num(self.controls.get(&format!("{name}.axis_{k}")).copied().unwrap_or(0.0))
                        } else if let Some(k) = key.strip_prefix("hotkey_") {
                            Value::Bool(self.controls.get(&format!("{name}.hotkey_{k}")).copied().unwrap_or(0.0) > 0.5)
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
                            if rps.abs() > new_rps[net].abs() {
                                new_rps[net] = rps;
                            }
                        }
                    }
                }
                Behaviour::Battery => {
                    set(&mut next, &self.outputs(pi, Some(NodeType::Number)), Value::Num(1.0));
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
                _ => {}
            }
        }
        self.net_rps = new_rps;
        self.vals = next;

        // Force emitters spool towards their drive (thrust is applied in apply_environment).
        for pi in 0..self.parts.len() {
            if self.parts[pi].beh != Behaviour::ForceEmitter {
                continue;
            }
            let rps = self.parts[pi].nodes.iter().filter_map(|&nd| self.power_net[nd]).map(|n| self.net_rps[n]).fold(0.0f32, |a, x| if x.abs() > a.abs() { x } else { a });
            let u = (rps / prm.motor_max_rps).clamp(0.0, 1.0);
            let target = u.powf(prm.fan_exponent);
            let ps = &mut self.parts[pi];
            let s2 = ps.value * ps.value;
            let tau = if target > s2 { prm.fan_tau_up } else { prm.fan_tau_down };
            ps.value = (ps.value + (target - s2) / tau * DT).max(0.0);
        }

        // Joint motors.
        for j in &self.joints {
            let Some(joint) = phys.impulse_joints.get_mut(j.handle, true) else { continue };
            let axis = if j.prismatic { JointAxis::LinX } else { JointAxis::AngX };
            let stiffness = j.max_force * 50.0;
            let damping = j.max_force * 5.0;
            match j.drive {
                JointDrive::Position => {
                    let range = if j.range > 0.0 { j.range * TAU } else { f32::INFINITY };
                    let angle = (j.target * TAU).clamp(-range, range);
                    joint.data.set_motor_position(axis, angle, stiffness, damping);
                    joint.data.set_motor_max_force(axis, j.max_force * 10.0);
                }
                JointDrive::Velocity => {
                    joint.data.set_motor_velocity(axis, j.target * j.max_speed * TAU, 1.0);
                    joint.data.set_motor_max_force(axis, j.max_force * 10.0);
                }
                JointDrive::Extension => {
                    joint.data.set_motor_position(axis, j.target.max(0.0), stiffness, damping);
                    joint.data.set_motor_max_force(axis, j.max_force);
                }
                JointDrive::Spring => {
                    joint.data.set_motor_position(axis, 0.0, j.max_force * 20.0, j.max_force * 2.0);
                }
                JointDrive::Free => {}
            }
        }

        // Forces persist in Rapier until reset: clear, then thrust, drag and buoyancy.
        for &h in &self.bodies {
            let rb = &mut phys.bodies[h];
            rb.reset_forces(true);
            rb.reset_torques(true);
        }
        self.apply_environment(phys, cfg);
        self.tick += 1;
    }

    fn apply_environment(&mut self, phys: &mut PhysicsWorld, cfg: &SimConfig) {
        let prm = &cfg.params;
        // Thrust is applied here (after the force reset) from the spool state computed above.
        for pi in 0..self.parts.len() {
            let ps = &self.parts[pi];
            if ps.beh != Behaviour::ForceEmitter {
                continue;
            }
            let thrust = ps.thrust_full * ps.value * ps.value;
            if thrust <= 0.0 {
                continue;
            }
            let rb = &phys.bodies[self.bodies[ps.body]];
            let (t, q) = (rb.translation(), *rb.rotation());
            let force = q * (ps.rot * Vector::Y) * thrust;
            let at = t + q * ps.origin;
            phys.bodies[self.bodies[ps.body]].add_force_at_point(force, at, true);
        }
        for (bi, &h) in self.bodies.iter().enumerate() {
            let n = self.body_voxels[bi].len();
            if n == 0 {
                continue;
            }
            let rb = &phys.bodies[h];
            let (t, q, v) = (rb.translation(), *rb.rotation(), rb.linvel());
            let speed = v.length();
            let area = (n as f32).powf(2.0 / 3.0) * VOXEL * VOXEL;
            let mut f_air = -v * speed * prm.air_drag * area;
            if !f_air.is_finite() {
                f_air = Vector::ZERO;
            }
            let mut forces: Vec<(Vector, Vector)> = vec![];
            if let Some(sea) = cfg.water {
                // Sample at most ~2000 voxels per body; scale forces accordingly.
                let stride = (n / 2000).max(1);
                let scale = stride as f32;
                let vol = VOXEL * VOXEL * VOXEL * prm.buoyancy_fill;
                for c in self.body_voxels[bi].iter().step_by(stride) {
                    let p = t + q * *c;
                    let depth = sea - p.y;
                    if depth <= -VOXEL / 2.0 {
                        continue;
                    }
                    let frac = ((depth + VOXEL / 2.0) / VOXEL).clamp(0.0, 1.0);
                    let up = Vector::Y * prm.water_density * prm.gravity * vol * frac * scale;
                    let pv = rb.velocity_at_point(p);
                    let drag = -pv * prm.water_drag * frac * scale;
                    forces.push((up + drag, p));
                }
            }
            let rb = &mut phys.bodies[h];
            rb.add_force(f_air, true);
            for (f, p) in forces {
                rb.add_force_at_point(f, p, true);
            }
        }
    }

    /// Sensors read the new physics state.
    pub fn post_step(&mut self, phys: &PhysicsWorld, cfg: &SimConfig) {
        let _ = cfg;
        let time = self.tick as f32 * DT;
        for pi in 0..self.parts.len() {
            let beh = self.parts[pi].beh.clone();
            match beh {
                Behaviour::Sensor(s) => {
                    let ps = &self.parts[pi];
                    let (t, q, v, w) = self.body_pose(phys, ps.body);
                    let pos_p = t + q * ps.origin;
                    let rot_p = Mat3::from_quat(q) * ps.rot;
                    // Game-frame axes of the part.
                    let gx = p2g(rot_p * Vector::X);
                    let gy = p2g(rot_p * Vector::Y);
                    let gz = p2g(rot_p * Vector::Z);
                    // Physics Z is mirrored: the part's game +z axis is physics -Z rotated.
                    let gz = [-gz[0], -gz[1], -gz[2]];
                    let pos = p2g(pos_p);
                    let vel = p2g(phys.bodies[self.bodies[ps.body]].velocity_at_point(pos_p));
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
                            let roll = -gz[1].clamp(-1.0, 1.0).asin();
                            let pitch = gx[1].clamp(-1.0, 1.0).asin();
                            let yaw = gz[0].atan2(gz[2]);
                            let e = [roll, yaw, pitch];
                            let wrap = |d: f32| (d + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
                            let rates = match self.parts[pi].prev_euler {
                                Some(p) => [0, 1, 2].map(|k| wrap(e[k] - p[k]) / DT / TAU),
                                None => [0.0; 3],
                            };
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
                            for (k, x) in rates.iter().enumerate() {
                                c.set_num(10 + k, *x);
                            }
                            c.set_num(13, (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt());
                            c.set_num(14, w.length() / TAU);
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
                        let rel = q1.inverse() * q2;
                        let s = Vector::new(rel.x, rel.y, rel.z).dot(js.axis);
                        2.0 * s.atan2(rel.w) / TAU
                    };
                    let outs = self.outputs(pi, Some(NodeType::Number));
                    if let Some(&o) = outs.first() {
                        self.vals[o] = Value::Num(x);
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
