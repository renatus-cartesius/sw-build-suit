//! HTTP + WebSocket API over the simulation engine, and the web UI.
//!
//! REST (JSON):
//!   GET    /api/sessions                      list
//!   POST   /api/sessions                      {project, vehicle, build?, config?, paused?} -> {id}
//!                                             (vehicle = build output path or name; config defaults
//!                                             to the project's swb.toml [sim])
//!   GET    /api/sessions/{id}                 info: time, vehicles, controls, warnings
//!   DELETE /api/sessions/{id}
//!   GET    /api/sessions/{id}/geometry        voxel geometry per body
//!   GET    /api/sessions/{id}/state           frame + signals + info
//!   POST   /api/sessions/{id}/control         {name, value, vehicle?}
//!   POST   /api/sessions/{id}/run             {seconds? | ticks?}  (steps now; returns the frame)
//!   POST   /api/sessions/{id}/pause|resume|reset
//!   POST   /api/sessions/{id}/speed           {speed}
//!   POST   /api/sessions/{id}/drop            {at?, size? (edge, or [x, y, z]), mass?}
//!   POST   /api/sessions/{id}/push            {impulse, at?, vehicle?}
//! WebSocket: /api/sessions/{id}/ws streams frames (30 Hz; signals every 3rd) and accepts the same
//! commands as JSON: {"cmd": "control", "name": "...", "value": 1}, {"cmd": "pause"}, ...

pub mod build;
pub mod projects;
pub mod session;
pub mod telemetry;
pub mod testing;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value as J, json};
use session::{Cmd, SessionHandle, SessionSpec};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use swb_catalog::Catalog;

pub const INDEX_HTML: &str = include_str!("../web/index.html");

#[derive(Clone)]
pub struct App {
    pub cat: Arc<Catalog>,
    pub store: Arc<swb_store::Store>,
    pub builder: Arc<build::Builder>,
    sessions: Arc<Mutex<BTreeMap<String, Arc<SessionHandle>>>>,
    next: Arc<Mutex<u64>>,
    /// Folder of files offered at /download/<name> (the CLI for other platforms).
    pub downloads: Option<std::path::PathBuf>,
    /// Folder of the flight telemetry logs (`telemetry` module); `None` = no telemetry.
    pub telemetry: Option<std::path::PathBuf>,
}

type Res = Result<Json<J>, (StatusCode, Json<J>)>;

fn err(code: StatusCode, msg: impl ToString) -> (StatusCode, Json<J>) {
    (code, Json(json!({"error": msg.to_string()})))
}

impl App {
    pub fn new(cat: Catalog, store: swb_store::Store) -> App {
        let builder = Arc::new(build::Builder::new(&cat));
        App { cat: Arc::new(cat), store: Arc::new(store), builder, sessions: Default::default(), next: Arc::new(Mutex::new(1)), downloads: None, telemetry: None }
    }

    /// Creates a session; returns its id.
    pub fn create(&self, mut spec: SessionSpec) -> anyhow::Result<String> {
        let vehicle = match &spec.project {
            None => session::load_vehicle(&spec.vehicle, &self.cat)?,
            Some(p) => {
                let (b, _, files) = self.store.build(p, spec.build)?;
                let want = spec.vehicle.trim();
                let f = files
                    .iter()
                    .filter(|f| f.path.starts_with("vehicles/"))
                    .find(|f| want.is_empty() || f.path == want || f.path == format!("vehicles/{}.xml", build::safe_name(want)))
                    .ok_or_else(|| anyhow::anyhow!("build {} of {p} has no vehicle {want}", b.id))?;
                spec.vehicle = f.path.clone();
                spec.build = Some(b.id);
                if spec.config.is_none() {
                    let manifest = self.store.read(p, "swb.toml", Some(b.revision)).map(|(d, _)| String::from_utf8_lossy(&d).to_string()).unwrap_or_default();
                    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&self.cat), ..Default::default() };
                    projects::apply_manifest(&mut cfg, &manifest).map_err(|e| anyhow::anyhow!(e))?;
                    spec.config = Some(cfg);
                }
                swb_vehicle::Vehicle::parse(&String::from_utf8_lossy(&self.store.blob(&f.sha256)?))?
            }
        };
        let id = {
            let mut n = self.next.lock().unwrap();
            let id = format!("s{}", *n);
            *n += 1;
            id
        };
        let h = session::start(id.clone(), spec, self.cat.clone(), vehicle)?;
        self.sessions.lock().unwrap().insert(id.clone(), Arc::new(h));
        Ok(id)
    }

    fn get(&self, id: &str) -> Result<Arc<SessionHandle>, (StatusCode, Json<J>)> {
        self.sessions.lock().unwrap().get(id).cloned().ok_or_else(|| err(StatusCode::NOT_FOUND, format!("no session {id}")))
    }

    pub fn router(self) -> Router {
        Router::new()
            .route("/", get(|| async { Html(INDEX_HTML) }))
            .route("/api/downloads", get(downloads))
            .route("/download/{name}", get(download))
            .route("/api/sessions", get(list).post(create))
            .route("/api/sessions/{id}", get(info).delete(delete))
            .route("/api/sessions/{id}/geometry", get(geometry))
            .route("/api/sessions/{id}/state", get(state))
            .route("/api/sessions/{id}/control", post(control))
            .route("/api/sessions/{id}/run", post(run))
            .route("/api/sessions/{id}/pause", post(pause))
            .route("/api/sessions/{id}/resume", post(resume))
            .route("/api/sessions/{id}/reset", post(reset))
            .route("/api/sessions/{id}/speed", post(speed))
            .route("/api/sessions/{id}/drop", post(drop_box))
            .route("/api/sessions/{id}/push", post(push))
            .route("/api/sessions/{id}/ws", get(ws))
            .merge(projects::routes())
            .merge(telemetry::routes())
            .layer(axum::extract::DefaultBodyLimit::max(swb_store::MAX_ARCHIVE + (1 << 20)))
            .with_state(self)
    }
}

