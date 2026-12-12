fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&a[1]).unwrap();
    let (_, bad) = v.resolve_links(&cat);
    for b in bad { println!("{b}"); }
}
