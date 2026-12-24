//! Build service: compiles a project's SWBL straight from the store.
//!
//! Every `.swbl` / `.swmc` file is an entry; each is compiled on its own with the project's files
//! as a virtual file system, and `.lua` files get a syntax check. A compiled entry is cached with
//! the sha-256 of every file it read (and of files it looked for but did not find), so a change
//! recompiles only the entries that depend on it. Outputs are game XML laid out like the game's
//! data folder: `vehicles/<name>.xml`, `microprocessors/<name>.xml`. A folder with a
//! `playlist.xml` is an addon: its files are published as they are, under
//! `missions/<folder>/`, the folder named by the playlist's `folder_path`.

use serde::Serialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use swb_catalog::Catalog;
use swb_store::Store;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Diagnostic {
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    pub severity: &'static str,
    pub message: String,
}

impl Diagnostic {
    fn at_start(path: &str, severity: &'static str, message: String) -> Self {
        Diagnostic { path: path.into(), line: 1, col: 1, end_line: 1, end_col: 1, severity, message }
    }

    fn from_swbl(d: &swbl::syntax::Diag, entry: &str) -> Self {
        let severity = if d.warning { "warning" } else { "error" };
        let Some(src) = &d.src else { return Diagnostic::at_start(entry, severity, d.msg.clone()) };
        let (line, col) = src.line_col(d.span.start);
        let (end_line, end_col) = src.line_col(d.span.end.max(d.span.start + 1));
        Diagnostic { path: src.path.clone(), line, col, end_line, end_col, severity, message: d.msg.clone() }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Artifact {
    /// "vehicle" | "microcontroller" | "addon"
    pub kind: &'static str,
    pub name: String,
    /// Output path: vehicles/<name>.xml, microprocessors/<name>.xml or missions/<folder>/<file>
    pub path: String,
    /// Entry file that produced it.
    pub source: String,
    #[serde(skip)]
    pub xml: Arc<String>,
}

/// The result of compiling one entry (or checking one Lua file).
#[derive(Debug)]
struct Unit {
    toolchain: String,
    /// Every path read or looked for, with the sha it had (None = missing).
    inputs: Vec<(String, Option<String>)>,
    diagnostics: Vec<Diagnostic>,
    outputs: Vec<Artifact>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnitReport {
    pub entry: String,
    pub ok: bool,
    pub cached: bool,
    /// Files this entry depends on (itself included).
    pub inputs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub ok: bool,
    pub compiled: usize,
    pub cached: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub units: Vec<UnitReport>,
    pub artifacts: Vec<Artifact>,
}

/// Project files as the compiler sees them: a revision's tree, optionally overlaid with unsaved
/// texts (the web editor's buffers).
pub struct Snapshot {
    pub project: String,
    pub revision: i64,
    pub shas: BTreeMap<String, String>,
    pub overlay: HashMap<String, String>,
}

impl Snapshot {
    pub fn load(store: &Store, project: &str, revision: Option<i64>, overlay: HashMap<String, String>) -> swb_store::Result<Snapshot> {
        let revision = match revision {
            Some(r) => r,
            None => store.project(project)?.head,
        };
        let shas = store.files(project, Some(revision))?.into_iter().map(|f| (f.path, f.sha256)).collect();
        Ok(Snapshot { project: project.into(), revision, shas, overlay })
    }

    fn sha(&self, path: &str) -> Option<String> {
        match self.overlay.get(path) {
            Some(t) => Some(swb_store::sha256(t.as_bytes())),
            None => self.shas.get(path).cloned(),
        }
    }

    fn paths(&self) -> Vec<String> {
        let mut v: Vec<String> = self.shas.keys().chain(self.overlay.keys()).cloned().collect();
        v.sort();
        v.dedup();
        v
    }
}

/// `swbl::Files` over a snapshot; records what was asked for.
struct SnapFiles<'a> {
    snap: &'a Snapshot,
    store: &'a Store,
    texts: &'a RefCell<HashMap<String, Arc<String>>>,
    asked: RefCell<Vec<(String, Option<String>)>>,
}

impl SnapFiles<'_> {
    fn text(&self, path: &str) -> Result<Arc<String>, String> {
        if let Some(t) = self.snap.overlay.get(path) {
            return Ok(Arc::new(t.clone()));
        }
        if let Some(t) = self.texts.borrow().get(path) {
            return Ok(t.clone());
        }
        let sha = self.snap.shas.get(path).ok_or("no such file in the project")?;
        let bytes = self.store.blob(sha).map_err(|e| e.to_string())?;
        let t = Arc::new(String::from_utf8(bytes).map_err(|_| "not UTF-8 text".to_string())?);
        self.texts.borrow_mut().insert(path.to_string(), t.clone());
        Ok(t)
    }
}

impl swbl::Files for SnapFiles<'_> {
    fn read(&self, path: &str) -> Result<String, String> {
        let sha = self.snap.sha(path);
        {
            let mut a = self.asked.borrow_mut();
            if !a.iter().any(|(p, _)| p == path) {
                a.push((path.to_string(), sha));
            }
        }
        if path.starts_with("..") || path.starts_with('/') {
            return Err("outside the project".into());
        }
        self.text(path).map(|t| (*t).clone())
    }
}

