// rtdiff <vehicle.xml>: decompile, compile back, print parts that differ.
use std::collections::BTreeMap;
fn key(c: &swb_vehicle::Component, cat: &swb_catalog::Catalog) -> String {
    let surfaces = match &c.microcontroller { Some(m) => m.surface_count().to_string(), None => cat.part(&c.part).map(|p| p.surfaces.len().to_string()).unwrap_or_default() };
    let mut props: Vec<String> = c.props.iter().filter(|(k, v)| !(k == "sc" && *v == surfaces)).map(|(k, v)| format!("{k}={v}")).collect();
    props.sort();
    let mut els: Vec<String> = c.prop_elements.iter().map(|e| e.to_string()).collect();
    els.sort();
    format!("{} {:?} {} r={} {:?} {:?} {:?} mc={}", c.part, c.vp, c.rot, c.explicit_rot || c.rot != swb_vehicle::Rot::IDENTITY, props, els, c.c_attrs, c.microcontroller.as_ref().map(|m| m.to_xml().len()).unwrap_or(0))
}
fn main() {
    let f = std::env::args().nth(1).unwrap();
    let cat = swb_catalog::Catalog::load("catalog/catalog.json").unwrap();
    let v = swb_vehicle::Vehicle::load(&f).unwrap();
    let d = swbl::decompile::decompile(&v, &cat, "x");
    let tmp = std::env::temp_dir().join("rtdiff");
    std::fs::create_dir_all(&tmp).unwrap();
    for (mf, xml) in &d.microcontrollers { std::fs::write(tmp.join(mf), xml).unwrap(); }
    std::fs::write(tmp.join("x.swbl"), &d.source).unwrap();
    for n in &d.notes { println!("note: {n}"); }
    let o = match swbl::compile_str("x.swbl", &d.source, &tmp, &cat) { Ok(o) => o, Err(e) => { println!("{e}"); return; } };
    let v2 = &o.vehicles[0].1;
    let mut count: BTreeMap<String, i32> = BTreeMap::new();
    for (_, c) in v.components() { *count.entry(key(c, &cat)).or_default() += 1; }
    for (_, c) in v2.components() { *count.entry(key(c, &cat)).or_default() -= 1; }
    let mut shown = 0;
    for (k, n) in &count { if *n != 0 && shown < 12 { println!("{} {}", if *n > 0 { "ORIG" } else { "NEW " }, k); shown += 1; } }
    println!("bodies {} -> {}", v.bodies.len(), v2.bodies.len());
    let ls = |v: &swb_vehicle::Vehicle| { let (l, _) = v.resolve_links(&cat); let mut s: Vec<String> = l.iter().map(|l| { let a = (v.component(l.a.comp).vp, l.a.node); let b = (v.component(l.b.comp).vp, l.b.node); let (a, b) = if format!("{a:?}") < format!("{b:?}") { (a, b) } else { (b, a) }; format!("{} {a:?} {b:?}", l.ty.name()) }).collect(); s.sort(); s.dedup(); s };
    let (l1, l2) = (ls(&v), ls(v2));
    for x in &l1 { if !l2.contains(x) { println!("LINK- {x}"); } }
    for x in &l2 { if !l1.contains(x) { println!("LINK+ {x}"); } }
}
