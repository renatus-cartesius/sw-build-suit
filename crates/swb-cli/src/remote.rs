//! Talking to a swb server: projects, and syncing a local project directory.
//!
//! A synced directory keeps `.swb/state.json`: the project name and, per file, the sha-256 both
//! sides agreed on at the last sync. That base makes push and pull safe in both directions:
//! a push never overwrites a change made in the web UI (the server answers 409), and a pull never
//! overwrites a local edit that was not pushed.

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Remote {
    base: String,
    agent: ureq::Agent,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct State {
    pub project: String,
    pub server: String,
    /// path -> sha256 both sides had at the last sync
    pub files: BTreeMap<String, String>,
}

fn sha256(d: &[u8]) -> String {
    swb_store::sha256(d)
}

impl Remote {
    pub fn new(base: &str) -> Remote {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        Remote { base: base.trim_end_matches('/').to_string(), agent }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn check(&self, mut r: ureq::http::Response<ureq::Body>, what: &str) -> Result<ureq::http::Response<ureq::Body>> {
        let s = r.status();
        if s.is_success() {
            return Ok(r);
        }
        let body = r.body_mut().read_to_string().unwrap_or_default();
        let msg = serde_json::from_str::<J>(&body).ok().and_then(|j| j["error"].as_str().map(String::from)).unwrap_or(body);
        bail!("{what}: {} {}", s.as_u16(), msg)
    }

    pub fn get_json(&self, path: &str) -> Result<J> {
        let r = self.agent.get(&self.url(path)).header("x-swb-source", "cli").call().with_context(|| format!("cannot reach {}", self.base))?;
        Ok(self.check(r, path)?.body_mut().read_json()?)
    }

    /// GET returning None on 404.
    pub fn try_get_json(&self, path: &str) -> Result<Option<J>> {
        let r = self.agent.get(&self.url(path)).call().with_context(|| format!("cannot reach {}", self.base))?;
        if r.status().as_u16() == 404 {
            return Ok(None);
        }
        Ok(Some(self.check(r, path)?.body_mut().read_json()?))
    }

    pub fn get_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let r = self.agent.get(&self.url(path)).call().with_context(|| format!("cannot reach {}", self.base))?;
        Ok(self.check(r, path)?.body_mut().with_config().limit(256 << 20).read_to_vec()?)
    }

    pub fn send_json(&self, method: &str, path: &str, body: &J) -> Result<J> {
        let req = match method {
            "POST" => self.agent.post(&self.url(path)),
            "PUT" => self.agent.put(&self.url(path)),
            _ => bail!("method {method}"),
        };
        let r = req.header("x-swb-source", "cli").send_json(body).with_context(|| format!("cannot reach {}", self.base))?;
        Ok(self.check(r, path)?.body_mut().read_json()?)
    }

    pub fn delete(&self, path: &str) -> Result<J> {
        let r = self.agent.delete(&self.url(path)).header("x-swb-source", "cli").call().with_context(|| format!("cannot reach {}", self.base))?;
        Ok(self.check(r, path)?.body_mut().read_json()?)
    }

    pub fn post_bytes(&self, path: &str, data: &[u8]) -> Result<J> {
        let r = self.agent.post(&self.url(path)).header("x-swb-source", "cli").send(data).with_context(|| format!("cannot reach {}", self.base))?;
        Ok(self.check(r, path)?.body_mut().read_json()?)
    }

    pub fn ensure_project(&self, name: &str) -> Result<bool> {
        if self.try_get_json(&format!("/api/projects/{name}"))?.is_some() {
            return Ok(false);
        }
        self.send_json("POST", "/api/projects", &json!({"name": name}))?;
        Ok(true)
    }
}

/// Files of a project directory (relative `/` paths), skipping hidden entries, `*.server`
/// conflict copies, and top-level `target` and `out`.
pub fn scan(dir: &Path) -> Result<BTreeMap<String, PathBuf>> {
    fn walk(root: &Path, d: &Path, out: &mut BTreeMap<String, PathBuf>) -> Result<()> {
        for e in std::fs::read_dir(d).with_context(|| format!("reading {}", d.display()))? {
            let e = e?;
            let name = e.file_name().to_string_lossy().to_string();
            // Hidden files, build output, and conflict copies left by `swb pull` stay local.
            if name.starts_with('.') || name.ends_with(".server") || ((name == "target" || name == "out") && d == root) {
                continue;
            }
            let p = e.path();
            let ft = e.file_type()?;
            if ft.is_dir() {
                walk(root, &p, out)?;
            } else if ft.is_file() {
                let rel = p.strip_prefix(root).unwrap().components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/");
                out.insert(rel, p);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

fn state_path(dir: &Path) -> PathBuf {
    dir.join(".swb/state.json")
}

pub fn load_state(dir: &Path) -> State {
    std::fs::read_to_string(state_path(dir)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_state(dir: &Path, s: &State) -> Result<()> {
    std::fs::create_dir_all(dir.join(".swb"))?;
    std::fs::write(state_path(dir), serde_json::to_string_pretty(s)?)?;
    Ok(())
}

/// Project name: given, else from the sync state, else `name = "..."` in swb.toml, else the directory name.
pub fn project_name(dir: &Path, given: Option<String>) -> String {
    if let Some(g) = given {
        return g;
    }
    let st = load_state(dir);
    if !st.project.is_empty() {
        return st.project;
    }
    if let Ok(t) = std::fs::read_to_string(dir.join("swb.toml")) {
        for line in t.lines() {
            if let Some(v) = line.trim().strip_prefix("name").map(|r| r.trim_start()).and_then(|r| r.strip_prefix('=')) {
                let v = v.trim().trim_matches('"');
                if !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }
    let n = dir.canonicalize().ok().and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string())).unwrap_or_else(|| "project".into());
    n.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect()
}

fn server_files(r: &Remote, project: &str) -> Result<BTreeMap<String, String>> {
    let j = r.get_json(&format!("/api/projects/{project}/files"))?;
    Ok(j["files"].as_array().ok_or_else(|| anyhow!("bad files reply"))?.iter().map(|f| (f["path"].as_str().unwrap_or("").to_string(), f["sha256"].as_str().unwrap_or("").to_string())).collect())
}

fn encode_path(p: &str) -> String {
    p.split('/').map(|s| s.replace(' ', "%20")).collect::<Vec<_>>().join("/")
}

pub struct PushReport {
    pub uploaded: usize,
    pub deleted: usize,
    pub revision: Option<i64>,
}

/// Uploads local changes as one revision.
pub fn push(r: &Remote, dir: &Path, project: &str, message: &str) -> Result<PushReport> {
    // Check the directory before touching the server, so a typo does not create a project.
    if !dir.is_dir() {
        bail!("{} is not a project directory", dir.display());
    }
    let created = r.ensure_project(project)?;
    if created {
        eprintln!("created project {project}");
    }
    let mut state = load_state(dir);
    if state.project != project {
        state = State { project: project.into(), server: r.base.clone(), files: BTreeMap::new() };
    }
    let local_paths = scan(dir)?;
    let mut local: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
    for (p, fp) in &local_paths {
        let d = std::fs::read(fp)?;
        local.insert(p.clone(), (sha256(&d), d));
    }
    let plan = r.send_json(
        "POST",
        &format!("/api/projects/{project}/sync"),
        &json!({"files": local.iter().map(|(p, (s, _))| (p.clone(), s.clone())).collect::<BTreeMap<_, _>>()}),
    )?;
    let upload: Vec<String> = plan["upload"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let only_server: Vec<String> = plan["only_server"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut changes = vec![];
    for p in &upload {
        let (_, data) = &local[p];
        let expect = match (state.files.get(p), created) {
            (Some(base), _) => json!(base),
            (None, true) if p == "swb.toml" => J::Null,
            (None, _) => json!("absent"),
        };
        let mut c = match std::str::from_utf8(data) {
            Ok(t) => json!({"op": "put", "path": p, "text": t}),
            Err(_) => json!({"op": "put", "path": p, "base64": base64::engine::general_purpose::STANDARD.encode(data)}),
        };
        if !expect.is_null() {
            c["expect"] = expect;
        }
        changes.push(c);
    }
    // Deleted locally since the last sync (and unchanged on the server).
    let mut deleted = 0;
    for p in &only_server {
        if let Some(base) = state.files.get(p) {
            changes.push(json!({"op": "delete", "path": p, "expect": base}));
            deleted += 1;
        }
    }
    let mut report = PushReport { uploaded: upload.len(), deleted, revision: None };
    if !changes.is_empty() {
        let res = r.send_json("POST", &format!("/api/projects/{project}/commit"), &json!({"message": message, "changes": changes}));
        match res {
            Ok(j) => report.revision = j["revision"]["id"].as_i64(),
            Err(e) if e.to_string().contains(" 409 ") => {
                bail!("{e}\nthe file changed on the server since your last sync: run `swb pull` first")
            }
            Err(e) => return Err(e),
        }
    }
    // Base = files now identical on both sides.
    let server = server_files(r, project)?;
    state.files = local.iter().filter(|(p, (s, _))| server.get(*p) == Some(s)).map(|(p, (s, _))| (p.clone(), s.clone())).collect();
    state.server = r.base.clone();
    save_state(dir, &state)?;
    Ok(report)
}

#[derive(Default)]
pub struct PullReport {
    pub written: Vec<String>,
    pub removed: Vec<String>,
    pub conflicts: Vec<String>,
    pub kept_local: Vec<String>,
}

/// Downloads server changes; local edits are never overwritten (conflicts are written as
/// `<file>.server` next to them).
pub fn pull(r: &Remote, dir: &Path, project: &str) -> Result<PullReport> {
    let server = server_files(r, project)?;
    let mut state = load_state(dir);
    if state.project != project {
        state = State { project: project.into(), server: r.base.clone(), files: BTreeMap::new() };
    }
    std::fs::create_dir_all(dir)?;
    let local_paths = scan(dir)?;
    let local: BTreeMap<String, String> =
        local_paths.iter().map(|(p, fp)| Ok((p.clone(), sha256(&std::fs::read(fp)?)))).collect::<Result<_>>()?;
    let mut rep = PullReport::default();
    let fetch = |p: &str| r.get_bytes(&format!("/api/projects/{project}/files/{}", encode_path(p)));
    for (p, ssha) in &server {
        let base = state.files.get(p);
        match local.get(p) {
            Some(l) if l == ssha => {}
            None if base.is_some() => rep.kept_local.push(format!("{p} (deleted locally)")),
            None => {
                let target = dir.join(p);
                std::fs::create_dir_all(target.parent().unwrap())?;
                std::fs::write(&target, fetch(p)?)?;
                rep.written.push(p.clone());
            }
            Some(l) if Some(l) == base => {
                std::fs::write(dir.join(p), fetch(p)?)?;
                rep.written.push(p.clone());
            }
            Some(_) if base == Some(ssha) => rep.kept_local.push(format!("{p} (edited locally)")),
            Some(_) => {
                std::fs::write(dir.join(format!("{p}.server")), fetch(p)?)?;
                rep.conflicts.push(p.clone());
            }
        }
    }
    // Deleted on the server since the last sync.
    for (p, base) in &state.files {
        if !server.contains_key(p) {
            match local.get(p) {
                Some(l) if l == base => {
                    std::fs::remove_file(dir.join(p))?;
                    rep.removed.push(p.clone());
                }
                Some(_) => rep.kept_local.push(format!("{p} (deleted on server, edited locally)")),
                None => {}
            }
        }
    }
    let local_now: BTreeMap<String, String> =
        scan(dir)?.iter().map(|(p, fp)| Ok((p.clone(), sha256(&std::fs::read(fp)?)))).collect::<Result<_>>()?;
    state.files = server.iter().filter(|(p, s)| local_now.get(*p) == Some(s)).map(|(p, s)| (p.clone(), s.clone())).collect();
    state.server = r.base.clone();
    save_state(dir, &state)?;
    Ok(rep)
}

/// A fingerprint of the directory, to notice changes cheaply (paths, sizes, mtimes).
pub fn fingerprint(dir: &Path) -> Result<Vec<(String, u64, std::time::SystemTime)>> {
    scan(dir)?
        .into_iter()
        .map(|(p, fp)| {
            let m = std::fs::metadata(&fp)?;
            Ok((p, m.len(), m.modified()?))
        })
        .collect()
}

pub const INIT_MANIFEST: &str = "name = \"{name}\"\n\n[sim]\nground = 0.0\n";

pub const INIT_VEHICLE: &str = r#"// A first vehicle: a plate with a light switch.
vehicle "{name}" {
    paint default = #C2C3C7
    fill block from (-2, 0, -2) to (2, 0, 2)
    bat = battery_small at (1, 1, -1)
    switch = button_toggle at (-1, 1, 1) { custom_name = "Light" }
    light = small_light at (0, 1, 0)
    wire switch.toggled -> light.light_switch
    wire bat.electric -> switch.electric
    wire bat.electric -> light.electric
}
"#;
