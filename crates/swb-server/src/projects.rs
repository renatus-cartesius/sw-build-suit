//! Project API over `swb_store`.
//!
//! ```text
//! GET    /api/projects                               list
//! POST   /api/projects             {name}            create
//! GET    /api/projects/{p}                           project
//! DELETE /api/projects/{p}
//! GET    /api/projects/{p}/files?revision=           tree: path, sha256, size
//! GET    /api/projects/{p}/files/{path}?revision=    raw content; ETag = sha256
//! PUT    /api/projects/{p}/files/{path}?message=     raw body; If-Match: <sha256> | If-None-Match: *
//! DELETE /api/projects/{p}/files/{path}              If-Match optional
//! POST   /api/projects/{p}/move    {from, to}
//! POST   /api/projects/{p}/commit  {message, changes: [{op, path, text|base64, expect?, to?}]}
//! POST   /api/projects/{p}/sync    {files: {path: sha256}} -> {head, upload, only_server}
//! GET    /api/projects/{p}/history?limit=
//! GET    /api/projects/{p}/revisions/{r}             revision + changed paths
//! POST   /api/projects/{p}/restore {revision}
//! GET    /api/projects/{p}/archive?format=zip|tar.gz&revision=
//! POST   /api/projects/{p}/archive?format=&replace=  raw archive body
//! POST   /api/projects/{p}/rename  {to}
//! POST   /api/projects/{p}/copy    {to, revision?}
//! POST   /api/projects/{p}/check   {files?: {path: text}, entries?: [path]} -> diagnostics (nothing stored)
//! POST   /api/projects/{p}/build   {force?} -> {build, report, reused}
//! GET    /api/projects/{p}/builds?limit=
//! GET    /api/projects/{p}/builds/{b}                {build, report, files}; b = id | latest
//! GET    /api/projects/{p}/builds/{b}/files/{path}   one output (game XML, addon files)
//! GET    /api/projects/{p}/builds/{b}/archive?format=zip|tar.gz   vehicles/, microprocessors/, missions/
//! ```
//! Writes record their source from the `X-Swb-Source` header (web, cli; default api).

use crate::App;
use crate::build::Snapshot;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Value as J, json};
use std::collections::BTreeMap;
use swb_store::{Change, Expect, Format, StoreError};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/projects", get(list).post(create))
        .route("/api/projects/{p}", get(project).delete(delete_project))
        .route("/api/projects/{p}/files", get(files))
        .route("/api/projects/{p}/files/{*path}", get(read).put(write).delete(remove))
        .route("/api/projects/{p}/move", post(move_file))
        .route("/api/projects/{p}/commit", post(commit))
        .route("/api/projects/{p}/sync", post(sync))
        .route("/api/projects/{p}/history", get(history))
        .route("/api/projects/{p}/revisions/{r}", get(revision))
        .route("/api/projects/{p}/restore", post(restore))
        .route("/api/projects/{p}/archive", get(export).post(import))
        .route("/api/projects/{p}/rename", post(rename))
        .route("/api/projects/{p}/copy", post(copy))
        .route("/api/projects/{p}/check", post(check))
        .route("/api/projects/{p}/test", post(test))
        .route("/api/projects/{p}/build", post(build))
        .route("/api/projects/{p}/builds", get(builds))
        .route("/api/projects/{p}/builds/{b}", get(build_info))
        .route("/api/projects/{p}/builds/{b}/files/{*path}", get(build_file))
        .route("/api/projects/{p}/builds/{b}/archive", get(build_archive))
}

