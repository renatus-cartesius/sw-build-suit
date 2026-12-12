use swb_sim::{Params, SimConfig, World};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&a[1]).unwrap();
    for model in ["compound", "exact"] {
        let mut p = Params::from_catalog(&cat);
        p.inertia_model = model.into();
        let mut w = World::new(SimConfig { params: p, ..Default::default() });
        let i = w.spawn(&v, &cat, "v").unwrap();
        let b = w.vehicles[i].bodies[0];
        println!("{model:9} mass {:.0}  inertia {:?}", w.phys.mass(b), w.phys.inertia(b).map(|x| x.round()));
    }
}
