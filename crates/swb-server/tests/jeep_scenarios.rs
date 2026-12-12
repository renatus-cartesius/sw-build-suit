//! The jeep example's scenario tests (examples/jeep/tests/*.toml) pass in the simulator.
use std::path::Path;
use swb_catalog::Catalog;

#[test]
fn jeep_scenarios_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(cat) = Catalog::load(root.join("catalog/catalog.json")) else {
        eprintln!("no catalog; skipped");
        return;
    };
    let dir = root.join("examples/jeep");
    let out = swbl::compile_file(&dir.join("src/jeep.swbl"), &cat).expect("jeep compiles");
    assert!(out.warnings.is_empty(), "warnings: {:?}", out.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    // The filler port, the fuel tank and the engine's fuel manifold share one pipe network.
    let v = &out.vehicles[0].1;
    let nets = swbl::pipes::networks(v, &cat);
    let fuel_nets: Vec<Vec<String>> = nets
        .groups()
        .into_iter()
        .map(|(_, ends)| ends.iter().map(|&i| v.component(nets.ends[i].comp).part.clone()).collect())
        .collect();
    assert!(
        fuel_nets.iter().any(|g: &Vec<String>| ["water_inlet", "fluid_tank_medium", "modular_engine_intake_manifold"].iter().all(|p| g.iter().any(|x| x == p))),
        "fuel port not connected to the tank and engine"
    );
    let mut tests = vec![];
    for e in std::fs::read_dir(dir.join("tests")).unwrap() {
        let p = e.unwrap().path();
        tests.push((format!("tests/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap()));
    }
    assert!(tests.len() >= 9);
    let manifest = std::fs::read_to_string(dir.join("swb.toml")).unwrap();
    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&cat), ..Default::default() };
    (cfg.ground, cfg.water) = swb_server::projects::manifest_sim(&manifest);
    let sum = swb_server::testing::run(&tests, &out.vehicles, &cat, &cfg, None);
    for t in &sum.tests {
        for f in &t.failures {
            eprintln!("{}: step {}: {} {}", t.name, f.step, f.condition, f.message);
        }
    }
    assert!(sum.ok, "{} of {} jeep tests failed", sum.failed, sum.tests.len());
}
