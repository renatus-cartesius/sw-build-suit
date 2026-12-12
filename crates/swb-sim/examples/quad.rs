use swb_sim::{SimConfig, World, Params};
fn main() {
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let out = swbl::compile_file(std::path::Path::new("examples/quad.swbl"), &cat).map_err(|e| e.to_string()).unwrap();
    let v = &out.vehicles[0].1;
    let mut w = World::new(SimConfig { params: Params::from_catalog(&cat), ..Default::default() });
    let i = w.spawn(v, &cat, "quad").unwrap();
    println!("warnings: {:?}", w.vehicles[i].warnings);
    println!("controls: {:?}", w.vehicles[i].control_list().iter().map(|c| c.name.clone()).collect::<Vec<_>>());
    w.vehicles[i].set_control("Target_altitude", 30.0);
    for k in 0..=20 {
        if k > 0 { w.run(1.0); }
        let s = w.vehicles[i].signals();
        let p = w.vehicle_position(i);
        println!("t={:4.1} pos=({:6.2},{:6.2},{:6.2}) alt={:6.2} m1={:.3} spool={:.3} roll={:.3} pitch={:.3} errs={:?}", w.time(), p[0], p[1], p[2],
            s.get("altimeter_1.altitude").unwrap_or(&f32::NAN), s.get("microprocessor_1.m1").unwrap_or(&f32::NAN),
            s.get("fan_large_1.spool").unwrap_or(&f32::NAN), 0.0, 0.0, w.vehicles[i].script_errors);
    }
}