#[derive(Debug)]
pub struct ApiError(StoreError);

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        ApiError(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (code, kind) = match &self.0 {
            StoreError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            StoreError::Exists(_) => (StatusCode::CONFLICT, "exists"),
            StoreError::Conflict { .. } => (StatusCode::CONFLICT, "conflict"),
            StoreError::Invalid(_) => (StatusCode::BAD_REQUEST, "invalid"),
            StoreError::TooLarge(_) => (StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
            StoreError::Db(_) | StoreError::Other(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        let mut body = json!({"error": self.0.to_string(), "code": kind});
        if let StoreError::Conflict { path, current, base } = &self.0 {
            body["details"] = json!({"path": path, "current": current, "base": base});
        }
        (code, Json(body)).into_response()
    }
}

type R<T> = Result<T, ApiError>;

fn bad(msg: impl Into<String>) -> ApiError {
    ApiError(StoreError::Invalid(msg.into()))
}

fn source(h: &HeaderMap) -> String {
    h.get("x-swb-source").and_then(|v| v.to_str().ok()).filter(|s| !s.is_empty() && s.len() < 32).unwrap_or("api").to_string()
}

fn expect_from(h: &HeaderMap) -> Expect {
    if h.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some("*") {
        return Expect::Absent;
    }
    match h.get(header::IF_MATCH).and_then(|v| v.to_str().ok()) {
        Some(v) => Expect::Sha(v.trim().trim_matches('"').to_string()),
        None => Expect::Any,
    }
}

#[derive(Deserialize)]
struct RevQ {
    revision: Option<i64>,
}

async fn list(State(app): State<App>) -> R<Json<J>> {
    Ok(Json(json!(app.store.projects()?)))
}

#[derive(Deserialize)]
struct CreateReq {
    name: String,
}

async fn create(State(app): State<App>, Json(r): Json<CreateReq>) -> R<(StatusCode, Json<J>)> {
    Ok((StatusCode::CREATED, Json(json!(app.store.create_project(&r.name)?))))
}

async fn project(State(app): State<App>, Path(p): Path<String>) -> R<Json<J>> {
    Ok(Json(json!(app.store.project(&p)?)))
}

async fn delete_project(State(app): State<App>, Path(p): Path<String>) -> R<Json<J>> {
    app.store.delete_project(&p)?;
    app.builder.forget(&p);
    Ok(Json(json!({"ok": true})))
}

async fn files(State(app): State<App>, Path(p): Path<String>, Query(q): Query<RevQ>) -> R<Json<J>> {
    Ok(Json(json!({"revision": q.revision.unwrap_or(app.store.project(&p)?.head), "files": app.store.files(&p, q.revision)?})))
}

async fn read(State(app): State<App>, Path((p, path)): Path<(String, String)>, Query(q): Query<RevQ>) -> R<Response> {
    let (data, sha) = app.store.read(&p, &path, q.revision)?;
    let ct = if path.ends_with(".xml") {
        "application/xml"
    } else if std::str::from_utf8(&data).is_ok() {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    };
    let mut resp = data.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    h.insert(header::ETAG, HeaderValue::from_str(&format!("\"{sha}\"")).unwrap());
    Ok(resp)
}

#[derive(Deserialize)]
struct MsgQ {
    message: Option<String>,
}

async fn write(State(app): State<App>, Path((p, path)): Path<(String, String)>, Query(q): Query<MsgQ>, h: HeaderMap, body: Bytes) -> R<Json<J>> {
    let msg = q.message.unwrap_or_else(|| format!("edit {path}"));
    let rev = app.store.commit(&p, vec![Change::Put { path: path.clone(), data: body.to_vec(), expect: expect_from(&h) }], &msg, &source(&h))?;
    Ok(Json(json!({"revision": rev, "path": path, "sha256": swb_store::sha256(&body)})))
}

async fn remove(State(app): State<App>, Path((p, path)): Path<(String, String)>, Query(q): Query<MsgQ>, h: HeaderMap) -> R<Json<J>> {
    let msg = q.message.unwrap_or_else(|| format!("delete {path}"));
    let rev = app.store.commit(&p, vec![Change::Delete { path, expect: expect_from(&h) }], &msg, &source(&h))?;
    Ok(Json(json!({"revision": rev})))
}

#[derive(Deserialize)]
struct MoveReq {
    from: String,
    to: String,
}

async fn move_file(State(app): State<App>, Path(p): Path<String>, h: HeaderMap, Json(r): Json<MoveReq>) -> R<Json<J>> {
    let msg = format!("move {} to {}", r.from, r.to);
    let rev = app.store.commit(&p, vec![Change::Move { from: r.from, to: r.to }], &msg, &source(&h))?;
    Ok(Json(json!({"revision": rev})))
}

#[derive(Deserialize)]
struct CommitReq {
    #[serde(default)]
    message: String,
    changes: Vec<ChangeReq>,
}

#[derive(Deserialize)]
struct ChangeReq {
    op: String,
    path: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    base64: Option<String>,
    /// sha256 the change is based on; "absent" = must not exist; omitted = any.
    #[serde(default)]
    expect: Option<String>,
    #[serde(default)]
    to: Option<String>,
}

async fn commit(State(app): State<App>, Path(p): Path<String>, h: HeaderMap, Json(r): Json<CommitReq>) -> R<Json<J>> {
    let mut changes = vec![];
    for c in r.changes {
        let expect = match c.expect.as_deref() {
            None => Expect::Any,
            Some("absent") => Expect::Absent,
            Some(s) => Expect::Sha(s.to_string()),
        };
        changes.push(match c.op.as_str() {
            "put" => {
                let data = match (c.text, c.base64) {
                    (Some(t), _) => t.into_bytes(),
                    (None, Some(b)) => base64::engine::general_purpose::STANDARD.decode(b).map_err(|e| bad(format!("{}: base64: {e}", c.path)))?,
                    (None, None) => return Err(bad(format!("{}: put needs text or base64", c.path))),
                };
                Change::Put { path: c.path, data, expect }
            }
            "delete" => Change::Delete { path: c.path, expect },
            "move" => Change::Move { from: c.path, to: c.to.ok_or_else(|| bad("move needs `to`"))? },
            op => return Err(bad(format!("unknown op `{op}` (put, delete, move)"))),
        });
    }
    let msg = if r.message.is_empty() { format!("{} changes", changes.len()) } else { r.message };
    let rev = app.store.commit(&p, changes, &msg, &source(&h))?;
    Ok(Json(json!({"revision": rev})))
}

#[derive(Deserialize)]
struct SyncReq {
    files: BTreeMap<String, String>,
}

async fn sync(State(app): State<App>, Path(p): Path<String>, Json(r): Json<SyncReq>) -> R<Json<J>> {
    Ok(Json(json!(app.store.sync_plan(&p, &r.files)?)))
}

#[derive(Deserialize)]
struct LimitQ {
    limit: Option<usize>,
}

async fn history(State(app): State<App>, Path(p): Path<String>, Query(q): Query<LimitQ>) -> R<Json<J>> {
    Ok(Json(json!(app.store.history(&p, q.limit.unwrap_or(50).min(1000))?)))
}

async fn revision(State(app): State<App>, Path((p, r)): Path<(String, i64)>) -> R<Json<J>> {
    Ok(Json(json!({"revision": app.store.revision(&p, r)?, "changes": app.store.changes(&p, r)?})))
}

#[derive(Deserialize)]
struct RestoreReq {
    revision: i64,
}

async fn restore(State(app): State<App>, Path(p): Path<String>, h: HeaderMap, Json(r): Json<RestoreReq>) -> R<Json<J>> {
    Ok(Json(json!({"revision": app.store.restore(&p, r.revision, &source(&h))?})))
}

#[derive(Deserialize)]
struct ArchiveQ {
    format: Option<String>,
    revision: Option<i64>,
    #[serde(default)]
    replace: bool,
    message: Option<String>,
}

async fn export(State(app): State<App>, Path(p): Path<String>, Query(q): Query<ArchiveQ>) -> R<Response> {
    let format = Format::parse(q.format.as_deref().unwrap_or("zip")).ok_or_else(|| bad("format is zip or tar.gz"))?;
    let rev = q.revision.unwrap_or(app.store.project(&p)?.head);
    let bytes = app.store.export(&p, Some(rev), format)?;
    let name = format!("{p}-r{rev}.{}", format.extension());
    let mut resp = bytes.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(format.mime()));
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")).unwrap());
    Ok(resp)
}

async fn import(State(app): State<App>, Path(p): Path<String>, Query(q): Query<ArchiveQ>, h: HeaderMap, body: Bytes) -> R<Json<J>> {
    let format = match q.format.as_deref() {
        Some(f) => Format::parse(f).ok_or_else(|| bad("format is zip or tar.gz"))?,
        None => Format::detect(None, &body).ok_or_else(|| bad("not a zip or tar.gz archive"))?,
    };
    let msg = q.message.unwrap_or_else(|| format!("import {} archive", format.extension()));
    let rev = app.store.import(&p, &body, format, q.replace, &msg, &source(&h))?;
    Ok(Json(json!({"revision": rev, "files": app.store.project(&p)?.files})))
}

#[derive(Deserialize)]
struct RenameReq {
    to: String,
}

async fn rename(State(app): State<App>, Path(p): Path<String>, Json(r): Json<RenameReq>) -> R<Json<J>> {
    let pr = app.store.rename_project(&p, &r.to)?;
    app.builder.rename(&p, &r.to);
    Ok(Json(json!(pr)))
}

#[derive(Deserialize)]
struct CopyReq {
    to: String,
    revision: Option<i64>,
}

async fn copy(State(app): State<App>, Path(p): Path<String>, h: HeaderMap, Json(r): Json<CopyReq>) -> R<(StatusCode, Json<J>)> {
    Ok((StatusCode::CREATED, Json(json!(app.store.copy_project(&p, r.revision, &r.to, &source(&h))?))))
}

/// Runs blocking store/compiler work off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| ApiError(StoreError::Other(e.to_string())))?
}

