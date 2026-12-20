//! Scenario tests on the game's own simulation.
//!
//! The vehicle file is spawned with `server.spawnVehicleSavefile` at a test site; each tick is
//! one `tick` command: Lua inside the harness addon applies the controls and reads the vehicle
//! transform, and the agent returns the values of the logic slots the test's signals map to.
//!
//! Signals: `part.node` for on/off and number nodes (outputs, and inputs), mapped to the game's
//! logic slots: a component registers its slots per kind (input/output × on/off/number/...) in
//! definition order, so the k-th number output of a part's definition is its k-th number output
//! slot. `vehicle.x/y/z/speed/forward_speed/kmh/tilt` come from the vehicle transform, in a frame
//! whose origin makes the settled vehicle start where the simulator spawns it. `engine_N.rps` is
//! the engine's crankshaft RPS output. Other signals the simulator computes from its own models
//! (torque, wheels, propellers, objects, clearance) are not available.
//!
//! Controls: seat axes and hotkeys (`server.setVehicleSeat`, sent every tick as held keys), push
//! and toggle buttons (`server.pressVehicleButton`) and keypads (`server.setVehicleKeypad`).

use crate::Agent;
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use swb_catalog::NodeType;
use swb_sim::scenario::Engine;
use swb_sim::vehicle::PartLayout;

/// Where tests run: a point on flat ground (game metres) the vehicle is spawned above.
#[derive(Debug, Clone, Copy)]
pub enum Site {
    /// The game's start tile (`server.getStartTile()`).
    StartTile,
    At([f64; 3]),
}

enum Control {
    /// Seat index, axis (0-3) or hotkey (4-9).
    Seat(usize, usize),
    Push([i32; 3]),
    Toggle([i32; 3]),
    Keypad([i32; 3]),
}

struct Seat {
    vp: [i32; 3],
    /// Axes 1-4 and hotkeys 1-6.
    state: [f32; 10],
    used: bool,
}

pub struct GameEngine<'a> {
    agent: &'a mut Agent,
    vid: u32,
    ticks: u64,
    controls: BTreeMap<String, Control>,
    seats: Vec<Seat>,
    held: BTreeMap<[i32; 3], bool>,
    /// One-shot Lua for the next tick (toggles, keypads).
    once: String,
    watched: Vec<String>,
    /// Game position of the simulator's origin, so `vehicle.*` read as in the simulator.
    frame: [f64; 3],
    prev: Option<[f64; 3]>,
    signals: BTreeMap<String, f32>,
}

fn lua_err(r: Result<String>) -> Result<String> {
    let s = r?;
    s.strip_prefix("ok ").map(str::to_string).context(format!("unexpected reply: {s}"))
}

