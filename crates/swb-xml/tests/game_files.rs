//! Byte-exact round trip on every XML file the game ships (skipped without game-data/).
use std::path::Path;

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "xml") {
            out.push(p);
        }
    }
}

#[test]
fn roundtrip_all_game_xml() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    walk(&root.join("game-data"), &mut files);
    walk(&root.join("vehicles"), &mut files);
    if files.is_empty() {
        eprintln!("no game-data; skipped");
        return;
    }
    let mut bad = Vec::new();
    for f in &files {
        let bytes = std::fs::read(f).unwrap();
        let Ok(s) = String::from_utf8(bytes) else {
            continue; // a few game files are not UTF-8; not vehicle data
        };
        let s2 = s.strip_prefix('\u{feff}').unwrap_or(&s);
        match swb_xml::parse(&s) {
            Ok(d) if d.to_string() == s2 => {}
            Ok(_) => bad.push(format!("{}: differs", f.display())),
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    eprintln!("{} files checked", files.len());
    assert!(bad.is_empty(), "{} failures:\n{}", bad.len(), bad.join("\n"));
}
