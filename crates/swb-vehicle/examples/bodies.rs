fn main() {
    let f = std::env::args().nth(1).unwrap();
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&f).unwrap();
    for (bi, b) in v.bodies.iter().enumerate() {
        println!("body {bi} id {} : {} parts", b.unique_id, b.components.len());
        for (ci, c) in b.components.iter().enumerate() {
            let p = cat.part(&c.part);
            let multi = p.and_then(|p| p.child.as_ref()).map(|ch| format!(" PARENT of {} at {:?}", ch.part, c.to_vehicle(ch.voxel_location))).unwrap_or_default();
            if !multi.is_empty() || c.part.ends_with("_b") || c.part.contains("_b_") || ci == 0 { println!("   [{ci}] {} {:?} {}{multi}", c.part, c.vp, c.rot); }
        }
    }
}