impl<'a> GameEngine<'a> {
    /// Spawns `vehicle_file` (a name in the server's data/vehicles, without `.xml`) at the site,
    /// waits until it simulates and has settled, and maps the layout's controls and signals.
    /// `spawn` is the simulator's spawn point of the vehicle origin.
    /// `aliases`: (signal, `part.node`) pairs that also name a mapped signal.
    pub fn spawn(
        agent: &'a mut Agent,
        vehicle_file: &str,
        layout: &[PartLayout],
        aliases: &[(String, String)],
        spawn: [f32; 3],
        site: Site,
    ) -> Result<Self> {
        agent.command("mode lockstep")?;
        let s = match site {
            Site::At(p) => p,
            Site::StartTile => {
                let r = lua_err(agent.command("lua local t=server.getStartTile() return t.x..' '..t.y..' '..t.z"))?;
                let v: Vec<f64> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                anyhow::ensure!(v.len() == 3, "start tile: {r}");
                [v[0], v[1], v[2]]
            }
        };
        agent.command(&format!("focus {} {} {}", s[0], s[1], s[2]))?;
        // Let the tiles around the site load before anything is placed on them.
        agent.step(120)?;
        let at = [s[0] + spawn[0] as f64, s[1] + spawn[1] as f64, s[2] + spawn[2] as f64];
        let r = lua_err(agent.command(&format!(
            "lua local v,ok=server.spawnVehicleSavefile(matrix.translation({},{},{}), {:?}) if not ok then return 'failed' end return v",
            at[0], at[1], at[2], vehicle_file
        )))?;
        let vid: u32 = r.trim().parse().map_err(|_| anyhow::anyhow!("spawning {vehicle_file}: {r}"))?;
        // Loading is asynchronous; then let it come to rest.
        let mut active = false;
        for _ in 0..1200 {
            agent.step(10)?;
            if lua_err(agent.command(&format!("lua return tostring(server.getVehicleSimulating({vid}))")))? == "true" {
                active = true;
                break;
            }
        }
        if !active {
            bail!("the vehicle did not start simulating (is the site's tile loaded?)");
        }
        let pos = |agent: &mut Agent| -> Result<[f64; 3]> {
            let r = lua_err(agent.command(&format!("lua local m=server.getVehiclePos({vid}) return m[13]..' '..m[14]..' '..m[15]")))?;
            let v: Vec<f64> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            anyhow::ensure!(v.len() == 3, "vehicle position: {r}");
            Ok([v[0], v[1], v[2]])
        };
        let mut last = pos(agent)?;
        let mut still = 0;
        for _ in 0..120 {
            agent.step(5)?;
            let p = pos(agent)?;
            let d = ((p[0] - last[0]).powi(2) + (p[1] - last[1]).powi(2) + (p[2] - last[2]).powi(2)).sqrt();
            last = p;
            still = if d < 0.002 { still + 1 } else { 0 };
            if still >= 6 {
                break;
            }
        }
        let frame = [last[0] - spawn[0] as f64, last[1] - spawn[1] as f64, last[2] - spawn[2] as f64];

        // Map signals and controls onto the game's components.
        let comps = agent.command(&format!("comps {vid}"))?;
        let mut slots: BTreeMap<[i32; 3], Vec<(String, u64)>> = BTreeMap::new();
        let mut classes: BTreeMap<[i32; 3], (String, u64)> = BTreeMap::new();
        for rec in comps.split(';').skip(1) {
            let mut it = rec.split_whitespace();
            let (Some(x), Some(y), Some(z)) = (it.next(), it.next(), it.next()) else { continue };
            let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse()) else { continue };
            if let Some((class, a)) = it.next().and_then(|c| c.split_once('@')) {
                if let Ok(a) = u64::from_str_radix(a, 16) {
                    classes.insert([x, y, z], (class.to_string(), a));
                }
            }
            let list = it
                .filter_map(|s| s.split_once('@'))
                .filter_map(|(k, a)| u64::from_str_radix(a, 16).ok().map(|a| (k.to_string(), a)))
                .collect();
            slots.insert([x, y, z], list);
        }
        let mut watch = vec![];
        let mut watched = vec![];
        let mut controls = BTreeMap::new();
        let mut seats = vec![];
        for p in layout {
            if let Some(list) = slots.get(&p.vp) {
                let mut taken: BTreeMap<String, usize> = BTreeMap::new();
                for (key, ty, input) in &p.nodes {
                    let t = match ty {
                        NodeType::Bool => 'b',
                        NodeType::Number => 'f',
                        NodeType::Composite => 'c',
                        NodeType::Video => 'v',
                        NodeType::Audio => 'a',
                        _ => continue,
                    };
                    let kind = format!("{}{}", if *input { 'i' } else { 'o' }, t);
                    let k = taken.entry(kind.clone()).or_default();
                    let slot = list.iter().filter(|(sk, _)| *sk == kind).nth(*k).map(|(_, a)| *a);
                    *k += 1;
                    if let (Some(a), 'b' | 'f') = (slot, t) {
                        watch.push(format!("{a:x}:{t}"));
                        watched.push(format!("{}.{}", p.name, key));
                    }
                }
            }
            // Propeller state from the force emitter itself (see re/README.md): the shaft speed after
            // this tick's blade drag, the network's speed it started from, and the axial inflow.
            // `watch` reads 0x18 past the address it is given.
            if let Some((class, a)) = classes.get(&p.vp) {
                if class == "force_emitter" {
                    for (off, key) in [(0x150u64, "rps"), (0x1e8, "net_rps"), (0x26c, "inflow")] {
                        watch.push(format!("{:x}:f", a + off - 0x18));
                        watched.push(format!("{}.{key}", p.name));
                    }
                }
            }
            match p.kind {
                "seat" => {
                    for k in 0..4 {
                        controls.insert(format!("{}.axis_{}", p.name, k + 1), Control::Seat(seats.len(), k));
                    }
                    for k in 0..6 {
                        controls.insert(format!("{}.hotkey_{}", p.name, k + 1), Control::Seat(seats.len(), 4 + k));
                    }
                    seats.push(Seat { vp: p.vp, state: [0.0; 10], used: false });
                }
                "button" => {
                    controls.insert(p.name.clone(), Control::Push(p.vp));
                }
                "toggle" => {
                    controls.insert(p.name.clone(), Control::Toggle(p.vp));
                }
                "keypad" => {
                    controls.insert(p.name.clone(), Control::Keypad(p.vp));
                }
                _ => {}
            }
        }
        for (alias, target) in aliases {
            if let Some(i) = watched.iter().position(|w| w == target) {
                watch.push(watch[i].clone());
                watched.push(alias.clone());
            }
        }
        agent.command(&format!("watch {}", watch.join(" ")))?;
        let mut e = Self {
            agent,
            vid,
            ticks: 0,
            controls,
            seats,
            held: BTreeMap::new(),
            once: String::new(),
            watched,
            frame,
            prev: None,
            signals: BTreeMap::new(),
        };
        // A first sample, so signals exist before the first step.
        e.tick()?;
        e.ticks = 0;
        Ok(e)
    }

    /// Removes the vehicle.
    pub fn despawn(self) -> Result<()> {
        lua_err(self.agent.command(&format!("lua server.despawnVehicle({}, true) return 1", self.vid)))?;
        self.agent.command("watch")?;
        self.agent.step(2)?;
        Ok(())
    }

    fn tick(&mut self) -> Result<()> {
        let vid = self.vid;
        let mut code = String::new();
        for s in self.seats.iter().filter(|s| s.used) {
            let [x, y, z] = s.vp;
            let a = &s.state;
            let b = |i: usize| if a[i] > 0.5 { "true" } else { "false" };
            // setVehicleSeat(id, x, y, z, axis_w (2), axis_d (1), axis_up (4), axis_right (3), hotkeys 1-6, trigger)
            code += &format!(
                "server.setVehicleSeat({vid},{x},{y},{z},{},{},{},{},{},{},{},{},{},{},false) ",
                a[1], a[0], a[3], a[2], b(4), b(5), b(6), b(7), b(8), b(9)
            );
        }
        for ([x, y, z], on) in &self.held {
            if *on {
                code += &format!("server.pressVehicleButton({vid},{x},{y},{z}) ");
            }
        }
        code += &std::mem::take(&mut self.once);
        code += &format!("local m=server.getVehiclePos({vid}) return m[13]..' '..m[14]..' '..m[15]..' '..m[6]..' '..m[9]..' '..m[10]..' '..m[11]..' '..m[2]");
        let r = self.agent.command(&format!("tick {code}"))?;
        let r = r.strip_prefix("ok ").with_context(|| format!("tick: {r}"))?;
        let (pose, values) = r.split_once(" |").with_context(|| format!("tick reply: {r}"))?;
        let p: Vec<f64> = pose.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        anyhow::ensure!(p.len() == 8, "vehicle transform: {pose}");
        let mut sig = BTreeMap::new();
        for (name, v) in self.watched.iter().zip(values.split_whitespace()) {
            if let Ok(v) = v.parse::<f32>() {
                sig.insert(name.clone(), v);
            }
        }
        let pos = [p[0] - self.frame[0], p[1] - self.frame[1], p[2] - self.frame[2]];
        let vel = match self.prev {
            Some(q) => [(pos[0] - q[0]) * 60.0, (pos[1] - q[1]) * 60.0, (pos[2] - q[2]) * 60.0],
            None => [0.0; 3],
        };
        self.prev = Some(pos);
        let fwd = vel[0] * p[4] + vel[1] * p[5] + vel[2] * p[6];
        for (k, x) in ["x", "y", "z"].iter().zip(pos) {
            sig.insert(format!("vehicle.{k}"), x as f32);
        }
        sig.insert("vehicle.speed".into(), (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt() as f32);
        sig.insert("vehicle.forward_speed".into(), fwd as f32);
        sig.insert("vehicle.kmh".into(), (fwd * 3.6) as f32);
        sig.insert("vehicle.tilt".into(), p[3].clamp(-1.0, 1.0).acos().to_degrees() as f32);
        // Nose up and right side up, in degrees: the elevation of the forward (+z) and right (+x)
        // axes above the horizon.
        sig.insert("vehicle.pitch".into(), p[5].clamp(-1.0, 1.0).asin().to_degrees() as f32);
        sig.insert("vehicle.roll".into(), p[7].clamp(-1.0, 1.0).asin().to_degrees() as f32);
        self.signals = sig;
        self.ticks += 1;
        Ok(())
    }
}

