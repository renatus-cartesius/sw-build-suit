//! SWBL: the Stormworks build language.
//!
//! `.swbl` files describe vehicles, `.swmc` files microcontrollers (either kind may hold both).

pub mod compile;
pub mod decompile;
pub mod eval;
pub mod mcc;
pub mod syntax;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use swb_catalog::Catalog;
use swb_vehicle::{Microcontroller, Vehicle};
use syntax::{Diag, Item, Source};

#[derive(Debug, Default)]
pub struct Output {
    pub vehicles: Vec<(String, Vehicle)>,
    pub microcontrollers: Vec<(String, Microcontroller)>,
    pub warnings: Vec<Diag>,
}

/// Compiles a file and everything it imports.
pub fn compile_file(path: &Path, cat: &Catalog) -> Result<Output, Diag> {
    let mut out = Output::default();
    let mut mcs: HashMap<String, Microcontroller> = HashMap::new();
    let mut seen = vec![];
    compile_into(path, cat, &mut out, &mut mcs, &mut seen, None, true)?;
    Ok(out)
}

pub fn compile_str(name: &str, text: &str, dir: &Path, cat: &Catalog) -> Result<Output, Diag> {
    let mut out = Output::default();
    let mut mcs = HashMap::new();
    let src = Rc::new(Source { path: name.into(), text: text.into() });
    compile_src(src, dir, cat, &mut out, &mut mcs, &mut vec![], None, true)?;
    Ok(out)
}

fn compile_into(
    path: &Path,
    cat: &Catalog,
    out: &mut Output,
    mcs: &mut HashMap<String, Microcontroller>,
    seen: &mut Vec<PathBuf>,
    alias: Option<&str>,
    top: bool,
) -> Result<(), Diag> {
    let canon = path.canonicalize().unwrap_or(path.to_path_buf());
    if seen.contains(&canon) {
        return Ok(());
    }
    seen.push(canon);
    let text = std::fs::read_to_string(path).map_err(|e| Diag { src: None, span: Default::default(), msg: format!("cannot read {}: {e}", path.display()), warning: false })?;
    let src = Rc::new(Source { path: path.display().to_string(), text });
    let dir = path.parent().unwrap_or(Path::new("."));
    compile_src(src, dir, cat, out, mcs, seen, alias, top)
}

#[allow(clippy::too_many_arguments)]
fn compile_src(
    src: Rc<Source>,
    dir: &Path,
    cat: &Catalog,
    out: &mut Output,
    mcs: &mut HashMap<String, Microcontroller>,
    seen: &mut Vec<PathBuf>,
    alias: Option<&str>,
    top: bool,
) -> Result<(), Diag> {
    let items = syntax::parse(src.clone())?;
    for item in &items {
        match item {
            Item::Import { path, alias: a, span } => {
                let p = dir.join(path);
                if !p.exists() {
                    return Err(Diag::new(&src, *span, format!("cannot find {}", p.display())));
                }
                if p.extension().is_some_and(|x| x == "xml") {
                    let Some(alias) = a else { return Err(Diag::new(&src, *span, "a microcontroller XML import needs `as name`")) };
                    let m = Microcontroller::load(&p).map_err(|e| Diag::new(&src, *span, format!("cannot load {}: {e:#}", p.display())))?;
                    mcs.insert(alias.clone(), m);
                    continue;
                }
                compile_into(&p, cat, out, mcs, seen, a.as_deref(), false)?;
            }
            Item::Mc { name, width, length, body, .. } => {
                let env = eval::Env::new();
                let w = eval::num(&src, &env, width)?;
                let l = eval::num(&src, &env, length)?;
                if !(1.0..=8.0).contains(&w) || !(1.0..=8.0).contains(&l) {
                    return Err(Diag::new(&src, width.span, "microcontroller size is 1..8 x 1..8"));
                }
                let mc = mcc::McCompiler::new(src.clone(), dir, name, w as i32, l as i32).compile(body)?;
                let key = alias.map(|a| a.to_string()).unwrap_or_else(|| compile::node_key(name));
                mcs.insert(key.clone(), mc.clone());
                if key != compile::node_key(name) {
                    mcs.insert(compile::node_key(name), mc.clone());
                }
                if top {
                    out.microcontrollers.push((name.clone(), mc));
                }
            }
            Item::Vehicle { name, body, .. } => {
                let (mut v, warnings) = compile::VehicleCompiler::new(cat, src.clone(), mcs).compile(body)?;
                v.authors = swb_xml::Element::new("authors");
                out.warnings.extend(warnings);
                if top {
                    out.vehicles.push((name.clone(), v));
                }
            }
        }
    }
    Ok(())
}
