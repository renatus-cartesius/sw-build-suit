//! Scenario tests: drive a vehicle in the simulator and check its signals.
//!
//! A test is a TOML file (`tests/*.toml` in a project):
//!
//! ```toml
//! name = "engine starts"
//! vehicle = "Jeep"            # optional when the project builds one vehicle
//!
//! [[step]]
//! press = ["driver.hotkey_3"] # on for `press_time` seconds (default 0.25), then off
//! set = { "driver.axis_2" = 1 }
//! run = 3.0                   # seconds
//! expect = ["engine_1.rps > 3", "engine_1.rps < 10"]      # at the end of the step
//! always = ["vehicle.speed < 1"]                          # on every tick of the step
//!
//! [[object]]                  # loose boxes placed before the first step
//! name = "container"
//! at = [0, 1.4, 9]            # centre, game metres (x right, y up, z forward)
//! size = [2.75, 2.75, 7.25]   # full extents, metres
//! mass = 1392
//! ```
//!
//! Signals are the simulator's: `part.node` outputs (part names come from `custom_name`, the
//! chip's name, or `<part id>_<n>`), `engine_N.rps/torque/firing`, `<wheel>.rps/load/contact`,
//! `vehicle.x/y/z/speed/forward_speed/kmh/tilt`, and `<object>.x/y/z/speed/tilt` for placed objects
//! (`tilt` in degrees from level). A condition is `signal op value` with op one of
//! `> < >= <= == !=`, and value a number or another signal; `abs(signal)` is allowed on the left.

use crate::{SimConfig, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use swb_catalog::Catalog;
use swb_vehicle::Vehicle;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Test {
    pub name: Option<String>,
    pub vehicle: Option<String>,
    #[serde(default)]
    pub description: String,
    /// Seconds a `press` holds the control on.
    #[serde(default = "default_press")]
    pub press_time: f64,
    #[serde(default)]
    pub step: Vec<Step>,
    #[serde(default)]
    pub object: Vec<ObjectSpec>,
    /// Simulation parameters for this test, by `Params` field name (`wind_speed = 8`).
    #[serde(default)]
    pub sim: BTreeMap<String, f32>,
}

/// A loose box placed in the world before the test starts.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectSpec {
    pub name: String,
    /// Centre, game coordinates in metres.
    pub at: [f32; 3],
    /// Full extents in metres (x, y, z).
    pub size: [f32; 3],
    pub mass: f32,
}

/// The vehicle's signals plus `<object>.x/y/z/speed/tilt` for named objects.
fn signals(w: &World, objects: &[(String, usize)]) -> BTreeMap<String, f32> {
    let mut s = w.vehicles[0].signals();
    for (name, i) in objects {
        let p = w.object_position(*i);
        let st = w.phys.state(w.objects[*i].body);
        let v = crate::Vector::from(st.linvel);
        let up = crate::Quat::from_array(st.rot) * crate::Vector::Y;
        s.insert(format!("{name}.x"), p[0]);
        s.insert(format!("{name}.y"), p[1]);
        s.insert(format!("{name}.z"), p[2]);
        s.insert(format!("{name}.speed"), v.length());
        s.insert(format!("{name}.tilt"), up.y.clamp(-1.0, 1.0).acos().to_degrees());
    }
    s
}

