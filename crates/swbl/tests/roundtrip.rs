//! Decompile every vehicle the game ships, compile it back, and compare: same parts (part, place,
//! rotation, properties, microcontroller), same split into bodies, same resolved wiring.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use swb_catalog::Catalog;
use swb_vehicle::Vehicle;

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out)
        } else if p.extension().is_some_and(|x| x == "xml") {
            out.push(p)
        }
    }
}

/// Order-independent description of a component.
fn comp_key(c: &swb_vehicle::Component, cat: &Catalog) -> String {
    let surfaces = match &c.microcontroller {
        Some(m) => m.surface_count().to_string(),
        None => cat.part(&c.part).map(|p| p.surfaces.len().to_string()).unwrap_or_default(),
    };
    let mut props: Vec<String> = c.props.iter().filter(|(k, v)| !(k == "sc" && *v == surfaces)).map(|(k, v)| format!("{k}={v}")).collect();
    props.sort();
    let mut els: Vec<String> = c.prop_elements.iter().map(|e| e.to_string()).collect();
    els.sort();
    let mc = c.microcontroller.as_ref().map(|m| m.to_xml()).unwrap_or_default();
    format!("{} {:?} {} r={} {:?} {:?} {:?} {}", c.part, c.vp, c.rot, c.explicit_rot || c.rot != swb_vehicle::Rot::IDENTITY, props, els, c.c_attrs, mc.len())
}

fn summary(v: &Vehicle, cat: &Catalog) -> (Vec<Vec<String>>, Vec<String>) {
    let mut bodies: Vec<Vec<String>> = v
        .bodies
        .iter()
        .map(|b| {
            let mut k: Vec<String> = b.components.iter().map(|c| comp_key(c, cat)).collect();
            k.sort();
            k
        })
        .filter(|b| !b.is_empty())
        .collect();
    bodies.sort();
    // Links as the game stores them: a type and two node voxels (order-free).
    let _ = cat;
    let mut l: Vec<String> = v
        .links
        .iter()
        .map(|l| {
            let (a, b) = if l.a < l.b { (l.a, l.b) } else { (l.b, l.a) };
            format!("{} {a:?} {b:?}", l.ty)
        })
        .collect();
    l.sort();
    l.dedup();
    (bodies, l)
}

#[test]
fn decompile_compile_roundtrip() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(cat) = Catalog::load(root.join("catalog/catalog.json")) else {
        eprintln!("no catalog; skipped");
        return;
    };
    let mut files = vec![];
    walk(&root.join("game-data/Stormworks/rom/data"), &mut files);
    walk(&root.join("vehicles"), &mut files);
    let tmp = std::env::temp_dir().join(format!("swb-roundtrip-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let mut failures: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut n = 0;
    for f in files {
        let Ok(text) = String::from_utf8(std::fs::read(&f).unwrap()) else { continue };
        if !(text[..text.len().min(200)].contains("<vehicle ") || text[..text.len().min(200)].contains("<vehicle>")) {
            continue;
        }
        let v = Vehicle::parse(&text).unwrap();
        n += 1;
        let name = f.file_stem().unwrap().to_string_lossy().to_string();
        let d = swbl::decompile::decompile(&v, &cat, &name);
        for (mf, xml) in &d.microcontrollers {
            std::fs::write(tmp.join(mf), xml).unwrap();
        }
        let short = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        let out = match swbl::compile_str(&format!("{name}.swbl"), &d.source, &tmp, &cat) {
            Ok(o) => o,
            Err(e) => {
                let first = e.to_string().lines().next().unwrap_or("").to_string();
                failures.entry(first.chars().take(60).collect()).or_default().push(short);
                continue;
            }
        };
        let v2 = &out.vehicles[0].1;
        let (b1, l1) = summary(&v, &cat);
        let (b2, l2) = summary(v2, &cat);
        if b1 != b2 {
            let all1: Vec<&String> = b1.iter().flatten().collect();
            let all2: Vec<&String> = b2.iter().flatten().collect();
            let why = if all1.len() != all2.len() {
                "part count differs".to_string()
            } else if {
                let (mut x, mut y) = (all1.clone(), all2.clone());
                x.sort();
                y.sort();
                x != y
            } {
                "parts differ".to_string()
            } else {
                "body split differs".to_string()
            };
            failures.entry(why).or_default().push(short);
        } else if l1 != l2 {
            failures.entry("wiring differs".into()).or_default().push(short);
        }
    }
    let bad: usize = failures.values().map(|v| v.len()).sum();
    eprintln!("{n} vehicles, {} round-trip exactly, {bad} differ", n - bad);
    for (k, v) in &failures {
        eprintln!("  {:4} {k}   e.g. {}", v.len(), v[0]);
    }
    assert!(bad == 0, "{bad} of {n} vehicles did not round-trip");
}
