//! Runs a vehicle with scripted controls and prints the HTTP requests its scripts made (flight
//! logs), one per line, so a simulated flight can be compared with a game log.
//! cargo run --release --example httplog -- <vehicle.xml> <name=value:from_s> ... --run <s> [--set key=value]...
use swb_catalog::Catalog;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cat = Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&a[1]).unwrap();
    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&cat), ..Default::default() };
    let mut p = serde_json::to_value(&cfg.params).unwrap();
    let (mut events, mut end): (Vec<(f64, String, f32)>, f64) = (vec![], 20.0);
    let mut i = 2;
    while i < a.len() {
        match a[i].as_str() {
            "--run" => { end = a[i + 1].parse().unwrap(); i += 2 }
            "--set" => { let (k, x) = a[i + 1].split_once('=').unwrap(); p[k] = x.parse::<f64>().map(|n| serde_json::json!(n)).unwrap_or_else(|_| serde_json::json!(x)); i += 2 }
            e => { let (kv, t) = e.rsplit_once(':').unwrap(); let (k, x) = kv.split_once('=').unwrap(); events.push((t.parse().unwrap(), k.to_string(), x.parse().unwrap())); i += 1 }
        }
    }
    cfg.params = serde_json::from_value(p).unwrap();
    let mut w = swb_sim::World::new(cfg);
    w.spawn(&v, &cat, "v").unwrap();
    let mut done = 0;
    while w.time() < end {
        let now = w.time();
        for e in events.iter().filter(|e| (e.0 - now).abs() < 0.008) { w.vehicles[0].set_control(&e.1, e.2); }
        w.step();
        let log = &w.vehicles[0].http_log;
        for (tick, _, req) in &log[done..] { println!("{tick} {req}"); }
        done = log.len();
    }
}
