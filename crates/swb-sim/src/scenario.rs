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

/// Runs one test on a vehicle.
pub fn run(file: &str, t: &Test, vehicle_name: &str, v: &Vehicle, cat: &Catalog, cfg: SimConfig) -> TestReport {
    let mut rep = TestReport {
        file: file.to_string(),
        name: t.name.clone().unwrap_or_else(|| file.to_string()),
        vehicle: vehicle_name.to_string(),
        ok: true,
        failures: vec![],
        checks: vec![],
        seconds: 0.0,
        trace: BTreeMap::new(),
    };
    let fail = |rep: &mut TestReport, step: usize, time: f64, condition: &str, message: String| {
        rep.ok = false;
        rep.failures.push(Failure { step, time, condition: condition.to_string(), message });
    };
    let total: f64 = t.step.iter().map(|s| s.run.max(0.0)).sum();
    if total / crate::DT as f64 > crate::MAX_TICKS as f64 {
        fail(&mut rep, 0, 0.0, "", format!("the steps run {total:.0} s; a test may run at most {} s", crate::MAX_TICKS / 60));
        return rep;
    }
    let mut cfg = cfg;
    if let Err(e) = cfg.params.set_numbers(&t.sim) {
        fail(&mut rep, 0, 0.0, "", format!("sim: {e}"));
        return rep;
    }
    let mut w = World::new(cfg);
    if let Err(e) = w.spawn(v, cat, vehicle_name) {
        fail(&mut rep, 0, 0.0, "", format!("cannot simulate: {e}"));
        return rep;
    }
    let objects: Vec<(String, usize)> = t
        .object
        .iter()
        .map(|o| (o.name.clone(), w.drop_box(o.at, [o.size[0] / 2.0, o.size[1] / 2.0, o.size[2] / 2.0], o.mass, [0.0; 3])))
        .collect();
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
    let sample = |w: &World, rep: &mut TestReport| {
        if w.tick % 6 == 0 {
            let s = signals(w, &objects);
            for n in &traced {
                if let Some(x) = s.get(n) {
                    rep.trace.entry(n.clone()).or_default().push((w.time(), *x));
                }
            }
        }
    };
    let controls: Vec<String> = w.vehicles[0].control_list().into_iter().map(|c| c.name).collect();
    for (si, s) in t.step.iter().enumerate() {
        let sn = si + 1;
        for (k, x) in s.set.iter().map(|(k, x)| (k, *x)).chain(s.press.iter().map(|k| (k, 1.0))) {
            if !w.vehicles[0].set_control(k, x) {
                fail(&mut rep, sn, w.time(), k, format!("no control `{k}`; controls: {}", controls.join(", ")));
                return rep;
            }
        }
        let ticks = (s.run / crate::DT as f64).round() as u64;
        let release = if s.press.is_empty() { u64::MAX } else { (t.press_time / crate::DT as f64).round().max(1.0) as u64 };
        let mut always_failed = vec![false; steps[si].1.len()];
        for k in 0..ticks.max(if s.press.is_empty() { 0 } else { release }) {
            if k == release {
                for p in &s.press {
                    w.vehicles[0].set_control(p, 0.0);
                }
            }
            w.step();
            sample(&w, &mut rep);
            if !steps[si].1.is_empty() {
                let sig = signals(&w, &objects);
                for (ci, c) in steps[si].1.iter().enumerate() {
                    if always_failed[ci] {
                        continue;
                    }
                    match check(c, &sig) {
                        Ok((true, _)) => {}
                        Ok((false, a)) => {
                            always_failed[ci] = true;
                            fail(&mut rep, sn, w.time(), &c.text, format!("broken at t = {:.2} s: value {a}", w.time()));
                        }
                        Err(e) => {
                            always_failed[ci] = true;
                            fail(&mut rep, sn, w.time(), &c.text, e);
                        }
                    }
                }
            }
        }
        let sig = signals(&w, &objects);
        for c in &steps[si].0 {
            match check(c, &sig) {
                Ok((ok, a)) => {
                    rep.checks.push((sn, c.text.clone(), a, ok));
                    if !ok {
                        fail(&mut rep, sn, w.time(), &c.text, format!("value {a} at t = {:.2} s", w.time()));
                    }
                }
                Err(e) => fail(&mut rep, sn, w.time(), &c.text, e),
            }
        }
        for e in &w.vehicles[0].script_errors {
            let e = e.clone();
            if !rep.failures.iter().any(|f| f.message == e) {
                fail(&mut rep, sn, w.time(), "script", e);
            }
        }
    }
    rep.seconds = w.time();
    rep
}