/// Plain file names in the downloads folder (no paths, no dot files).
fn download_name_ok(n: &str) -> bool {
    !n.is_empty() && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

async fn downloads(State(app): State<App>) -> Json<J> {
    let mut out = vec![];
    if let Some(Ok(rd)) = app.downloads.as_ref().map(std::fs::read_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if download_name_ok(&n) && e.path().is_file() {
                out.push(json!({"name": n, "size": e.metadata().map(|m| m.len()).unwrap_or(0), "url": format!("/download/{n}")}));
            }
        }
    }
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Json(J::Array(out))
}

async fn download(State(app): State<App>, Path(name): Path<String>) -> Result<Response, (StatusCode, Json<J>)> {
    let dir = app.downloads.as_ref().ok_or_else(|| err(StatusCode::NOT_FOUND, "no downloads on this server"))?;
    if !download_name_ok(&name) {
        return Err(err(StatusCode::BAD_REQUEST, "bad file name"));
    }
    let data = std::fs::read(dir.join(&name)).map_err(|_| err(StatusCode::NOT_FOUND, format!("no download {name}")))?;
    let mut resp = data.into_response();
    let h = resp.headers_mut();
    h.insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("application/octet-stream"));
    if let Ok(v) = axum::http::HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        h.insert(axum::http::header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

async fn list(State(app): State<App>) -> Json<J> {
    let s = app.sessions.lock().unwrap();
    Json(J::Array(s.values().map(|h| json!({"id": h.id, "vehicle": h.spec.vehicle, "project": h.spec.project, "build": h.spec.build})).collect()))
}

async fn create(State(app): State<App>, Json(spec): Json<SessionSpec>) -> Res {
    // Over the API, vehicles come from project builds only: the service never reads host paths.
    if spec.project.is_none() {
        return Err(err(StatusCode::BAD_REQUEST, "start sessions from a project build: {project, vehicle, build?}"));
    }
    let app2 = app.clone();
    let r = tokio::task::spawn_blocking(move || app2.create(spec)).await.map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    match r {
        Ok(id) => Ok(Json(json!({"id": id}))),
        Err(e) => Err(err(StatusCode::BAD_REQUEST, format!("{e:#}"))),
    }
}

async fn ask(h: Arc<SessionHandle>, make: impl FnOnce(std::sync::mpsc::Sender<J>) -> Cmd + Send + 'static) -> Res {
    tokio::task::spawn_blocking(move || h.ask(make))
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e))?
        .map(Json)
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e))
}

async fn info(State(app): State<App>, Path(id): Path<String>) -> Res {
    ask(app.get(&id)?, Cmd::Info).await
}

async fn delete(State(app): State<App>, Path(id): Path<String>) -> Res {
    let h = app.sessions.lock().unwrap().remove(&id).ok_or_else(|| err(StatusCode::NOT_FOUND, "no such session"))?;
    let _ = h.tx.send(Cmd::Stop);
    Ok(Json(json!({"ok": true})))
}

async fn geometry(State(app): State<App>, Path(id): Path<String>) -> Res {
    ask(app.get(&id)?, Cmd::Geometry).await
}

async fn state(State(app): State<App>, Path(id): Path<String>) -> Res {
    ask(app.get(&id)?, Cmd::State).await
}

#[derive(Deserialize)]
struct ControlReq {
    name: String,
    value: f32,
    #[serde(default)]
    vehicle: usize,
}

async fn control(State(app): State<App>, Path(id): Path<String>, Json(r): Json<ControlReq>) -> Res {
    ask(app.get(&id)?, move |reply| Cmd::Control { vehicle: r.vehicle, name: r.name, value: r.value, reply }).await
}

#[derive(Deserialize)]
struct RunReq {
    seconds: Option<f64>,
    ticks: Option<u64>,
}

async fn run(State(app): State<App>, Path(id): Path<String>, Json(r): Json<RunReq>) -> Res {
    let ticks = r.ticks.unwrap_or_else(|| (r.seconds.unwrap_or(1.0) * 60.0).round() as u64);
    ask(app.get(&id)?, move |reply| Cmd::Run { ticks, reply }).await
}

