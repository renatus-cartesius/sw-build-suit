//! Drives a vehicle with a scripted control sequence and prints chosen signals every N ticks.
//! cargo run --example drive -- <vehicle.xml> <every> <sig,sig> <t:control=value> ...
use swb_catalog::Catalog;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cat = Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&a[1]).unwrap();
    let every: u64 = a[2].parse().unwrap();
    let sigs: Vec<&str> = a[3].split(',').collect();
    let mut events: Vec<(f64, String, f32)> = a[4..].iter().map(|e| { let (t, r) = e.split_once(':').unwrap(); let (k, x) = r.split_once('=').unwrap(); (t.parse().unwrap(), k.to_string(), x.parse().unwrap()) }).collect();
    events.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
    let end = events.last().map(|e| e.0).unwrap_or(10.0);
    let mut w = swb_sim::World::new(swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&cat), ..Default::default() });
    w.spawn(&v, &cat, "v").unwrap();
    println!("{:>6} {}", "t", sigs.iter().map(|s| format!("{:>14}", s.rsplit('.').next().unwrap())).collect::<Vec<_>>().join(""));
    while w.time() <= end {
        let now = w.time();
        for e in events.iter().filter(|e| (e.0 - now).abs() < 0.008) { w.vehicles[0].set_control(&e.1, e.2); }
        w.step();
        if w.tick % every == 0 {
            let s = w.vehicles[0].signals();
            println!("{:6.2} {}", w.time(), sigs.iter().map(|k| format!("{:>14.3}", s.get(*k).copied().unwrap_or(f32::NAN))).collect::<Vec<_>>().join(""));
        }
    }
}
