// at <vehicle> x y z : components whose voxels or nodes are near a position
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&a[1]).unwrap();
    let p = [a[2].parse::<i32>().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap()];
    for (r, c) in v.components() {
        let Some(part) = cat.part(&c.part) else { continue };
        let hit = part.voxels.iter().any(|vx| c.to_vehicle(vx.pos) == p);
        let near = (c.vp[0] - p[0]).abs() + (c.vp[1] - p[1]).abs() + (c.vp[2] - p[2]).abs() <= 2;
        if hit || near {
            println!("{:?} {} vp {:?} rot {} hit={hit}", r, c.part, c.vp, c.rot);
            for n in &part.nodes { println!("     node {} {:?} at {:?} -> {:?}", n.label, n.ty, n.pos, c.to_vehicle(n.pos)); }
        }
    }
}
