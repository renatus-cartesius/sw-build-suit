// For each unresolved link endpoint: which part, if rotated differently, would put a node there?
use std::collections::HashMap;
use swb_vehicle::{Rot, Vehicle};
fn main() {
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let mut rel: HashMap<String, usize> = HashMap::new();
    let mut part_fail: HashMap<String, usize> = HashMap::new();
    let mut none = 0;
    let mut nfail = 0;
    for f in std::env::args().skip(1) {
        let Ok(v) = Vehicle::load(&f) else { continue };
        let idx = v.node_index(&cat);
        for l in &v.links {
            let Some(ty) = swb_catalog::NodeType::from_game(l.ty) else { continue };
            for e in [l.a, l.b] {
                if idx.get(&e).is_some_and(|x| x.iter().any(|(_, t)| *t == ty)) { continue; }
                nfail += 1;
                let mut found = vec![];
                for (_, c) in v.components() {
                    let Some(p) = cat.part(&c.part) else { continue };
                    if (c.vp[0]-e[0]).abs()+(c.vp[1]-e[1]).abs()+(c.vp[2]-e[2]).abs() > 8 { continue; }
                    for n in p.nodes.iter().filter(|n| n.ty == ty) {
                        for q in Rot::all() {
                            let w = q.apply(n.pos);
                            if [c.vp[0]+w[0], c.vp[1]+w[1], c.vp[2]+w[2]] == e {
                                let x = c.rot.transpose().mul(&q);
                                found.push((c.part.clone(), q == c.rot.transpose(), x));
                            }
                        }
                    }
                }
                if found.is_empty() { none += 1; continue; }
                for (p, ist, _) in &found { if *ist { *rel.entry("transpose".into()).or_default() += 1; *part_fail.entry(p.clone()).or_default() += 1; } }
                if !found.iter().any(|x| x.1) { *rel.entry(format!("other:{}", found[0].0)).or_default() += 1; }
            }
        }
    }
    println!("failing endpoints {nfail}, no candidate {none}");
    let mut r: Vec<_> = rel.into_iter().collect(); r.sort_by_key(|x| std::cmp::Reverse(x.1));
    for x in r.iter().take(15) { println!("{x:?}"); }
    let mut r: Vec<_> = part_fail.into_iter().collect(); r.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("transpose-fixable parts: {:?}", &r[..r.len().min(25)]);
}
