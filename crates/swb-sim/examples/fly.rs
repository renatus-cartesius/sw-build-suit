// fly <vehicle.xml|.swbl> <seconds> [control=value ...]: prints position and attitude each second.
use swb_sim::{Params, SimConfig, World};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let v = if a[1].ends_with(".xml") { swb_vehicle::Vehicle::load(&a[1]).unwrap() } else {
        swbl::compile_file(std::path::Path::new(&a[1]), &cat).map_err(|e| e.to_string()).unwrap().vehicles.remove(0).1 };
    let mut w = World::new(SimConfig { params: Params::from_catalog(&cat), ..Default::default() });
    let i = w.spawn(&v, &cat, "v").unwrap();
    for c in &a[3..] { let (k, x) = c.split_once('=').unwrap(); assert!(w.vehicles[i].set_control(k, x.parse().unwrap()), "no control {k}: {:?}", w.vehicles[i].control_list().iter().map(|c| c.name.clone()).collect::<Vec<_>>()); }
    let secs: f64 = a[2].parse().unwrap();
    let mut t = 0.0;
    while t <= secs {
        let s = w.vehicles[i].signals();
        let p = w.vehicle_position(i);
        let pick = |pre: &str| s.iter().filter(|(k, _)| k.contains(pre)).map(|(k, v)| format!("{}={:.3}", k.split('.').last().unwrap(), v)).take(4).collect::<Vec<_>>().join(" ");
        println!("t={:5.1} y={:7.2} x={:6.2} z={:6.2} | {} | {} | {:?}", w.time(), p[1], p[0], p[2], pick("altimeter"), pick("microprocessor_1.m"), w.vehicles[i].script_errors.first());
        w.run(1.0); t += 1.0;
    }
}
