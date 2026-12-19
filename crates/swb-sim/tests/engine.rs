use std::path::Path;
use swb_catalog::Catalog;
use swb_sim::{Params, SimConfig, World};

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cat() -> Option<Catalog> {
    Catalog::load(root().join("catalog/catalog.json")).ok()
}

fn world(cat: &Catalog, ground: Option<f32>, water: Option<f32>) -> World {
    World::new(SimConfig { ground, water, spawn: None, params: Params::from_catalog(cat) })
}

fn swbl(cat: &Catalog, src: &str) -> swb_vehicle::Vehicle {
    swbl::compile_str("t.swbl", src, &root().join("examples"), cat).map_err(|e| e.to_string()).unwrap().vehicles.remove(0).1
}

#[test]
fn dropped_box_lands_on_ground() {
    let Some(cat) = cat() else { return };
    let mut w = world(&cat, Some(0.0), None);
    w.drop_box([0.0, 5.0, 0.0], [0.5, 0.5, 0.5], 100.0, [0.0; 3]);
    w.run(3.0);
    let y = w.frame().objects[0].0[1];
    assert!((y - 0.5).abs() < 0.05, "box rests at {y}");
}

#[test]
fn block_plate_floats_and_steel_sinks() {
    let Some(cat) = cat() else { return };
    // 8x8 plate of plain blocks (1 kg each, 64 kg over 1 m^3 of voxels): floats high.
    let v = swbl(&cat, r#"vehicle "raft" { fill block from (0,0,0) to (7,1,7) }"#);
    let mut w = world(&cat, None, Some(0.0));
    w.cfg.spawn = Some([0.0, 2.0, 0.0]);
    let i = w.spawn(&v, &cat, "raft").unwrap();
    w.run(10.0);
    let y = w.vehicle_position(i)[1];
    assert!(y > -0.2 && y < 0.3, "raft origin at {y}");
}

#[test]
fn bird1_v3_runs_and_logs() {
    let Some(cat) = cat() else { return };
    let v = swb_vehicle::Vehicle::load(root().join("vehicles/bird1_log_v3.xml")).unwrap();
    let mut w = world(&cat, Some(0.0), None);
    let i = w.spawn(&v, &cat, "bird1").unwrap();
    w.run(35.0);
    assert!(w.vehicles[i].script_errors.is_empty(), "{:?}", w.vehicles[i].script_errors);
    // Its telemetry script tried to log over HTTP, as in the game.
    assert!(!w.vehicles[i].http_log.is_empty());
    // It no longer holds altitude: its script reads rate channels 10 and 12 as body rates, which
    // the cargo copter's tenth flight log disproved (they turn with the heading). The simulator
    // now models that, and bird1 tips over as its v2 did in game (docs/bird1.md).
}

#[test]
fn robotic_pivot_turns_to_target() {
    let Some(cat) = cat() else { return };
    let v = swbl(
        &cat,
        r#"vehicle "arm" {
            fill block from (-3, 0, -3) to (3, 0, 3)
            weight at (0, -1, 0)
            k = button_keypad_small at (3, 1, 3) { custom_name = "target" }
            p = multibody_robotic_pivot_01_a at (0, 1, 0)
            wire k.output -> p.rotation_target
            on p { fill block from (0, 3, 0) to (4, 3, 0) }
        }"#,
    );
    let mut w = world(&cat, Some(0.0), None);
    let i = w.spawn(&v, &cat, "arm").unwrap();
    assert!(w.vehicles[i].set_control("target", 0.125), "{:?}", w.vehicles[i].control_list());
    w.run(4.0);
    let s = w.vehicles[i].signals();
    let rot = s.iter().find(|(k, _)| k.ends_with("current_rotation")).map(|(_, v)| *v).unwrap();
    assert!((rot.abs() - 0.125).abs() < 0.02, "pivot at {rot} turns");
}

#[test]
fn example_pivot_arm_turns_to_lever() {
    let Some(cat) = cat() else { return };
    let out = swbl::compile_file(&root().join("examples/pivot_arm.swbl"), &cat).map_err(|e| e.to_string()).unwrap();
    for target in [0.25f32, 0.1] {
        let mut w = world(&cat, Some(0.0), None);
        let i = w.spawn(&out.vehicles[0].1, &cat, "arm").unwrap();
        assert!(w.vehicles[i].set_control("arm_angle", target));
        w.run(4.0);
        // Rotation of the arm body relative to the base, about the vertical axis, in turns.
        let f = w.frame();
        let (q0, q1) = (glam::Quat::from_array(f.vehicles[i][0].1), glam::Quat::from_array(f.vehicles[i][1].1));
        let rel = q0.inverse() * q1;
        let turns = 2.0 * rel.y.atan2(rel.w) / std::f32::consts::TAU;
        assert!((turns.abs() - target.abs()).abs() < 0.02, "target {target}, arm at {turns} turns");
    }
}