async fn simple(State(app): State<App>, Path(id): Path<String>, cmd: Cmd) -> Res {
    app.get(&id)?.tx.send(cmd).map_err(|_| err(StatusCode::GONE, "session stopped"))?;
    Ok(Json(json!({"ok": true})))
}

async fn pause(s: State<App>, p: Path<String>) -> Res {
    simple(s, p, Cmd::Pause).await
}

async fn resume(s: State<App>, p: Path<String>) -> Res {
    simple(s, p, Cmd::Resume).await
}

async fn reset(s: State<App>, p: Path<String>) -> Res {
    simple(s, p, Cmd::Reset).await
}

#[derive(Deserialize)]
struct SpeedReq {
    speed: f32,
}

async fn speed(State(app): State<App>, Path(id): Path<String>, Json(r): Json<SpeedReq>) -> Res {
    simple(State(app), Path(id), Cmd::Speed(r.speed)).await
}

#[derive(Deserialize)]
struct DropReq {
    at: Option<[f32; 3]>,
    size: Option<J>,
    mass: Option<f32>,
}

/// Half extents from a box size: one edge (a cube) or `[x, y, z]` (a container), metres.
fn half_extents(size: Option<&J>) -> [f32; 3] {
    match size {
        Some(J::Array(a)) if a.len() == 3 => {
            let v: Vec<f32> = a.iter().map(|x| x.as_f64().unwrap_or(1.0) as f32 / 2.0).collect();
            [v[0], v[1], v[2]]
        }
        Some(x) => [x.as_f64().unwrap_or(1.0) as f32 / 2.0; 3],
        None => [0.5; 3],
    }
}

async fn drop_box(State(app): State<App>, Path(id): Path<String>, Json(r): Json<DropReq>) -> Res {
    let half = half_extents(r.size.as_ref());
    let mass = r.mass.unwrap_or(200.0);
    ask(app.get(&id)?, move |reply| Cmd::Drop { at: r.at, half, mass, reply }).await
}

#[derive(Deserialize)]
struct PushReq {
    impulse: [f32; 3],
    at: Option<[f32; 3]>,
    #[serde(default)]
    vehicle: usize,
}

async fn push(State(app): State<App>, Path(id): Path<String>, Json(r): Json<PushReq>) -> Res {
    ask(app.get(&id)?, move |reply| Cmd::Push { vehicle: r.vehicle, impulse: r.impulse, at: r.at, reply }).await
}

async fn ws(State(app): State<App>, Path(id): Path<String>, up: WebSocketUpgrade) -> Response {
    match app.get(&id) {
        Ok(h) => up.on_upgrade(move |sock| stream(sock, h)),
        Err(e) => e.into_response(),
    }
}

async fn stream(mut sock: WebSocket, h: Arc<SessionHandle>) {
    let mut rx = h.frames.subscribe();
    loop {
        tokio::select! {
            f = rx.recv() => match f {
                Ok(msg) => {
                    if sock.send(Message::Text(msg.as_str().into())).await.is_err() {
                        return;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            },
            m = sock.recv() => match m {
                Some(Ok(Message::Text(t))) => {
                    let Ok(j) = serde_json::from_str::<J>(&t) else { continue };
                    let reply = ws_command(&h, &j);
                    if let Some(r) = reply {
                        let _ = sock.send(Message::Text(r.to_string().into())).await;
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            }
        }
    }
}

/// WebSocket commands mirror the REST ones; only queries return a message.
fn ws_command(h: &SessionHandle, j: &J) -> Option<J> {
    let (dummy, _) = std::sync::mpsc::channel();
    let f = |k: &str| j.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
    let v3 = |k: &str| j.get(k).and_then(|v| serde_json::from_value::<[f32; 3]>(v.clone()).ok());
    let cmd = match j.get("cmd")?.as_str()? {
        "control" => Cmd::Control {
            vehicle: j.get("vehicle").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
            name: j.get("name")?.as_str()?.to_string(),
            value: f("value")?,
            reply: dummy,
        },
        "pause" => Cmd::Pause,
        "resume" => Cmd::Resume,
        "reset" => Cmd::Reset,
        "speed" => Cmd::Speed(f("speed")?),
        "drop" => Cmd::Drop { at: v3("at"), half: half_extents(j.get("size")), mass: f("mass").unwrap_or(200.0), reply: dummy },
        "push" => Cmd::Push { vehicle: 0, impulse: v3("impulse")?, at: v3("at"), reply: dummy },
        "step" => Cmd::Run { ticks: j.get("ticks").and_then(|v| v.as_u64()).unwrap_or(1), reply: dummy },
        _ => return Some(json!({"type": "error", "error": "unknown cmd"})),
    };
    h.tx.send(cmd).ok()?;
    None
}

/// Serves until the process ends.
pub async fn serve(app: App, addr: std::net::SocketAddr) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app.router()).await?;
    Ok(())
}
