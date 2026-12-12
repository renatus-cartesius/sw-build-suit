//! Compares pipe connection rules over game vehicles: how many power/fluid node ends end up on
//! a network with no other node (a stranded engine output, an unfed wheel...).
//! cargo run --release -p swbl --example pipestat -- <vehicle.xml>...
use std::collections::{BTreeMap, HashMap};
use swb_catalog::Catalog;
use swb_vehicle::Vehicle;

fn main() {
    let cat = Catalog::load("catalog/catalog.json").unwrap();
    let files: Vec<String> = std::env::args().skip(1).collect();
    let vs: Vec<Vehicle> = files.iter().filter_map(|f| Vehicle::load(f).ok()).collect();
    for (name, rule) in [("strict (faces meet)", 0), ("node ends both ways", 1), ("all ends both ways", 2), ("row-major strict", 3)] {
        let (mut iso, mut tot) = (0, 0);
        let mut per: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for v in &vs {
            // (body, voxel, dir, comp, pipe, part)
            let mut ends = vec![];
            for (r, c) in v.components() {
                let Some(p) = cat.part(&c.part) else { continue };
                let rot = if rule == 3 { c.rot.transpose() } else { c.rot };
                for s in p.surfaces.iter().filter(|s| s.trans_type > 0) {
                    let d = rot.apply(swb_catalog::orientation_vec(s.orientation));
                    let q = rot.apply(s.pos);
                    ends.push((r.0, [c.vp[0] + q[0], c.vp[1] + q[1], c.vp[2] + q[2]], d, r, p.nodes.is_empty(), c.part.clone()));
                }
            }
            let mut parent: Vec<usize> = (0..ends.len()).collect();
            fn find(p: &mut Vec<usize>, mut i: usize) -> usize {
                while p[i] != i { p[i] = p[p[i]]; i = p[i]; }
                i
            }
            let mut first = HashMap::new();
            for i in 0..ends.len() {
                if ends[i].4 {
                    if let Some(&f) = first.get(&ends[i].3) { let (a, b) = (find(&mut parent, f), find(&mut parent, i)); parent[a] = b; } else { first.insert(ends[i].3, i); }
                }
            }
            let mut at: HashMap<(usize, [i32; 3]), Vec<usize>> = HashMap::new();
            for (i, e) in ends.iter().enumerate() { at.entry((e.0, e.1)).or_default().push(i); }
            for i in 0..ends.len() {
                let e = ends[i].clone();
                let both = rule == 2 || (rule == 1 && !e.4);
                let dirs: Vec<[i32; 3]> = if both { vec![e.2, e.2.map(|x| -x)] } else { vec![e.2] };
                for d in dirs {
                    let n = [e.1[0] + d[0], e.1[1] + d[1], e.1[2] + d[2]];
                    for &j in at.get(&(e.0, n)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let f = &ends[j];
                        let other_both = rule == 2 || (rule == 1 && !f.4);
                        let faces_back = f.2 == d.map(|x| -x) || (other_both && f.2 == d);
                        if faces_back { let (a, b) = (find(&mut parent, i), find(&mut parent, j)); parent[a] = b; }
                    }
                }
            }
            let mut count: HashMap<usize, usize> = HashMap::new();
            for i in 0..ends.len() { if !ends[i].4 { *count.entry(find(&mut parent, i)).or_default() += 1; } }
            for i in 0..ends.len() {
                if ends[i].4 { continue; }
                tot += 1;
                let e = per.entry(ends[i].5.clone()).or_default();
                e.1 += 1;
                if count[&find(&mut parent, i)] < 2 { iso += 1; e.0 += 1; }
            }
        }
        let show: Vec<String> = ["aircraft_engine", "torque_gearbox_2", "torque_clutch", "wheel_advanced_5_sus", "wheel_advanced_5", "wheel_advanced_7", "fluid_tank_medium", "fluid_radiator", "generator_small"]
            .iter().filter_map(|k| per.get(*k).map(|(a, b)| format!("{k} {a}/{b}"))).collect();
        println!("{name:22} isolated {iso}/{tot}  | {}", show.join(", "));
    }
}
