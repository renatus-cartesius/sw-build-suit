fn main() {
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    for f in std::env::args().skip(1) {
        let Ok(v) = swb_vehicle::Vehicle::load(&f) else { continue };
        let (ok, bad) = v.resolve_links(&cat);
        println!("{:5} ok {:4} bad  dv={} {}", ok.len(), bad.len(), v.attr("data_version").unwrap_or("?"), f.split("data/").last().unwrap());
    }
}
