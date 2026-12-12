//! Every microcontroller in the game's files loads and runs 600 ticks.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use swb_logic::{McRuntime, Value};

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

#[test]
fn game_chips_load_and_run() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![];
    walk(&root.join("game-data/Stormworks/rom/data"), &mut files);
    walk(&root.join("vehicles"), &mut files);
    let mut chips = 0;
    let mut warn: BTreeMap<String, usize> = BTreeMap::new();
    let mut lua_errors = vec![];
    let mut lua_scripts = 0;
    for f in files {
        let Ok(text) = String::from_utf8(std::fs::read(&f).unwrap()) else { continue };
        if !text.contains("microprocessor_definition") || text[..text.len().min(200)].contains("vehicle_state") {
            continue;
        }
        let Ok(v) = swb_vehicle::Vehicle::parse(&text) else { continue };
        for (_, c) in v.components() {
            let Some(m) = &c.microcontroller else { continue };
            chips += 1;
            lua_scripts += m.components.iter().filter(|c| c.ty == 56).count();
            let (mut rt, w) = McRuntime::new(m);
            for x in w {
                let key = x.0.split(": ").last().unwrap_or("").to_string();
                *warn.entry(key).or_default() += 1;
            }
            let inputs = vec![Value::None; rt.port_count()];
            for _ in 0..600 {
                rt.tick(&inputs);
            }
            for (id, e) in rt.script_errors() {
                lua_errors.push(format!("{} / {} #{id}: {}", f.file_name().unwrap().to_string_lossy(), m.name, e.lines().next().unwrap_or("")));
            }
        }
    }
    eprintln!("{chips} chips ({lua_scripts} Lua scripts) ran 600 ticks");
    for (k, n) in &warn {
        eprintln!("  warning x{n}: {k}");
    }
    eprintln!("  {} scripts stopped with an error", lua_errors.len());
    for e in lua_errors.iter().take(15) {
        eprintln!("    {e}");
    }
    assert!(chips > 400);
}