#[derive(Deserialize, Default)]
struct CheckReq {
    #[serde(default)]
    files: std::collections::HashMap<String, String>,
    #[serde(default)]
    entries: Option<Vec<String>>,
    revision: Option<i64>,
}

async fn check(State(app): State<App>, Path(p): Path<String>, body: Option<Json<CheckReq>>) -> R<Json<J>> {
    let r = body.map(|b| b.0).unwrap_or_default();
    for path in r.files.keys() {
        swb_store::validate_path(path)?;
    }
    blocking(move || {
        let snap = Snapshot::load(&app.store, &p, r.revision, r.files)?;
        let rep = app.builder.run(&app.store, &app.cat, &snap, r.entries.as_deref());
        Ok(Json(json!({"revision": snap.revision, "report": rep})))
    })
    .await
}

#[derive(Deserialize, Default)]
struct BuildReq {
    #[serde(default)]
    force: bool,
}

/// Stamps opt-in constant-number parts with the ids of this server build. Local builds retain
/// zero, while installed/exported server artifacts show exactly which revision the game loaded.
fn stamp_build(files: &[(String, Vec<u8>)], revision: i64, build: i64) -> R<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::with_capacity(files.len());
    for (path, data) in files {
        if !path.starts_with("vehicles/") || !path.ends_with(".xml") {
            out.push((path.clone(), data.clone()));
            continue;
        }
        let mut vehicle = swb_vehicle::Vehicle::parse(&String::from_utf8_lossy(data)).map_err(|e| bad(format!("{path}: {e}")))?;
        for body in &mut vehicle.bodies {
            for component in &mut body.components {
                if component.part != "gate_float_constant" {
                    continue;
                }
                let value = match component.prop("custom_name") {
                    Some("SWB Revision") => revision,
                    Some("SWB Build") => build,
                    _ => continue,
                };
                let element = match component.prop_elements.iter_mut().find(|e| e.name == "property_output_float_val") {
                    Some(element) => element,
                    None => {
                        component.prop_elements.push(swbl::compile::value_element("property_output_float_val", "0"));
                        component.prop_elements.last_mut().unwrap()
                    }
                };
                element.set_attr("text", value.to_string());
                element.set_attr("value", value.to_string());
            }
        }
        out.push((path.clone(), vehicle.to_xml().into_bytes()));
    }
    Ok(out)
}

