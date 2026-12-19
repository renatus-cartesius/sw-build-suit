//! Flight telemetry: CSV logs a vehicle's Lua sends while it flies in the game.
//!
//! ```text
//! GET  /log<name>?c=a,b&d=1,2    one row (what the game's `async.httpGet(port, '/log_x?d=..')` sends;
//!                                reachable only when `swb serve` runs on the game PC: the game's
//!                                http goes to localhost); `c` = column names, used when the file is new
//! POST /api/telemetry/{name}     raw CSV lines to append (what `swb telemetry` forwards)
//! GET  /api/telemetry            list: name, size, rows
//! GET  /api/telemetry/{name}     the CSV
//! ```
//! Files are `flight_log<name>.csv` in the server's telemetry folder (names `[A-Za-z0-9_]*`).

use crate::{App, err};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value as J, json};
use std::io::Write;

/// At most this big per log (about two hours at the copter's logging rate).
const MAX_BYTES: u64 = 20 << 20;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/telemetry", get(list))
        .route("/api/telemetry/{name}", get(read).post(append))
        .route("/{log}", get(row))
}

/// A request (`GET /log_cargo?c=a,b&d=1,2 ...` or just the target) as (name, columns, values).
pub fn parse_request(line: &str) -> Option<(String, Option<Vec<String>>, Vec<String>)> {
    let target = line.strip_prefix("GET ").unwrap_or(line).split_whitespace().next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let name = path.strip_prefix("/log")?;
    if !name_ok(name) {
        return None;
    }
    let (mut cols, mut vals) = (None, vec![]);
    for kv in query.split('&') {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        let list = || decode(v).split(',').filter(|s| !s.is_empty()).map(String::from).collect::<Vec<_>>();
        match k {
            "c" => cols = Some(list()),
            "d" => vals = list(),
            _ => {}
        }
    }
    Some((name.to_string(), cols, vals))
}

fn name_ok(n: &str) -> bool {
    n.len() <= 40 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn path(app: &App, name: &str) -> Result<std::path::PathBuf, (StatusCode, Json<J>)> {
    let dir = app.telemetry.as_ref().ok_or_else(|| err(StatusCode::NOT_FOUND, "this server keeps no telemetry (--telemetry DIR)"))?;
    if !name_ok(name) {
        return Err(err(StatusCode::BAD_REQUEST, "telemetry names are letters, digits and _"));
    }
    std::fs::create_dir_all(dir).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(dir.join(format!("flight_log{name}.csv")))
}

/// Appends lines to a log; a repeated header (`wall_time,...`) is dropped from a non-empty file.
fn append_lines(p: &std::path::Path, lines: &[String]) -> Result<usize, (StatusCode, Json<J>)> {
    let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    if size > MAX_BYTES {
        return Err(err(StatusCode::PAYLOAD_TOO_LARGE, "this telemetry log is full (20 MB); download it and delete the file"));
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let mut n = 0;
    for l in lines {
        if l.is_empty() || (size > 0 && l.starts_with("wall_time")) {
            continue;
        }
        writeln!(f, "{l}").map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        n += 1;
    }
    Ok(n)
}

async fn row(State(app): State<App>, Path(log): Path<String>, uri: axum::http::Uri) -> Response {
    let target = format!("/{log}{}", uri.query().map(|q| format!("?{q}")).unwrap_or_default());
    let Some((name, cols, vals)) = parse_request(&target) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let p = match path(&app, &name) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    let mut lines = vec![];
    if let Some(c) = cols {
        lines.push(format!("wall_time,{}", c.join(",")));
    }
    lines.push(format!("{:.3},{}", now(), vals.join(",")));
    match append_lines(&p, &lines) {
        Ok(_) => "ok".into_response(),
        Err(e) => e.into_response(),
    }
}

async fn append(State(app): State<App>, Path(name): Path<String>, body: Bytes) -> Result<Json<J>, (StatusCode, Json<J>)> {
    let p = path(&app, &name)?;
    let text = String::from_utf8_lossy(&body);
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let n = append_lines(&p, &lines)?;
    Ok(Json(json!({"ok": true, "rows": n})))
}

async fn list(State(app): State<App>) -> Json<J> {
    let mut out = vec![];
    if let Some(Ok(rd)) = app.telemetry.as_ref().map(std::fs::read_dir) {
        for e in rd.flatten() {
            let f = e.file_name().to_string_lossy().into_owned();
            let Some(name) = f.strip_prefix("flight_log").and_then(|x| x.strip_suffix(".csv")) else { continue };
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            let rows = std::fs::read_to_string(e.path()).map(|t| t.lines().count().saturating_sub(1)).unwrap_or(0);
            out.push(json!({"name": name, "size": size, "rows": rows, "url": format!("/api/telemetry/{name}")}));
        }
    }
    out.sort_by_key(|j| j["name"].as_str().unwrap_or("").to_string());
    Json(J::Array(out))
}

async fn read(State(app): State<App>, Path(name): Path<String>) -> Response {
    let p = match path(&app, &name) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    match std::fs::read(&p) {
        Ok(d) => ([(header::CONTENT_TYPE, "text/csv; charset=utf-8")], d).into_response(),
        Err(_) => err(StatusCode::NOT_FOUND, format!("no telemetry log {name}")).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows_and_columns() {
        let (s, c, v) = parse_request("GET /log_cargo?c=tick,y&d=1,2.5%2C3 HTTP/1.1").unwrap();
        assert_eq!(s, "_cargo");
        assert_eq!(c.unwrap(), ["tick", "y"]);
        assert_eq!(v, ["1", "2.5", "3"]);
        let (s, c, v) = parse_request("/log?d=4").unwrap();
        assert_eq!((s.as_str(), c, v), ("", None, vec!["4".to_string()]));
        assert!(parse_request("GET /other?d=1 HTTP/1.1").is_none());
        assert!(parse_request("GET /log../x?d=1 HTTP/1.1").is_none());
    }

    #[test]
    fn appends_without_repeating_the_header() {
        let dir = std::env::temp_dir().join(format!("swb_tel_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("flight_log_t.csv");
        let _ = std::fs::remove_file(&p);
        append_lines(&p, &["wall_time,a".into(), "1,2".into()]).unwrap();
        append_lines(&p, &["wall_time,a".into(), "3,4".into()]).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "wall_time,a\n1,2\n3,4\n");
        std::fs::remove_dir_all(&dir).ok();
    }
}
