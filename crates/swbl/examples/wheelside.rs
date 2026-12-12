//! For each wheel in game vehicles: which of its local sides (from its origin voxel) has a
//! neighbouring transfer surface pointing back at it.
use std::collections::{BTreeMap, HashMap};
use swb_catalog::Catalog;
use swb_vehicle::Vehicle;

fn main() {
    let cat = Catalog::load("catalog/catalog.json").unwrap();
    let mut tally: BTreeMap<(String, String), usize> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let Ok(v) = Vehicle::load(&f) else { continue };
        let mut at: HashMap<(usize, [i32; 3]), Vec<[i32; 3]>> = HashMap::new();
        for (r, c) in v.components() {
            let Some(p) = cat.part(&c.part) else { continue };
            if c.part.starts_with("wheel_") { continue; }
            for s in p.surfaces.iter().filter(|s| s.trans_type == 1) {
                at.entry((r.0, c.to_vehicle(s.pos))).or_default().push(c.rot.apply(swb_catalog::orientation_vec(s.orientation)));
            }
        }
        for (r, c) in v.components() {
            if !c.part.starts_with("wheel_advanced") { continue; }
            let inv = c.rot.transpose();
            let mut found = vec![];
            for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                let n = [c.vp[0] + d[0], c.vp[1] + d[1], c.vp[2] + d[2]];
                if at.get(&(r.0, n)).is_some_and(|ds| ds.contains(&d.map(|x| -x))) {
                    let l = inv.apply(d);
                    found.push(format!("{l:?}"));
                }
            }
            *tally.entry((c.part.clone(), if found.is_empty() { "none".into() } else { found.join(" ") })).or_default() += 1;
        }
    }
    for ((p, s), n) in tally { println!("{n:4}  {p:24} local side(s): {s}"); }
}
