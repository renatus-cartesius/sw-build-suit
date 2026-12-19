//! `swb telemetry`: collects flight logs a vehicle's Lua sends with `async.httpGet(port,
//! '/log<name>?d=v1,v2,...')`. The game's http only reaches localhost, so this runs on the game
//! PC. Every request becomes a CSV row in `<dir>/flight_log<name>.csv` (the first request of a
//! log may carry the column names, `&c=a,b,c`); unless `--local`, the rows are also posted to the
//! server (`POST /api/telemetry/<name>`), which keeps them under `/api/telemetry`.

use crate::remote::Remote;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use swb_server::telemetry::parse_request;

struct Log {
    file: std::fs::File,
    rows: u64,
    /// Lines not yet accepted by the server.
    pending: Vec<String>,
}

pub fn run(port: u16, dir: &Path, remote: Option<Remote>, server: &str) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let listener = TcpListener::bind(("127.0.0.1", port)).with_context(|| format!("cannot listen on 127.0.0.1:{port} (is another `swb telemetry` running?)"))?;
    listener.set_nonblocking(true)?;
    println!("listening on http://127.0.0.1:{port}/log<name>?d=...  ->  {}", dir.display());
    match &remote {
        Some(_) => println!("sending rows to {server}/api/telemetry"),
        None => println!("local only"),
    }
    let mut logs: BTreeMap<String, Log> = BTreeMap::new();
    let (mut last_send, mut last_report) = (Instant::now(), Instant::now());
    loop {
        match listener.accept() {
            Ok((mut s, _)) => {
                s.set_nonblocking(false).ok();
                s.set_read_timeout(Some(Duration::from_secs(2))).ok();
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                let ok = match parse_request(head.lines().next().unwrap_or("")) {
                    Some((name, cols, vals)) => {
                        let path: PathBuf = dir.join(format!("flight_log{name}.csv"));
                        if !logs.contains_key(&name) {
                            let new = !path.exists();
                            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
                            let mut pending = vec![];
                            if let (true, Some(c)) = (new, &cols) {
                                writeln!(file, "wall_time,{}", c.join(","))?;
                                pending.push(format!("wall_time,{}", c.join(",")));
                            }
                            println!("logging {}", path.display());
                            logs.insert(name.clone(), Log { file, rows: 0, pending });
                        }
                        let log = logs.get_mut(&name).unwrap();
                        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                        let line = format!("{now:.3},{}", vals.join(","));
                        writeln!(log.file, "{line}")?;
                        log.file.flush()?;
                        log.rows += 1;
                        if log.pending.len() < 200_000 {
                            log.pending.push(line);
                        }
                        true
                    }
                    None => false,
                };
                let (status, body) = if ok { ("200 OK", "ok") } else { ("400 Bad Request", "bad request") };
                let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(e.into()),
        }
        if last_report.elapsed() >= Duration::from_secs(5) {
            last_report = Instant::now();
            let total: u64 = logs.values().map(|l| l.rows).sum();
            if total > 0 {
                println!("{total} rows in {} file(s)", logs.len());
            }
        }
        if let Some(r) = &remote {
            if last_send.elapsed() >= Duration::from_secs(2) {
                last_send = Instant::now();
                for (name, log) in logs.iter_mut().filter(|(_, l)| !l.pending.is_empty()) {
                    let body = log.pending.join("\n");
                    match r.post_bytes(&format!("/api/telemetry/{name}"), body.as_bytes()) {
                        Ok(_) => log.pending.clear(),
                        Err(e) => eprintln!("server did not take {name}: {e} (will retry)"),
                    }
                }
            }
        }
    }
}