pub fn is_entry(path: &str) -> bool {
    path.ends_with(".swbl") || path.ends_with(".swmc")
}

/// The addon folders of a project: every folder ("" for the project root) holding a
/// `playlist.xml`.
pub fn addon_dirs(paths: &[String]) -> Vec<String> {
    paths.iter().filter_map(|p| if p == "playlist.xml" { Some(String::new()) } else { p.strip_suffix("/playlist.xml").map(|d| format!("{d}/")) }).collect()
}

/// The game's folder for an addon: `<x>` of the playlist's `folder_path="data/missions/<x>"`.
pub fn addon_folder(playlist: &str) -> Result<String, String> {
    let fp = playlist.split_once("folder_path=\"").and_then(|(_, r)| r.split_once('"')).map(|(v, _)| v).ok_or("playlist.xml has no folder_path")?;
    let name = fp.strip_prefix("data/missions/").ok_or_else(|| format!("folder_path `{fp}` is not under data/missions/"))?;
    if name.is_empty() || safe_name(name) != name {
        return Err(format!("folder_path `{fp}`: the folder name may hold letters, digits, `_` and `-` only"));
    }
    Ok(name.to_string())
}

fn in_addon(path: &str, addons: &[String]) -> bool {
    addons.iter().any(|d| path.starts_with(d.as_str()))
}

pub fn safe_name(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    if s.is_empty() { "unnamed".into() } else { s }
}

pub struct Builder {
    pub toolchain: String,
    cache: Mutex<HashMap<(String, String), Arc<Unit>>>,
}

impl Builder {
    pub fn new(cat: &Catalog) -> Builder {
        let cat_id = serde_json::to_vec(cat).map(|b| swb_store::sha256(&b)).unwrap_or_default();
        // The running binary stands for the compiler version: any rebuild of the suite
        // invalidates cached units and stored builds.
        let exe_id = std::env::current_exe().and_then(std::fs::read).map(|b| swb_store::sha256(&b)).unwrap_or_default();
        let short = |s: &str| s[..s.len().min(12)].to_string();
        Builder {
            toolchain: format!("swbl {} build {} catalog {}", env!("CARGO_PKG_VERSION"), short(&exe_id), short(&cat_id)),
            cache: Default::default(),
        }
    }

    /// Moves a project's cached units to its new name.
    pub fn rename(&self, from: &str, to: &str) {
        let mut c = self.cache.lock().unwrap();
        let keys: Vec<_> = c.keys().filter(|(p, _)| p == from).cloned().collect();
        for k in keys {
            if let Some(u) = c.remove(&k) {
                c.insert((to.to_string(), k.1), u);
            }
        }
    }

    /// Forgets a project's cached units (after delete).
    pub fn forget(&self, project: &str) {
        self.cache.lock().unwrap().retain(|(p, _), _| p != project);
    }

    /// Compiles `only` (default: every entry, and every Lua file) of the snapshot.
    pub fn run(&self, store: &Store, cat: &Catalog, snap: &Snapshot, only: Option<&[String]>) -> Report {
        let texts = RefCell::new(HashMap::new());
        let paths = snap.paths();
        let addons = addon_dirs(&paths);
        let selected: Vec<&String> = paths
            .iter()
            .filter(|p| (is_entry(p) || p.ends_with(".lua")) && !in_addon(p, &addons))
            .filter(|p| only.is_none_or(|o| o.iter().any(|x| x == *p)))
            .collect();
        let mut report = Report { ok: true, compiled: 0, cached: 0, diagnostics: vec![], units: vec![], artifacts: vec![] };
        let mut produced: BTreeMap<String, String> = BTreeMap::new();
        for path in selected {
            let key = (snap.project.clone(), path.clone());
            let hit = self.cache.lock().unwrap().get(&key).cloned().filter(|u| u.toolchain == self.toolchain && u.inputs.iter().all(|(p, s)| snap.sha(p) == *s));
            let (unit, cached) = match hit {
                Some(u) => (u, true),
                None => {
                    let u = Arc::new(self.compile(store, cat, snap, &texts, path));
                    self.cache.lock().unwrap().insert(key, u.clone());
                    (u, false)
                }
            };
            if cached {
                report.cached += 1;
            } else {
                report.compiled += 1;
            }
            let mut diags = unit.diagnostics.clone();
            for a in &unit.outputs {
                if let Some(other) = produced.get(&a.path) {
                    diags.push(Diagnostic::at_start(path, "error", format!("{} `{}` is also built by {other}; output names must be unique", a.kind, a.name)));
                    continue;
                }
                produced.insert(a.path.clone(), path.clone());
                report.artifacts.push(a.clone());
            }
            let ok = !diags.iter().any(|d| d.severity == "error");
            report.ok &= ok;
            report.units.push(UnitReport { entry: path.clone(), ok, cached, inputs: unit.inputs.iter().filter(|(_, s)| s.is_some()).map(|(p, _)| p.clone()).collect() });
            for d in diags {
                if !report.diagnostics.contains(&d) {
                    report.diagnostics.push(d);
                }
            }
        }
        for dir in &addons {
            let unit = self.addon(store, snap, &texts, dir, &paths);
            let entry = format!("{dir}playlist.xml");
            let mut diags = unit.diagnostics;
            for a in unit.outputs {
                if let Some(other) = produced.get(&a.path) {
                    diags.push(Diagnostic::at_start(&entry, "error", format!("{} is also built by {other}", a.path)));
                    continue;
                }
                produced.insert(a.path.clone(), entry.clone());
                report.artifacts.push(a);
            }
            let ok = !diags.iter().any(|d| d.severity == "error");
            report.ok &= ok;
            report.compiled += 1;
            report.units.push(UnitReport { entry, ok, cached: false, inputs: unit.inputs.iter().map(|(p, _)| p.clone()).collect() });
            report.diagnostics.extend(diags);
        }
        report
    }

