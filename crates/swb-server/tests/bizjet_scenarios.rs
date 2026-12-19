//! The bizjet example's scenario tests (examples/bizjet/tests/*.toml) pass in the simulator:
//! the simplified aerodynamics (wings, control surfaces), the jet engine model and the
//! fly-by-wire flight chip. Experimental: see examples/bizjet/README.md.
use std::path::Path;
use swb_catalog::Catalog;

#[test]
fn bizjet_scenarios_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(cat) = Catalog::load(root.join("catalog/catalog.json")) else {
        eprintln!("no catalog; skipped");
        return;
    };
    let dir = root.join("examples/bizjet");
    let out = swbl::compile_file(&dir.join("src/bizjet.swbl"), &cat).expect("bizjet compiles");
    // The only warnings are the game's own overlaps in the copied engine module.
    for w in &out.warnings {
        let w = w.to_string();
        assert!(w.contains("overlap"), "unexpected warning: {w}");
    }
    let v = &out.vehicles[0].1;
    let count = |p: &str| v.components().filter(|(_, c)| c.part == p).count();
    // Eight seats, one engine with two nozzles, wings and control surfaces.
    assert_eq!(count("seat_compact") + count("seat_passenger"), 8);
    assert_eq!((count("jet_engine_combustion_chamber"), count("jet_engine_exhaust_basic")), (1, 2));
    assert!(count("control_surface_medium") >= 5 && count("wing_xl") >= 5);
    // No fluid port on the fuel tanks (an open port leaks fuel) and no gyro.
    assert!(v.components().all(|(_, c)| c.part != "water_inlet" && c.part != "fluid_port_end" && !c.part.contains("gyro")));

    let mut tests = vec![];
    for e in std::fs::read_dir(dir.join("tests")).unwrap() {
        let p = e.unwrap().path();
        tests.push((format!("tests/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap()));
    }
    assert!(tests.len() >= 9);
    let manifest = std::fs::read_to_string(dir.join("swb.toml")).unwrap();
    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&cat), ..Default::default() };
    swb_server::projects::apply_manifest(&mut cfg, &manifest).unwrap();
    let sum = swb_server::testing::run(&tests, &out.vehicles, &cat, &cfg, None);
    for t in &sum.tests {
        for f in &t.failures {
            eprintln!("{}: step {}: {} {}", t.name, f.step, f.condition, f.message);
        }
    }
    assert!(sum.ok, "{} of {} bizjet tests failed", sum.failed, sum.tests.len());
}
