//! SWBL: the Stormworks build language.
//!
//! `.swbl` files describe vehicles, `.swmc` files microcontrollers (either kind may hold both).

pub mod compile;
pub mod decompile;
pub mod eval;
pub mod mcc;
pub mod pipes;
pub mod shape;
pub mod syntax;

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use swb_catalog::Catalog;
use swb_vehicle::{Microcontroller, Vehicle};
use syntax::{Diag, Item, Source};

#[derive(Debug, Default)]
pub struct Output {
    pub vehicles: Vec<(String, Vehicle)>,
    pub microcontrollers: Vec<(String, Microcontroller)>,
    pub warnings: Vec<Diag>,
    /// Every file read while compiling (normalized paths), the entry file first.
    pub inputs: Vec<String>,
}

/// Where sources come from: the file system, or a project held in memory (the server).
pub trait Files {
    fn read(&self, path: &str) -> Result<String, String>;
}

/// Reads from the file system.
pub struct Fs;

impl Files for Fs {
    fn read(&self, path: &str) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }
}

/// Files held in memory, keyed by normalized relative paths (`dir/file.swbl`).
#[derive(Debug, Default, Clone)]
pub struct MemFiles(pub HashMap<String, String>);

impl Files for MemFiles {
    fn read(&self, path: &str) -> Result<String, String> {
        if path.starts_with("../") || path == ".." || path.starts_with('/') {
            return Err("outside the project".into());
        }
        self.0.get(path).cloned().ok_or_else(|| "no such file".into())
    }
}

/// Lexical normalization: `a/./b/../c` -> `a/c`, separators become `/`.
pub fn normalize(path: &Path) -> String {
    use std::path::Component;
    let mut parts: Vec<String> = vec![];
    let mut abs = false;
    for c in path.components() {
        match c {
            Component::RootDir | Component::Prefix(_) => abs = true,
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.last().is_some_and(|p| p != "..") {
                    parts.pop();
                } else if !abs {
                    parts.push("..".into());
                }
            }
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
        }
    }
    let j = parts.join("/");
    if abs { format!("/{j}") } else if j.is_empty() { ".".into() } else { j }
}

/// Records what was read, for dependency tracking.
pub(crate) struct Tracker<'a> {
    pub files: &'a dyn Files,
    pub read: std::cell::RefCell<Vec<String>>,
}

impl Tracker<'_> {
    pub fn read(&self, path: &Path) -> Result<(String, String), String> {
        let key = normalize(path);
        let text = self.files.read(&key)?;
        let mut r = self.read.borrow_mut();
        if !r.contains(&key) {
            r.push(key.clone());
        }
        Ok((key, text))
    }
}

/// Compiles a file and everything it imports.
pub fn compile_file(path: &Path, cat: &Catalog) -> Result<Output, Diag> {
    compile_with(&Fs, &normalize(path), cat)
}

/// Compiles `path` (normalized, as `Files` knows it) and everything it imports.
pub fn compile_with(files: &dyn Files, path: &str, cat: &Catalog) -> Result<Output, Diag> {
    let t = Tracker { files, read: Default::default() };
    let mut out = Output::default();
    let mut mcs: HashMap<String, Microcontroller> = HashMap::new();
    let mut seen = vec![];
    let r = compile_into(Path::new(path), cat, &t, &mut out, &mut mcs, &mut seen, None, true);
    out.inputs = t.read.into_inner();
    r.map(|_| out)
}

/// Like [`compile_with`], but also returns the inputs read when compilation fails.
pub fn compile_tracked(files: &dyn Files, path: &str, cat: &Catalog) -> (Result<Output, Diag>, Vec<String>) {
    let t = Tracker { files, read: Default::default() };
    let mut out = Output::default();
    let mut mcs: HashMap<String, Microcontroller> = HashMap::new();
    let mut seen = vec![];
    let r = compile_into(Path::new(path), cat, &t, &mut out, &mut mcs, &mut seen, None, true);
    let inputs = t.read.into_inner();
    out.inputs = inputs.clone();
    (r.map(|_| out), inputs)
}

pub fn compile_str(name: &str, text: &str, dir: &Path, cat: &Catalog) -> Result<Output, Diag> {
    let t = Tracker { files: &Fs, read: Default::default() };
    let mut out = Output::default();
    let mut mcs = HashMap::new();
    let src = Rc::new(Source { path: name.into(), text: text.into() });
    compile_src(src, dir, cat, &t, &mut out, &mut mcs, &mut vec![], None, true)?;
    out.inputs = t.read.into_inner();
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn compile_into(
    path: &Path,
    cat: &Catalog,
    t: &Tracker,
    out: &mut Output,
    mcs: &mut HashMap<String, Microcontroller>,
    seen: &mut Vec<String>,
    alias: Option<&str>,
    top: bool,
) -> Result<(), Diag> {
    let key = normalize(path);
    if seen.contains(&key) {
        return Ok(());
    }
    seen.push(key);
    let (key, text) = t.read(path).map_err(|e| Diag { src: None, span: Default::default(), msg: format!("cannot read {}: {e}", path.display()), warning: false })?;
    let src = Rc::new(Source { path: key.clone(), text });
    let dir = Path::new(&key).parent().map(Path::to_path_buf).unwrap_or_default();
    compile_src(src, &dir, cat, t, out, mcs, seen, alias, top)
}

#[allow(clippy::too_many_arguments)]
fn compile_src(
    src: Rc<Source>,
    dir: &Path,
    cat: &Catalog,
    t: &Tracker,
    out: &mut Output,
    mcs: &mut HashMap<String, Microcontroller>,
    seen: &mut Vec<String>,
    alias: Option<&str>,
    top: bool,
) -> Result<(), Diag> {
    let items = syntax::parse(src.clone())?;
    for item in &items {
        match item {
            Item::Import { path, alias: a, span } => {
                let p = dir.join(path);
                if p.extension().is_some_and(|x| x == "xml") {
                    let Some(alias) = a else { return Err(Diag::new(&src, *span, "a microcontroller XML import needs `as name`")) };
                    let (_, text) = t.read(&p).map_err(|e| Diag::new(&src, *span, format!("cannot read {}: {e}", normalize(&p))))?;
                    let m = Microcontroller::parse(&text).map_err(|e| Diag::new(&src, *span, format!("cannot load {}: {e:#}", normalize(&p))))?;
                    mcs.insert(alias.clone(), m);
                    continue;
                }
                if let Err(e) = t.files.read(&normalize(&p)) {
                    return Err(Diag::new(&src, *span, format!("cannot read {}: {e}", normalize(&p))));
                }
                compile_into(&p, cat, t, out, mcs, seen, a.as_deref(), false)?;
            }
            Item::Graph(mc) => {
                let key = alias.map(str::to_owned).unwrap_or_else(|| compile::node_key(&mc.name));
                mcs.insert(key, (**mc).clone());
                if top {
                    out.microcontrollers.push((mc.name.clone(), (**mc).clone()));
                }
            }
            Item::Mc { name, width, length, body, .. } => {
                let env = eval::Env::new();
                let w = eval::num(&src, &env, width)?;
                let l = eval::num(&src, &env, length)?;
                if !(1.0..=6.0).contains(&w) || !(1.0..=6.0).contains(&l) {
                    // The game cuts a larger chip down to 6 x 6 and loses the ports beyond it.
                    return Err(Diag::new(&src, width.span, "microcontroller size is 1..6 x 1..6 (the game cuts larger chips to 6 x 6)"));
                }
                let mc = mcc::McCompiler::new(src.clone(), dir, t, name, w as i32, l as i32).compile(body)?;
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
