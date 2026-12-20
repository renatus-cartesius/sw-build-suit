//! Cargo Steady's scenario tests (examples/cargo_steady/tests/*.toml) pass in the simulator:
//! diesel generator, four vectored aircraft propellers on Large Electric Motors (thrust by
//! collective, the game's propeller model), the chips' own stabilisation (no gyro), wheels with
//! wheel motors, Mag-Alls and a carried container. The same tests run on the game engine
//! (docs/game-engine.md).
use std::path::Path;
use swb_catalog::Catalog;

#[test]
fn cargo_steady_scenarios_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(cat) = Catalog::load(root.join("catalog/catalog.json")) else {
        eprintln!("no catalog; skipped");
        return;
    };
    let dir = root.join("examples/cargo_steady");
    let out = swbl::compile_file(&dir.join("src/cargo_copter.swbl"), &cat).expect("cargo steady compiles");
    assert!(out.warnings.is_empty(), "warnings: {:?}", out.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    let v = &out.vehicles[0].1;
    let count = |p: &str| v.components().filter(|(_, c)| c.part == p).count();
    // Stabilised by the chip, not by a gyro.
    assert!(v.components().all(|(_, c)| !c.part.contains("gyro")), "gyro part in the copter");
    // Each propeller: a Medium Electric Motor, a 1:1 gearbox and torque meters reading the shaft.
    assert_eq!((count("aircraft_propeller"), count("motor_medium"), count("modular_engine_gearbox_1x1")), (4, 4, 4));
    // Every joint is an electric Velocity Pivot (4 vector servos, 4 magnet arms): the Robotic
    // Pivots (Power) and Hinges of the first build need an RPS shaft and hung limp in game.
    assert_eq!(count("multibody_velocity_pivot_a"), 8);
    assert_eq!((count("multibody_robotic_pivot_01_a"), count("multibody_robotic_hinge_01_a")), (0, 0));
    assert_eq!((count("fan_large"), count("fan_small")), (0, 0));
    // Fixed wheels, each with its own motor.
    assert_eq!(count("wheel_advanced_5_sus"), 4);
    assert_eq!(count("motor_small"), 4);
    // Diesel generator: a modular engine whose clutch drives the generator.
    assert_eq!(count("generator_large"), 1);
    assert_eq!(count("modular_engine_cylinder_straight"), 20);
    // Visible server-stamped ids let the pilot verify which XML the game loaded.
    assert_eq!(count("digital_display"), 2);
    let labels: Vec<&str> = v.components().filter_map(|(_, c)| c.prop("custom_name")).filter(|n| n.starts_with("SWB ")).collect();
    assert_eq!(labels, ["SWB Revision", "SWB Build"]);
    let nets = swbl::pipes::networks(v, &cat);
    let groups: Vec<Vec<String>> = nets
        .groups()
        .into_iter()
        .map(|(_, ends)| ends.iter().map(|&i| v.component(nets.ends[i].comp).part.clone()).collect())
        .collect();
    // Both fuel tanks and the fuel manifold on one line, with no fluid port (it would leak).
    assert!(v.components().all(|(_, c)| c.part != "water_inlet" && c.part != "fluid_port_end"), "a fluid port on the fuel line");
    assert!(groups.iter().any(|g| ["fluid_tank_large", "fluid_tank_medium", "modular_engine_intake_manifold"].iter().all(|p| g.iter().any(|x| x == p))), "fuel tanks not connected to the engine");
    assert!(groups.iter().any(|g| g.contains(&"modular_engine_clutch".to_string()) && g.contains(&"generator_large".to_string())));
    // Every propeller sits behind its own gearbox, alone with a torque meter; every motor drives
    // one gearbox and nothing else: the diesel engine only drives the generator.
    let is = |g: &Vec<String>, parts: &[&str]| {
        let mut a = g.clone();
        a.sort();
        let mut b: Vec<String> = parts.iter().map(|x| x.to_string()).collect();
        b.sort();
        a == b
    };
    assert_eq!(groups.iter().filter(|g| is(g, &["modular_engine_gearbox_1x1", "torque_meter", "aircraft_propeller"])).count(), 4);
    assert_eq!(
        groups.iter().filter(|g| g.contains(&"motor_medium".to_string())).filter(|g| is(g, &["motor_medium", "modular_engine_gearbox_1x1"]) || is(g, &["motor_medium", "torque_meter", "modular_engine_gearbox_1x1"])).count(),
        4
    );
    // Ground drive: every wheel has its own electric motor.
    assert_eq!(groups.iter().filter(|g| g.len() == 2 && g.contains(&"wheel_advanced_5_sus".to_string()) && g.contains(&"motor_small".to_string())).count(), 4);
    assert!(groups.iter().all(|g| !(g.contains(&"aircraft_propeller".to_string()) && g.iter().any(|p| p.starts_with("modular_engine") && !p.starts_with("modular_engine_gearbox")))), "an engine drives a propeller");

    let mut tests = vec![];
    for e in std::fs::read_dir(dir.join("tests")).unwrap() {
        let p = e.unwrap().path();
        tests.push((format!("tests/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read_to_string(&p).unwrap()));
    }
    assert!(tests.len() >= 30);
    let manifest = std::fs::read_to_string(dir.join("swb.toml")).unwrap();
    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&cat), ..Default::default() };
    swb_server::projects::apply_manifest(&mut cfg, &manifest).unwrap();
    let sum = swb_server::testing::run(&tests, &out.vehicles, &cat, &cfg, None);
    for t in &sum.tests {
        for f in &t.failures {
            eprintln!("{}: step {}: {} {}", t.name, f.step, f.condition, f.message);
        }
    }
    assert!(sum.ok, "{} of {} Cargo Steady tests failed", sum.failed, sum.tests.len());
}