/// Builds the head revision; reuses the newest build when it is of the same revision and toolchain.
pub fn build_project(app: &App, p: &str, force: bool) -> R<J> {
    let head = app.store.project(p)?.head;
    if !force {
        if let Ok((b, report, files)) = app.store.build(p, None) {
            if b.revision == head && b.toolchain == app.builder.toolchain {
                let report: J = serde_json::from_str(&report).unwrap_or(J::Null);
                return Ok(json!({"build": b, "report": report, "files": files, "reused": true}));
            }
        }
    }
    let snap = Snapshot::load(&app.store, p, Some(head), Default::default())?;
    let rep = app.builder.run(&app.store, &app.cat, &snap, None);
    let files: Vec<(String, Vec<u8>)> = rep.artifacts.iter().map(|a| (a.path.clone(), a.xml.as_bytes().to_vec())).collect();
    let report = serde_json::to_value(&rep).unwrap_or(J::Null);
    let b = app.store.save_build_with(p, head, rep.ok, &app.builder.toolchain, &report.to_string(), &files, |id, files| {
        stamp_build(files, head, id).map_err(|e| StoreError::Other(e.0.to_string()))
    })?;
    let (_, _, files) = app.store.build(p, Some(b.id))?;
    Ok(json!({"build": b, "report": report, "files": files, "reused": false}))
}

