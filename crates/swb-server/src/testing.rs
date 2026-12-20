//! Runs a project's scenario tests (`tests/*.toml`, see `swb_sim::scenario`) on built vehicles.
//! Used by the server (`POST /api/projects/{p}/test`) and by `swb test` locally.

use serde::Serialize;
use swb_catalog::Catalog;
use swb_sim::SimConfig;
use swb_sim::scenario::{self, Failure, TestReport};
use swb_vehicle::Vehicle;

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub ok: bool,
    pub passed: usize,
    pub failed: usize,
    pub tests: Vec<TestReport>,
}

/// A test report as read back from JSON (the CLI's view of the server's answer).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TestView {
    pub file: String,
    pub name: String,
    pub ok: bool,
    pub seconds: f64,
    #[serde(default)]
    pub checks: Vec<(usize, String, f32, bool)>,
    #[serde(default)]
    pub failures: Vec<FailureView>,
    #[serde(default)]
    pub trace: std::collections::BTreeMap<String, Vec<(f64, f32)>>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct FailureView {
    pub step: usize,
    pub condition: String,
    pub message: String,
}

pub fn is_test(path: &str) -> bool {
    path.starts_with("tests/") && path.ends_with(".toml")
}

fn failed(file: &str, msg: String) -> TestReport {
    TestReport {
        file: file.into(),
        name: file.into(),
        vehicle: String::new(),
        ok: false,
        failures: vec![Failure { step: 0, time: 0.0, condition: String::new(), message: msg }],
        checks: vec![],
        seconds: 0.0,
        trace: Default::default(),
    }
}

type Job<'v> = (String, scenario::Test, &'v (String, Vehicle));

/// Parses the tests, applies the filter and finds each test's vehicle; tests that cannot run
/// come back as failed reports.
fn jobs<'v>(tests: &[(String, String)], vehicles: &'v [(String, Vehicle)], filter: Option<&str>) -> (Vec<Job<'v>>, Vec<TestReport>) {
    let mut jobs = vec![];
    let mut reports = vec![];
    for (path, text) in tests {
        let t = match scenario::parse(text) {
            Ok(t) => t,
            Err(e) => {
                reports.push(failed(path, e));
                continue;
            }
        };
        if let Some(f) = filter {
            if !path.contains(f) && !t.name.as_deref().unwrap_or("").contains(f) {
                continue;
            }
        }
        let v = match &t.vehicle {
            Some(want) => vehicles.iter().find(|(n, _)| n == want || crate::build::safe_name(n) == crate::build::safe_name(want)),
            None if vehicles.len() == 1 => vehicles.first(),
            None => None,
        };
        match v {
            Some(v) => jobs.push((path.clone(), t, v)),
            None => {
                let names: Vec<&str> = vehicles.iter().map(|(n, _)| n.as_str()).collect();
                let msg = match &t.vehicle {
                    Some(w) => format!("no vehicle `{w}` in the build (vehicles: {})", names.join(", ")),
                    None => format!("say which vehicle to test: `vehicle = \"...\"` (vehicles: {})", names.join(", ")),
                };
                reports.push(failed(path, msg));
            }
        }
    }
    (jobs, reports)
}

fn summary(mut reports: Vec<TestReport>) -> Summary {
    reports.sort_by(|a, b| a.file.cmp(&b.file));
    let passed = reports.iter().filter(|r| r.ok).count();
    Summary { ok: passed == reports.len(), passed, failed: reports.len() - passed, tests: reports }
}

/// `tests`: (path, text); `vehicles`: (name, vehicle). `filter` keeps tests whose path or name
/// contains it. Tests run in parallel, each in its own world.
pub fn run(tests: &[(String, String)], vehicles: &[(String, Vehicle)], cat: &Catalog, cfg: &SimConfig, filter: Option<&str>) -> Summary {
    let (jobs, mut reports) = jobs(tests, vehicles, filter);
    let done: Vec<TestReport> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs.iter().map(|(path, t, (name, v))| s.spawn(move || scenario::run(path, t, name, v, cat, cfg.clone()))).collect();
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| failed("?", "the simulation crashed".into()))).collect()
    });
    reports.extend(done);
    summary(reports)
}

/// Like [`run`], but one test after another through `runner` (path, test, vehicle name, vehicle):
/// for engines that are a single shared process, such as the game.
pub fn run_each(
    tests: &[(String, String)],
    vehicles: &[(String, Vehicle)],
    filter: Option<&str>,
    runner: &mut dyn FnMut(&str, &scenario::Test, &str, &Vehicle) -> TestReport,
) -> Summary {
    let (jobs, mut reports) = jobs(tests, vehicles, filter);
    for (path, t, (name, v)) in &jobs {
        reports.push(runner(path, t, name, v));
    }
    summary(reports)
}
