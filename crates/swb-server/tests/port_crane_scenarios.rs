//! The port crane example's scenario tests (examples/port_crane/tests/*.toml) pass in the
//! simulator: electric drive, robotic arm joints, Mag-Alls and a placed container.
use std::path::Path;
use swb_catalog::Catalog;

#[test]
fn port_crane_scenarios_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(cat) = Catalog::load(root.join("catalog/catalog.json")) else {
        eprintln!("no catalog; skipped");
        return;
    };
    let dir = root.join("examples/port_crane");
    let out = swbl::compile_file(&dir.join("src/port_crane.swbl"), &cat).expect("port crane compiles");
    assert!(out.warnings.is_empty(), "warnings: {:?}", out.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    // Fully electric: no engine parts, no fuel.
    let v = &out.vehicles[0].1;
    assert!(v.components().all(|(_, c)| !c.part.starts_with("modular_engine_c") && !c.part.contains("fuel")), "engine part in an electric vehicle");
    // One medium motor -> gearbox -> gearbox -> both rear wheels; nothing drives the front ones.
    let nets = swbl::pipes::networks(v, &cat);
    let groups: Vec<Vec<String>> = nets
        .groups()
        .into_iter()
        .map(|(_, ends)| ends.iter().map(|&i| v.component(nets.ends[i].comp).part.clone()).collect())
        .collect();
    assert_eq!(v.components().filter(|(_, c)| c.part.starts_with("motor_")).map(|(_, c)| c.part.as_str()).collect::<Vec<_>>(), ["motor_medium"]);
    let count = |g: &Vec<String>, p: &str| g.iter().filter(|x| *x == p).count();
    assert_eq!(groups.iter().filter(|g| count(g, "motor_medium") == 1 && count(g, "modular_engine_gearbox_1x1") == 1).count(), 1);
    assert_eq!(groups.iter().filter(|g| g.len() == 2 && count(g, "modular_engine_gearbox_1x1") == 2).count(), 1);
    assert_eq!(groups.iter().filter(|g| count(g, "wheel_advanced_9_sus") == 2 && count(g, "modular_engine_gearbox_1x1") == 1).count(), 1);

    let mut tests = vec![];
    for e in std::fs::read_dir(dir.join("tests")).unwrap() {
        let p = e.unwrap().path();
        tests.push((format!("tests/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap()));
    }
    assert!(tests.len() >= 14);
    let manifest = std::fs::read_to_string(dir.join("swb.toml")).unwrap();
    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&cat), ..Default::default() };
    (cfg.ground, cfg.water) = swb_server::projects::manifest_sim(&manifest);
    let sum = swb_server::testing::run(&tests, &out.vehicles, &cat, &cfg, None);
    for t in &sum.tests {
        for f in &t.failures {
            eprintln!("{}: step {}: {} {}", t.name, f.step, f.condition, f.message);
        }
    }
    assert!(sum.ok, "{} of {} port crane tests failed", sum.failed, sum.tests.len());
}