fn default_press() -> f64 {
    0.25
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub set: BTreeMap<String, f32>,
    #[serde(default)]
    pub press: Vec<String>,
    #[serde(default)]
    pub run: f64,
    #[serde(default)]
    pub expect: Vec<String>,
    #[serde(default)]
    pub always: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Failure {
    pub step: usize,
    pub time: f64,
    pub condition: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TestReport {
    pub file: String,
    pub name: String,
    pub vehicle: String,
    pub ok: bool,
    pub failures: Vec<Failure>,
    /// Condition results checked at step ends: (step, condition, value seen, ok).
    pub checks: Vec<(usize, String, f32, bool)>,
    pub seconds: f64,
    /// Signals named in the conditions, sampled every 0.1 s, for plots.
    pub trace: BTreeMap<String, Vec<(f64, f32)>>,
}

pub fn parse(text: &str) -> Result<Test, String> {
    toml::from_str(text).map_err(|e| e.to_string())
}

#[derive(Debug, Clone)]
enum Operand {
    Num(f32),
    Sig(String, bool),
}

#[derive(Debug, Clone)]
struct Cond {
    text: String,
    left: Operand,
    op: String,
    right: Operand,
}

fn operand(s: &str) -> Operand {
    let s = s.trim();
    if let Ok(x) = s.parse::<f32>() {
        return Operand::Num(x);
    }
    if let Some(inner) = s.strip_prefix("abs(").and_then(|x| x.strip_suffix(')')) {
        return Operand::Sig(inner.trim().to_string(), true);
    }
    Operand::Sig(s.to_string(), false)
}

fn cond(text: &str) -> Result<Cond, String> {
    for op in [">=", "<=", "==", "!=", ">", "<"] {
        if let Some(i) = text.find(op) {
            let (l, r) = (&text[..i], &text[i + op.len()..]);
            return Ok(Cond { text: text.to_string(), left: operand(l), op: op.into(), right: operand(r) });
        }
    }
    Err(format!("`{text}`: expected `signal op value` (op: > < >= <= == !=)"))
}

fn eval(o: &Operand, sig: &BTreeMap<String, f32>) -> Result<f32, String> {
    match o {
        Operand::Num(x) => Ok(*x),
        Operand::Sig(n, abs) => sig.get(n).map(|x| if *abs { x.abs() } else { *x }).ok_or_else(|| {
            let near: Vec<&String> = sig.keys().filter(|k| k.split('.').next() == n.split('.').next()).take(8).collect();
            if near.is_empty() { format!("no signal `{n}`") } else { format!("no signal `{n}` (this part has: {})", near.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) }
        }),
    }
}

fn check(c: &Cond, sig: &BTreeMap<String, f32>) -> Result<(bool, f32), String> {
    let (a, b) = (eval(&c.left, sig)?, eval(&c.right, sig)?);
    let ok = match c.op.as_str() {
        ">" => a > b,
        "<" => a < b,
        ">=" => a >= b,
        "<=" => a <= b,
        "==" => (a - b).abs() < 1e-4,
        _ => (a - b).abs() >= 1e-4,
    };
    Ok((ok, a))
}

/// Ticks between trace samples: 6 (0.1 s) by default; `swb test --csv` sets 1 to keep every tick.
pub static TRACE_EVERY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(6);

/// A simulation a scenario can drive: the Bullet world here, or another engine (the game).
pub trait Engine {
    /// Ticks run so far (1/60 s each).
    fn ticks(&self) -> u64;
    /// Runs one tick.
    fn step(&mut self) -> Result<(), String>;
    /// Sets a control (axis, hotkey, button, lever, keypad) by name; false if there is none.
    fn set_control(&mut self, name: &str, value: f32) -> bool;
    fn controls(&self) -> Vec<String>;
    /// Every signal after the last tick.
    fn signals(&mut self) -> BTreeMap<String, f32>;
    /// Lua script errors seen so far.
    fn script_errors(&self) -> Vec<String>;
    fn time(&self) -> f64 {
        self.ticks() as f64 * crate::DT as f64
    }
}

/// The Bullet world with the test's vehicle and objects.
struct SimEngine {
    w: World,
    objects: Vec<(String, usize)>,
}

impl Engine for SimEngine {
    fn ticks(&self) -> u64 {
        self.w.tick
    }
    fn step(&mut self) -> Result<(), String> {
        self.w.step();
        Ok(())
    }
    fn set_control(&mut self, name: &str, value: f32) -> bool {
        self.w.vehicles[0].set_control(name, value)
    }
    fn controls(&self) -> Vec<String> {
        self.w.vehicles[0].control_list().into_iter().map(|c| c.name).collect()
    }
    fn signals(&mut self) -> BTreeMap<String, f32> {
        signals(&self.w, &self.objects)
    }
    fn script_errors(&self) -> Vec<String> {
        self.w.vehicles[0].script_errors.clone()
    }
}

fn new_report(file: &str, t: &Test, vehicle_name: &str) -> TestReport {
    TestReport {
        file: file.to_string(),
        name: t.name.clone().unwrap_or_else(|| file.to_string()),
        vehicle: vehicle_name.to_string(),
        ok: true,
        failures: vec![],
        checks: vec![],
        seconds: 0.0,
        trace: BTreeMap::new(),
    }
}

fn fail(rep: &mut TestReport, step: usize, time: f64, condition: &str, message: String) {
    rep.ok = false;
    rep.failures.push(Failure { step, time, condition: condition.to_string(), message });
}

/// A report for a test that could not start.
pub fn failed(file: &str, t: &Test, vehicle_name: &str, message: String) -> TestReport {
    let mut rep = new_report(file, t, vehicle_name);
    fail(&mut rep, 0, 0.0, "", message);
    rep
}

/// Runs one test on a vehicle in the simulator.
pub fn run(file: &str, t: &Test, vehicle_name: &str, v: &Vehicle, cat: &Catalog, cfg: SimConfig) -> TestReport {
    let mut cfg = cfg;
    if let Err(e) = cfg.params.set_numbers(&t.sim) {
        return failed(file, t, vehicle_name, format!("sim: {e}"));
    }
    let mut w = World::new(cfg);
    if let Err(e) = w.spawn(v, cat, vehicle_name) {
        return failed(file, t, vehicle_name, format!("cannot simulate: {e}"));
    }
    let objects: Vec<(String, usize)> = t
        .object
        .iter()
        .map(|o| (o.name.clone(), w.drop_box(o.at, [o.size[0] / 2.0, o.size[1] / 2.0, o.size[2] / 2.0], o.mass, [0.0; 3])))
        .collect();
    run_on(&mut SimEngine { w, objects }, file, t, vehicle_name)
}

/// Runs one test's steps and conditions on an engine whose vehicle (and objects) are in place.
pub fn run_on(e: &mut dyn Engine, file: &str, t: &Test, vehicle_name: &str) -> TestReport {
    let mut rep = new_report(file, t, vehicle_name);
    let total: f64 = t.step.iter().map(|s| s.run.max(0.0)).sum();
    if total / crate::DT as f64 > crate::MAX_TICKS as f64 {
        fail(&mut rep, 0, 0.0, "", format!("the steps run {total:.0} s; a test may run at most {} s", crate::MAX_TICKS / 60));
        return rep;
    }
    // Parse every condition up front.
    let mut steps = vec![];
    for (si, s) in t.step.iter().enumerate() {
        let parse_all = |list: &[String]| list.iter().map(|c| cond(c)).collect::<Result<Vec<_>, _>>();
        match (parse_all(&s.expect), parse_all(&s.always)) {
            (Ok(e), Ok(a)) => steps.push((e, a)),
            (Err(e), _) | (_, Err(e)) => {
                fail(&mut rep, si + 1, 0.0, "", e);
                return rep;
            }
        }
    }
    let traced: Vec<String> = steps
        .iter()
        .flat_map(|(e, a)| e.iter().chain(a))
        .flat_map(|c| [&c.left, &c.right])
        .filter_map(|o| if let Operand::Sig(n, _) = o { Some(n.clone()) } else { None })
        .collect();
    let t0 = e.ticks();
    let time = |e: &dyn Engine| (e.ticks() - t0) as f64 * crate::DT as f64;
    let controls = e.controls();
    for (si, s) in t.step.iter().enumerate() {
        let sn = si + 1;
        for (k, x) in s.set.iter().map(|(k, x)| (k, *x)).chain(s.press.iter().map(|k| (k, 1.0))) {
            if !e.set_control(k, x) {
                let now = time(e);
                fail(&mut rep, sn, now, k, format!("no control `{k}`; controls: {}", controls.join(", ")));
                return rep;
            }
        }
        let ticks = (s.run / crate::DT as f64).round() as u64;
        let release = if s.press.is_empty() { u64::MAX } else { (t.press_time / crate::DT as f64).round().max(1.0) as u64 };
        let mut always_failed = vec![false; steps[si].1.len()];
        for k in 0..ticks.max(if s.press.is_empty() { 0 } else { release }) {
            if k == release {
                for p in &s.press {
                    e.set_control(p, 0.0);
                }
            }
            if let Err(msg) = e.step() {
                let now = time(e);
                fail(&mut rep, sn, now, "", msg);
                rep.seconds = now;
                return rep;
            }
            let now = time(e);
            let sample = (e.ticks() - t0) % TRACE_EVERY.load(std::sync::atomic::Ordering::Relaxed).max(1) == 0;
            if sample || !steps[si].1.is_empty() {
                let sig = e.signals();
                if sample {
                    for n in &traced {
                        if let Some(x) = sig.get(n) {
                            rep.trace.entry(n.clone()).or_default().push((now, *x));
                        }
                    }
                }
                for (ci, c) in steps[si].1.iter().enumerate() {
                    if always_failed[ci] {
                        continue;
                    }
                    match check(c, &sig) {
                        Ok((true, _)) => {}
                        Ok((false, a)) => {
                            always_failed[ci] = true;
                            fail(&mut rep, sn, now, &c.text, format!("broken at t = {now:.2} s: value {a}"));
                        }
                        Err(msg) => {
                            always_failed[ci] = true;
                            fail(&mut rep, sn, now, &c.text, msg);
                        }
                    }
                }
            }
        }
        let now = time(e);
        let sig = e.signals();
        for c in &steps[si].0 {
            match check(c, &sig) {
                Ok((ok, a)) => {
                    rep.checks.push((sn, c.text.clone(), a, ok));
                    if !ok {
                        fail(&mut rep, sn, now, &c.text, format!("value {a} at t = {now:.2} s"));
                    }
                }
                Err(msg) => fail(&mut rep, sn, now, &c.text, msg),
            }
        }
        for err in e.script_errors() {
            if !rep.failures.iter().any(|f| f.message == err) {
                fail(&mut rep, sn, now, "script", err);
            }
        }
    }
    rep.seconds = time(e);
    rep
}
