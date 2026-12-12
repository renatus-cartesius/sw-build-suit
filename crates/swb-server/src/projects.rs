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
//! ```
//! Writes record their source from the `X-Swb-Source` header (web, cli; default api).

use crate::App;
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
}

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