#[derive(Deserialize, Default)]
struct TestReq {
    #[serde(default)]
    filter: Option<String>,
    #[serde(default)]
    force: bool,
}

/// Builds (reusing the newest build of the head revision) and runs the tests of that revision.
pub fn test_project(app: &App, p: &str, filter: Option<&str>, force: bool) -> R<J> {
    let built = build_project(app, p, force)?;
    let ok = built["report"]["ok"] == true;
    let bid = built["build"]["id"].as_i64();
    if !ok {
        return Ok(json!({"build": built["build"], "report": built["report"], "ok": false, "error": "the build failed", "tests": []}));
    }
    let (b, _, files) = app.store.build(p, bid)?;
    let names: std::collections::HashMap<String, String> = built["report"]["artifacts"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| Some((x["path"].as_str()?.to_string(), x["name"].as_str()?.to_string()))).collect())
        .unwrap_or_default();
    let mut vehicles = vec![];
    for f in files.iter().filter(|f| f.path.starts_with("vehicles/")) {
        let text = String::from_utf8_lossy(&app.store.blob(&f.sha256)?).to_string();
        let v = swb_vehicle::Vehicle::parse(&text).map_err(|e| bad(format!("{}: {e}", f.path)))?;
        vehicles.push((names.get(&f.path).cloned().unwrap_or_else(|| f.path.clone()), v));
    }
    let mut tests = vec![];
    for f in app.store.files(p, Some(b.revision))? {
        if crate::testing::is_test(&f.path) {
            tests.push((f.path.clone(), String::from_utf8_lossy(&app.store.blob(&f.sha256)?).to_string()));
        }
    }
    let manifest = app.store.read(p, "swb.toml", Some(b.revision)).map(|(d, _)| String::from_utf8_lossy(&d).to_string()).unwrap_or_default();
    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&app.cat), ..Default::default() };
    apply_manifest(&mut cfg, &manifest).map_err(bad)?;
    let sum = crate::testing::run(&tests, &vehicles, &app.cat, &cfg, filter);
    Ok(json!({"build": b, "report": built["report"], "ok": sum.ok, "passed": sum.passed, "failed": sum.failed, "tests": sum.tests}))
}

async fn test(State(app): State<App>, Path(p): Path<String>, body: Option<Json<TestReq>>) -> R<Json<J>> {
    let q = body.map(|b| b.0).unwrap_or_default();
    blocking(move || test_project(&app, &p, q.filter.as_deref(), q.force).map(Json)).await
}

async fn build(State(app): State<App>, Path(p): Path<String>, body: Option<Json<BuildReq>>) -> R<Json<J>> {
    let force = body.map(|b| b.0.force).unwrap_or(false);
    blocking(move || build_project(&app, &p, force).map(Json)).await
}

async fn builds(State(app): State<App>, Path(p): Path<String>, Query(q): Query<LimitQ>) -> R<Json<J>> {
    Ok(Json(json!(app.store.builds(&p, q.limit.unwrap_or(20).min(1000))?)))
}

fn build_id(b: &str) -> R<Option<i64>> {
    if b == "latest" {
        return Ok(None);
    }
    b.parse().map(Some).map_err(|_| bad("build is a number or `latest`"))
}

async fn build_info(State(app): State<App>, Path((p, b)): Path<(String, String)>) -> R<Json<J>> {
    let (b, report, files) = app.store.build(&p, build_id(&b)?)?;
    let report: J = serde_json::from_str(&report).unwrap_or(J::Null);
    Ok(Json(json!({"build": b, "report": report, "files": files})))
}

