// list <vehicle> [part-substring]: components with position, rotation and node voxels
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&a[1]).unwrap();
    for (r, c) in v.components() {
        if c.part == "01_block" { continue; }
        if a.len() > 2 && !c.part.contains(&a[2]) { continue; }
        print!("{:?} {:24} vp {:?} rot {}", r, c.part, c.vp, c.rot);
        if let Some(p) = cat.part(&c.part) {
            for n in &p.nodes { let o = swb_catalog::orientation_vec(n.orientation); print!(" | {}:{:?}@{:?}->{:?}", n.label.split(' ').next().unwrap(), n.ty, c.to_vehicle(n.pos), c.rot.apply(o)); }
        }
        println!();
    }
}