impl Engine for GameEngine<'_> {
    fn ticks(&self) -> u64 {
        self.ticks
    }
    fn step(&mut self) -> Result<(), String> {
        self.tick().map_err(|e| format!("game: {e:#}"))
    }
    fn set_control(&mut self, name: &str, value: f32) -> bool {
        let vid = self.vid;
        match self.controls.get(name) {
            Some(Control::Seat(i, k)) => {
                self.seats[*i].state[*k] = value;
                self.seats[*i].used = true;
            }
            Some(Control::Push(vp)) => {
                self.held.insert(*vp, value > 0.5);
            }
            Some(Control::Toggle([x, y, z])) => {
                let want = value > 0.5;
                self.once += &format!(
                    "local b=server.getVehicleButton({vid},{x},{y},{z}) if b and b.on ~= {want} then server.pressVehicleButton({vid},{x},{y},{z}) end "
                );
            }
            Some(Control::Keypad([x, y, z])) => {
                self.once += &format!("server.setVehicleKeypad({vid},{x},{y},{z},{value}) ");
            }
            None => return false,
        }
        true
    }
    fn controls(&self) -> Vec<String> {
        self.controls.keys().cloned().collect()
    }
    fn signals(&mut self) -> BTreeMap<String, f32> {
        self.signals.clone()
    }
    fn script_errors(&self) -> Vec<String> {
        vec![]
    }
}