async fn build_file(State(app): State<App>, Path((p, b, path)): Path<(String, String, String)>) -> R<Response> {
    let data = app.store.build_file(&p, build_id(&b)?, &path)?;
    let ct = if path.ends_with(".xml") { "application/xml" } else { "text/plain; charset=utf-8" };
    let mut resp = data.into_response();
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    Ok(resp)
}

async fn build_archive(State(app): State<App>, Path((p, b)): Path<(String, String)>, Query(q): Query<ArchiveQ>) -> R<Response> {
    let format = Format::parse(q.format.as_deref().unwrap_or("zip")).ok_or_else(|| bad("format is zip or tar.gz"))?;
    let (b, bytes) = app.store.export_build(&p, build_id(&b)?, format)?;
    let name = format!("{p}-build{}.{}", b.id, format.extension());
    let mut resp = bytes.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(format.mime()));
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")).unwrap());
    Ok(resp)
}

/// `[sim] ground = <y | "none">`, `water = <y>` from swb.toml (a tiny subset of TOML).
/// Number parameters under `[sim]` other than ground and water (`fan_delay = 0.2`): overrides of
/// `swb_sim::Params` for every test and session of the project.
pub fn manifest_params(text: &str) -> BTreeMap<String, f32> {
    let (mut out, mut in_sim) = (BTreeMap::new(), false);
    for line in text.lines() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.starts_with('[') {
            // Older servers skip the optional propeller model overrides.
            in_sim = matches!(l, "[sim]" | "[sim.propeller]");
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        if let (true, Ok(x)) = (in_sim, v.trim().parse::<f32>()) {
            if !matches!(k.trim(), "ground" | "water") {
                out.insert(k.trim().to_string(), x);
            }
        }
    }
    out
}

/// Applies a project's `swb.toml` `[sim]` section: ground, water and parameter overrides.
pub fn apply_manifest(cfg: &mut swb_sim::SimConfig, text: &str) -> Result<(), String> {
    (cfg.ground, cfg.water) = manifest_sim(text);
    cfg.params.set_numbers(&manifest_params(text)).map_err(|e| format!("swb.toml [sim]: {e}"))
}

pub fn manifest_sim(text: &str) -> (Option<f32>, Option<f32>) {
    let (mut ground, mut water, mut in_sim) = (Some(0.0), None, false);
    for line in text.lines() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.starts_with('[') {
            in_sim = l == "[sim]";
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        if !in_sim {
            continue;
        }
        let v = v.trim().trim_matches('"');
        let num = if v == "none" || v == "false" { None } else { v.parse::<f32>().ok() };
        match k.trim() {
            "ground" => ground = num,
            "water" => water = num,
            _ => {}
        }
    }
    (ground, water)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn propeller_overrides_are_scoped_to_simulation() {
        let params = manifest_params("[sim]\nmotor_tau = 0.1\n[sim.propeller]\ngearbox_a_fast = 1.0\n[other]\nprop_accel = 3");
        assert_eq!(params["motor_tau"], 0.1);
        assert_eq!(params["gearbox_a_fast"], 1.0);
        assert!(!params.contains_key("prop_accel"));
    }

    #[test]
    fn build_stamp_only_changes_opt_in_constants() {
        let constant = |name: &str| {
            let mut c = swb_vehicle::Component::new("gate_float_constant", [0, 0, 0], swb_vehicle::Rot::IDENTITY);
            c.set_prop("custom_name", name);
            c.prop_elements.push(swbl::compile::value_element("property_output_float_val", "0"));
            c
        };
        let vehicle = swb_vehicle::Vehicle {
            bodies: vec![swb_vehicle::Body {
                unique_id: 1,
                attrs: vec![],
                extra: vec![],
                components: vec![constant("SWB Revision"), constant("SWB Build"), constant("Other")],
            }],
            ..Default::default()
        };
        let files = stamp_build(&[("vehicles/test.xml".into(), vehicle.to_xml().into_bytes())], 34, 41).unwrap();
        let stamped = swb_vehicle::Vehicle::parse(&String::from_utf8_lossy(&files[0].1)).unwrap();
        let values: Vec<String> = stamped
            .components()
            .map(|(_, c)| c.prop_element("property_output_float_val").unwrap().attr("text").unwrap().to_string())
            .collect();
        assert_eq!(values, ["34", "41", "0"]);
    }
}
