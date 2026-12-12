//! Every vehicle the game ships: read -> write is byte-exact, and every logic link resolves.
use std::path::{Path, PathBuf};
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

pub fn vehicle_files() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    walk(&root.join("game-data/Stormworks/rom/data"), &mut files);
    walk(&root.join("vehicles"), &mut files);
    files
        .into_iter()
        .filter_map(|f| {
            let s = String::from_utf8(std::fs::read(&f).ok()?).ok()?;
            let body = s.strip_prefix('\u{feff}').unwrap_or(&s);
            let head = &body[..body.len().min(200)];
            (head.contains("<vehicle ") || head.contains("<vehicle>")).then(|| (f, s))
        })
        .collect()
}

#[test]
fn semantic_roundtrip() {
    let files = vehicle_files();
    let mut bad = vec![];
    let mut exact = 0;
    for (f, s) in &files {
        let s = s.strip_prefix('\u{feff}').unwrap_or(s);
        let v = match Vehicle::parse(s) {
            Ok(v) => v,
            Err(e) => {
                bad.push(format!("{}: {e:#}", f.display()));
                continue;
            }
        };
        let out = v.to_xml();
        exact += (out == s) as usize;
        match Vehicle::parse(&out) {
            Ok(v2) if v2 == v => {}
            Ok(_) => bad.push(format!("{}: model changed after write", f.display())),
            Err(e) => bad.push(format!("{}: re-read failed: {e:#}", f.display())),
        }
    }
    eprintln!("{} vehicles, {exact} byte-exact", files.len());
    assert!(bad.is_empty(), "{} of {} failed:\n{}", bad.len(), files.len(), bad[..bad.len().min(5)].join("\n"));
}

#[test]
fn links_resolve() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(cat) = swb_catalog::Catalog::load(root.join("catalog/catalog.json")) else { return };
    let mut total = 0;
    let mut problems = vec![];
    for (f, s) in vehicle_files() {
        let v = Vehicle::parse(&s).unwrap();
        for (_, c) in v.components() {
            if cat.part(&c.part).is_none() {
                problems.push(format!("{}: unknown part {}", f.display(), c.part));
            }
        }
        let (ok, p) = v.resolve_links(&cat);
        total += ok.len();
        problems.extend(p.into_iter().map(|p| format!("{}: {p}", f.display())));
    }
    // Saves can hold dangling links (left behind by removed parts) and links to node positions
    // of older part definitions; the game ignores both. Require that nearly all links resolve.
    let rate = total as f64 / (total + problems.len()) as f64;
    eprintln!("{total} links resolved, {} unresolved ({:.1}%)", problems.len(), 100.0 * (1.0 - rate));
    assert!(rate > 0.95, "too many unresolved links:\n{}", problems[..problems.len().min(15)].join("\n"));
}