    /// Publishes an addon folder's files under `missions/<folder>/`; its Lua gets a syntax check
    /// (an addon script has no 4096-character limit).
    fn addon(&self, store: &Store, snap: &Snapshot, texts: &RefCell<HashMap<String, Arc<String>>>, dir: &str, paths: &[String]) -> Unit {
        let files = SnapFiles { snap, store, texts, asked: Default::default() };
        let mut unit = Unit { toolchain: self.toolchain.clone(), inputs: vec![], diagnostics: vec![], outputs: vec![] };
        let entry = format!("{dir}playlist.xml");
        let folder = match swbl::Files::read(&files, &entry).and_then(|t| addon_folder(&t)) {
            Ok(f) => f,
            Err(e) => {
                unit.diagnostics.push(Diagnostic::at_start(&entry, "error", e));
                return unit;
            }
        };
        for path in paths.iter().filter(|p| p.starts_with(dir)) {
            let rel = &path[dir.len()..];
            // A nested addon publishes its own files.
            if addon_dirs(paths).iter().any(|d| d.len() > dir.len() && path.starts_with(d.as_str())) {
                continue;
            }
            match swbl::Files::read(&files, path) {
                Ok(text) => {
                    if path.ends_with(".lua") {
                        if let Err((line, msg)) = swb_logic::lua::check_syntax(&text) {
                            unit.diagnostics.push(Diagnostic { path: path.clone(), line, col: 1, end_line: line, end_col: 1, severity: "error", message: msg });
                        }
                    }
                    unit.outputs.push(Artifact { kind: "addon", name: folder.clone(), path: format!("missions/{folder}/{rel}"), source: entry.clone(), xml: Arc::new(text) });
                }
                Err(e) => unit.diagnostics.push(Diagnostic::at_start(path, "error", e)),
            }
        }
        unit.inputs = files.asked.into_inner();
        unit
    }

    fn compile(&self, store: &Store, cat: &Catalog, snap: &Snapshot, texts: &RefCell<HashMap<String, Arc<String>>>, path: &str) -> Unit {
        let files = SnapFiles { snap, store, texts, asked: Default::default() };
        let mut unit = Unit { toolchain: self.toolchain.clone(), inputs: vec![], diagnostics: vec![], outputs: vec![] };
        if path.ends_with(".lua") {
            match swbl::Files::read(&files, path) {
                Ok(code) => {
                    if let Err((line, msg)) = swb_logic::lua::check_syntax(&code) {
                        unit.diagnostics.push(Diagnostic { path: path.into(), line, col: 1, end_line: line, end_col: 1, severity: "error", message: msg });
                    }
                    if code.len() > 4096 {
                        unit.diagnostics.push(Diagnostic::at_start(path, "warning", format!("script is {} characters; the game allows 4096", code.len())));
                    }
                }
                Err(e) => unit.diagnostics.push(Diagnostic::at_start(path, "error", e)),
            }
            unit.inputs = files.asked.into_inner();
            return unit;
        }
        match swbl::compile_with(&files, path, cat) {
            Ok(out) => {
                unit.diagnostics.extend(out.warnings.iter().map(|d| Diagnostic::from_swbl(d, path)));
                for (name, v) in &out.vehicles {
                    unit.outputs.push(Artifact {
                        kind: "vehicle",
                        name: name.clone(),
                        path: format!("vehicles/{}.xml", safe_name(name)),
                        source: path.into(),
                        xml: Arc::new(v.to_xml()),
                    });
                }
                for (name, m) in &out.microcontrollers {
                    unit.outputs.push(Artifact {
                        kind: "microcontroller",
                        name: name.clone(),
                        path: format!("microprocessors/{}.xml", safe_name(name)),
                        source: path.into(),
                        xml: Arc::new(m.to_xml()),
                    });
                }
            }
            Err(d) => unit.diagnostics.push(Diagnostic::from_swbl(&d, path)),
        }
        unit.inputs = files.asked.into_inner();
        unit
    }
}