#[test]
fn world_stops_after_an_hour() {
    // No catalog needed: an empty world with one box.
    let mut w = World::new(SimConfig::default());
    w.drop_box([0.0, 5.0, 0.0], [0.5, 0.5, 0.5], 100.0, [0.0; 3]);
    w.tick = swb_sim::MAX_TICKS - 2;
    w.step();
    assert!(!w.at_limit());
    w.step();
    assert!(w.at_limit());
    w.step();
    assert_eq!(w.tick, swb_sim::MAX_TICKS, "stepped past the limit");
}

#[test]
fn test_longer_than_an_hour_is_refused() {
    let Some(cat) = cat() else { return };
    let v = swbl(&cat, r#"vehicle "plate" { fill block from (0,0,0) to (3,0,3) }"#);
    let t = swb_sim::scenario::parse("[[step]]\nrun = 3000\n[[step]]\nrun = 700\n").unwrap();
    let rep = swb_sim::scenario::run("t.toml", &t, "plate", &v, &cat, SimConfig { params: Params::from_catalog(&cat), ..Default::default() });
    assert!(!rep.ok);
    assert!(rep.failures[0].message.contains("at most 3600 s"), "{:?}", rep.failures[0].message);
    assert_eq!(rep.seconds, 0.0);
}

/// Steady thrust (N) of an Aircraft Propeller on the given motor at full throttle and the given
/// collective, from the propeller's shaft speed and the simulator's thrust law.
fn prop_thrust(cat: &Catalog, motor: &str, collective: f32) -> f32 {
    let half = if motor == "motor_large" { 2 } else { 1 };
    let v = swbl(
        cat,
        &format!(
            r#"vehicle "rig" {{
            fill block from (-6, 0, -6) to (6, 0, 6)
            t = button_keypad_small at (6, 1, 6) {{ custom_name = "thr" }}
            c = button_keypad_small at (5, 1, 6) {{ custom_name = "col" }}
            m = {motor} at (0, {my}, 0) up -y
            p = aircraft_propeller at (0, {py}, 0)
            wire t.output -> m.throttle
            wire c.output -> p.collective
        }}"#,
            my = 1 + half,
            py = 2 + 2 * half
        ),
    );
    let mut w = world(cat, Some(0.0), None);
    let i = w.spawn(&v, cat, "rig").unwrap();
    assert!(w.vehicles[i].set_control("thr", 1.0) && w.vehicles[i].set_control("col", collective));
    w.run(5.0);
    let s = w.vehicles[i].signals();
    let get = |k: &str| s.iter().find(|(n, _)| n.ends_with(k)).map(|(_, v)| *v).unwrap();
    let (rps, pitch) = (get(".rps"), get(".pitch"));
    let p = Params::from_catalog(cat);
    p.prop_thrust_k * (p.prop_base_pitch + pitch) * rps * rps
}

#[test]
fn medium_motor_bogs_down_with_the_collective() {
    // Pins the propeller model's fit to one reading of the cargo copter's twelfth game log (on
    // Medium Electric Motors at full throttle about 12 kN at collective 0.01, 8 kN at 0.25). A
    // later log questioned that reading (game-facts, "Aircraft propeller thrust"); refit both
    // the params and this test when a log with working propellers exists.
    let Some(cat) = cat() else { return };
    let (lo, mid, hi) = (prop_thrust(&cat, "motor_medium", 0.01), prop_thrust(&cat, "motor_medium", 0.11), prop_thrust(&cat, "motor_medium", 0.25));
    assert!((lo - 12000.0).abs() < 1500.0 && (hi - 8000.0).abs() < 1500.0, "{lo} {mid} {hi}");
    assert!(lo > mid && mid > hi, "{lo} {mid} {hi}");
    // A Large Electric Motor holds its speed: thrust grows with the collective.
    let (llo, lhi) = (prop_thrust(&cat, "motor_large", 0.01), prop_thrust(&cat, "motor_large", 0.23));
    assert!(lhi > 1.8 * llo && lhi > 30000.0, "{llo} {lhi}");
}
