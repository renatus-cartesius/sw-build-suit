mod remote;
mod telemetry;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use swb_catalog::Catalog;

/// Set at build time by `SWB_DEFAULT_SERVER` (the server image builds its downloadable
/// binaries with its own address), so a downloaded `swb` needs no configuration.
const DEFAULT_SERVER: &str = match option_env!("SWB_DEFAULT_SERVER") {
    Some(s) if !s.is_empty() => s,
    _ => "http://127.0.0.1:8770",
};

#[derive(Parser)]
#[command(name = "swb", about = "Stormworks build suite")]
struct Cli {
    /// Catalog file (default: $SWB_CATALOG or catalog/catalog.json found upwards)
    #[arg(long, global = true)]
    catalog: Option<PathBuf>,
    /// swb server for project commands
    /// (default: the server the binary was built for, else http://127.0.0.1:8770)
    #[arg(long, global = true, env = "SWB_SERVER", default_value = DEFAULT_SERVER)]
    server: String,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a project directory (swb.toml, src/, lua/)
    Init {
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Upload a project directory's changes to the server (one revision)
    Push {
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// Project name (default: from .swb/state.json, swb.toml or the directory name)
        #[arg(short, long)]
        project: Option<String>,
        #[arg(short, long, default_value = "push from cli")]
        message: String,
    },
    /// Download the project's changes from the server into a directory
    Pull {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Push whenever files in the directory change
    Watch {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Projects on the server
    Project {
        #[command(subcommand)]
        cmd: ProjectCmd,
    },
    /// Compile SWBL to game XML: <out>/vehicles/<name>.xml, <out>/microprocessors/<name>.xml.
    /// With --remote: push the project directory, build it on the server, download the outputs.
    Build {
        /// SWBL file (local), or the project directory (--remote; default .)
        file: Option<PathBuf>,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
        #[arg(long)]
        remote: bool,
        #[arg(short, long)]
        project: Option<String>,
        /// Build what is on the server without pushing first
        #[arg(long)]
        no_push: bool,
        /// Rebuild even if the newest build is of the same revision
        #[arg(long)]
        force: bool,
    },
    /// Download a server build as a game-ready archive (vehicles/, microprocessors/)
    Export {
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// build.zip or build.tar.gz
        #[arg(short, long, default_value = "build.zip")]
        out: PathBuf,
        #[arg(short, long)]
        project: Option<String>,
        /// Build id (default: the newest)
        #[arg(long)]
        build: Option<i64>,
    },
    /// Put a project's newest server build into the game's data folder (vehicles/,
    /// microprocessors/, and missions/<folder>/ for each addon folder of the project: a folder
    /// with a playlist.xml), building the newest revision first if needed. In a project
    /// directory with --push it uploads local changes first.
    Install {
        /// Project name (default: the project of --dir)
        project: Option<String>,
        #[arg(short = 'C', long, default_value = ".")]
        dir: PathBuf,
        /// Upload the project directory's changes first
        #[arg(long)]
        push: bool,
        /// Install this build instead of building the newest revision
        #[arg(long)]
        build: Option<i64>,
        /// The game's data folder (default: %APPDATA%\Stormworks\data; on Linux the Steam
        /// Proton prefix's)
        #[arg(long, env = "SWB_GAME_DIR")]
        game_dir: Option<PathBuf>,
    },
    /// Collect the flight logs a vehicle's Lua sends to localhost (`async.httpGet(8765,
    /// '/log_name?d=1,2,3')`) into CSV files; run it on the game PC. With --push the files
    /// are also sent to the server (GET <server>/api/telemetry/log_name).
    Telemetry {
        /// Port the game's Lua calls
        #[arg(long, default_value_t = 8765)]
        port: u16,
        /// Folder for the CSV files
        #[arg(short, long, default_value = "telemetry")]
        out: PathBuf,
        /// Keep the logs on this PC only; by default every row is also sent to the server
        /// (--server, or the one this swb.exe was built for), which keeps them under /api/telemetry
        #[arg(long)]
        local: bool,
    },
    /// Start a simulation of a project's vehicle on the server and print its web UI link
    Run {
        /// Vehicle name or build output path (default: the first vehicle)
        #[arg(default_value = "")]
        vehicle: String,
        #[arg(short = 'C', long, default_value = ".")]
        dir: PathBuf,
        #[arg(short, long)]
        project: Option<String>,
        /// Push and build first
        #[arg(long)]
        build: bool,
    },
    /// Turn vehicle XML into SWBL, or convert a controller with --graphs
    Decompile {
        file: PathBuf,
        /// Write native .swmc graphs instead of companion XML files
        #[arg(long)]
        graphs: bool,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Compile SWBL and report problems without writing files
    Check { file: PathBuf },
    /// Run a project's scenario tests (tests/*.toml) in the simulator
    Test {
        /// Project directory
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// Only tests whose file or name contains this
        #[arg(short, long)]
        filter: Option<String>,
        /// Push, build and test on the server
        #[arg(long)]
        remote: bool,
        #[arg(short, long)]
        project: Option<String>,
        /// Print every checked condition and its value
        #[arg(short, long)]
        verbose: bool,
        /// Print the signals the tests name, every 0.5 s
        #[arg(long)]
        trace: bool,
        /// Write every tick of the signals the tests name to DIR/<test file>.csv
        #[arg(long, value_name = "DIR")]
        csv: Option<PathBuf>,
        /// sim: the suite's simulator. game: the game's own simulation (Stormworks' dedicated
        /// server under Wine, started for the run unless one already answers on --port)
        #[arg(long, default_value = "sim")]
        engine: String,
        /// game: where to spawn the vehicle, x,y,z in game metres on flat ground (default: the
        /// start tile)
        #[arg(long)]
        site: Option<String>,
        /// game: the agent's port
        #[arg(long, default_value_t = 18800)]
        port: u16,
    },
    /// Simulate a vehicle headless (XML or SWBL) and print or record its signals
    Sim {
        file: PathBuf,
        #[arg(short, long, default_value_t = 10.0)]
        seconds: f64,
        /// Set a control before starting: name=value (repeatable)
        #[arg(short, long = "control")]
        controls: Vec<String>,
        /// Sea level (game y); enables water
        #[arg(long)]
        water: Option<f32>,
        /// Ground height (game y); `none` for no ground
        #[arg(long, default_value = "0")]
        ground: String,
        /// Simulation parameters (JSON, see swb_sim::Params) to override defaults
        #[arg(long)]
        params: Option<PathBuf>,
        /// Write signals to CSV (one row per --every ticks)
        #[arg(long)]
        csv: Option<PathBuf>,
        #[arg(long, default_value_t = 6)]
        every: u64,
        /// Only signals whose name contains one of these (comma-separated)
        #[arg(long)]
        signals: Option<String>,
    },
    /// Run the simulation server with its web UI and API
    Serve {
        /// Vehicle to open in a first session
        file: Option<PathBuf>,
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8770)]
        port: u16,
        #[arg(long)]
        water: Option<f32>,
        /// Project database (SQLite); created if missing
        #[arg(long, default_value = "workspace.db")]
        db: PathBuf,
        /// Ground height (game y); `none` for no ground. O'Neill Airbase tarmac: 16.765
        #[arg(long, default_value = "0")]
        ground: String,
        #[arg(long)]
        paused: bool,
        /// Folder of files to offer at /download/<name> (e.g. swb.exe for the CLI on Windows)
        #[arg(long, env = "SWB_DOWNLOADS")]
        downloads: Option<PathBuf>,
        /// Folder for flight telemetry logs (default: `telemetry` next to the database)
        #[arg(long, env = "SWB_TELEMETRY")]
        telemetry: Option<PathBuf>,
    },
    /// Summarise a vehicle XML file and check its wiring against the catalog
    Inspect {
        file: PathBuf,
        /// Also list every resolved wire
        #[arg(long)]
        wires: bool,
        /// List pipe networks (power and fluid) and the part nodes on each
        #[arg(long)]
        pipes: bool,
    },
    /// Part catalog
    Catalog {
        #[command(subcommand)]
        cmd: CatalogCmd,
    },
}

#[derive(Subcommand)]
enum ProjectCmd {
    List,
    Create { name: String },
    Delete { name: String },
    /// Files of the project (or of a revision)
    Files {
        name: String,
        #[arg(long)]
        revision: Option<i64>,
    },
    History {
        name: String,
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },
    /// Make a new revision with the files of an old one
    Restore { name: String, revision: i64 },
    Rename { name: String, to: String },
    /// Copy a project (at its head or a revision) into a new one
    Copy {
        name: String,
        to: String,
        #[arg(long)]
        revision: Option<i64>,
    },
    /// Builds of the project, newest first
    Builds {
        name: String,
        #[arg(short, long, default_value_t = 10)]
        limit: usize,
    },
    /// Download the project as an archive (zip or tar.gz, from the file name)
    Export {
        name: String,
        #[arg(short, long)]
        out: PathBuf,
        #[arg(long)]
        revision: Option<i64>,
    },
    /// Upload an archive as one revision
    Import {
        name: String,
        archive: PathBuf,
        /// Make the project exactly the archive's files (delete others)
        #[arg(long)]
        replace: bool,
    },
}

#[derive(Subcommand)]
enum CatalogCmd {
    /// Build the catalog once from a game install (or its rom/data/definitions folder)
    Import {
        game_dir: PathBuf,
        #[arg(short, long, default_value = "catalog/catalog.json")]
        out: PathBuf,
    },
    /// Learn part properties from saved vehicles (files or folders), updating the catalog
    Learn { paths: Vec<PathBuf> },
    /// Search parts by id, title or tag
    Search { query: String },
    /// Show one part: size, mass, logic nodes
    Show { id: String },
}

fn load_catalog(p: &Option<PathBuf>) -> Result<Catalog> {
    match p {
        Some(p) => Catalog::load(p),
        None => Catalog::load_default(),
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Init { dir } => {
            std::fs::create_dir_all(dir.join("src"))?;
            std::fs::create_dir_all(dir.join("lua"))?;
            let name = remote::project_name(&dir, None);
            let manifest = dir.join("swb.toml");
            if manifest.exists() {
                anyhow::bail!("{} already exists", manifest.display());
            }
            std::fs::write(&manifest, remote::INIT_MANIFEST.replace("{name}", &name))?;
            std::fs::write(dir.join(format!("src/{name}.swbl")), remote::INIT_VEHICLE.replace("{name}", &name))?;
            println!("project {name} in {}: swb.toml, src/{name}.swbl, lua/", dir.display());
            println!("next: swb push {}", dir.display());
        }
        Cmd::Push { dir, project, message } => {
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            let rep = remote::push(&r, &dir, &name, &message)?;
            match rep.revision {
                Some(rev) => println!("{name}: {} uploaded, {} deleted -> revision {rev}", rep.uploaded, rep.deleted),
                None => println!("{name}: up to date"),
            }
        }
        Cmd::Pull { dir, project } => {
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            let rep = remote::pull(&r, &dir, &name)?;
            println!("{name}: {} written, {} removed", rep.written.len(), rep.removed.len());
            for k in &rep.kept_local {
                println!("  kept local: {k}");
            }
            for c in &rep.conflicts {
                println!("  CONFLICT: {c} changed on both sides; the server version is in {c}.server");
            }
        }
        Cmd::Watch { dir, project } => {
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            println!("watching {} -> {}/{name} (Ctrl+C to stop)", dir.display(), cli.server);
            let mut last = None;
            loop {
                let fp = remote::fingerprint(&dir)?;
                if last.as_ref() != Some(&fp) {
                    if last.is_some() || remote::load_state(&dir).project.is_empty() {
                        match remote::push(&r, &dir, &name, "watch") {
                            Ok(rep) => {
                                if let Some(rev) = rep.revision {
                                    println!("revision {rev}: {} uploaded, {} deleted", rep.uploaded, rep.deleted);
                                }
                            }
                            Err(e) => eprintln!("push failed: {e:#}"),
                        }
                    }
                    last = Some(fp);
                }
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
        }
        Cmd::Project { cmd } => {
            let r = remote::Remote::new(&cli.server);
            match cmd {
                ProjectCmd::List => {
                    for p in r.get_json("/api/projects")?.as_array().cloned().unwrap_or_default() {
                        println!("{:24} {:4} files  revision {}", p["name"].as_str().unwrap_or(""), p["files"], p["head"]);
                    }
                }
                ProjectCmd::Create { name } => {
                    r.send_json("POST", "/api/projects", &serde_json::json!({"name": name}))?;
                    println!("created {name}");
                }
                ProjectCmd::Delete { name } => {
                    r.delete(&format!("/api/projects/{name}"))?;
                    println!("deleted {name}");
                }
                ProjectCmd::Files { name, revision } => {
                    let q = revision.map(|r| format!("?revision={r}")).unwrap_or_default();
                    let j = r.get_json(&format!("/api/projects/{name}/files{q}"))?;
                    for f in j["files"].as_array().cloned().unwrap_or_default() {
                        println!("{:8} {}  {}", f["size"], &f["sha256"].as_str().unwrap_or("")[..12], f["path"].as_str().unwrap_or(""));
                    }
                }
                ProjectCmd::History { name, limit } => {
                    for h in r.get_json(&format!("/api/projects/{name}/history?limit={limit}"))?.as_array().cloned().unwrap_or_default() {
                        println!("r{:<6} {:5} {}", h["id"], h["source"].as_str().unwrap_or(""), h["message"].as_str().unwrap_or(""));
                    }
                }
                ProjectCmd::Rename { name, to } => {
                    r.send_json("POST", &format!("/api/projects/{name}/rename"), &serde_json::json!({"to": to}))?;
                    println!("renamed {name} to {to}");
                    if remote::load_state(std::path::Path::new(".")).project == name {
                        println!("note: this directory syncs with `{name}`; use -p {to} (or edit .swb/state.json)");
                    }
                }
                ProjectCmd::Copy { name, to, revision } => {
                    let j = r.send_json("POST", &format!("/api/projects/{name}/copy"), &serde_json::json!({"to": to, "revision": revision}))?;
                    println!("copied {name} to {to} ({} files)", j["files"]);
                }
                ProjectCmd::Builds { name, limit } => {
                    for b in r.get_json(&format!("/api/projects/{name}/builds?limit={limit}"))?.as_array().cloned().unwrap_or_default() {
                        println!("build {:<5} r{:<6} {}", b["id"], b["revision"], if b["ok"] == true { "ok" } else { "FAILED" });
                    }
                }
                ProjectCmd::Restore { name, revision } => {
                    let j = r.send_json("POST", &format!("/api/projects/{name}/restore"), &serde_json::json!({"revision": revision}))?;
                    println!("restored r{revision} as revision {}", j["revision"]["id"]);
                }
                ProjectCmd::Export { name, out, revision } => {
                    let f = if out.to_string_lossy().ends_with(".zip") { "zip" } else { "tar.gz" };
                    let q = revision.map(|r| format!("&revision={r}")).unwrap_or_default();
                    let bytes = r.get_bytes(&format!("/api/projects/{name}/archive?format={f}{q}"))?;
                    std::fs::write(&out, &bytes)?;
                    println!("{name} -> {} ({} bytes)", out.display(), bytes.len());
                }
                ProjectCmd::Import { name, archive, replace } => {
                    r.ensure_project(&name)?;
                    let bytes = std::fs::read(&archive)?;
                    let j = r.post_bytes(&format!("/api/projects/{name}/archive?replace={replace}"), &bytes)?;
                    println!("{name}: revision {}, {} files", j["revision"]["id"], j["files"]);
                }
            }
        }
        Cmd::Build { file, out, remote: true, project, no_push, force } => {
            let dir = file.unwrap_or_else(|| PathBuf::from("."));
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            let j = remote_build(&r, &dir, &name, !no_push, force)?;
            if j["report"]["ok"] != true {
                anyhow::bail!("build {} failed", j["build"]["id"]);
            }
            for f in j["files"].as_array().cloned().unwrap_or_default() {
                let path = f["path"].as_str().unwrap_or_default();
                swb_store::validate_path(path)?;
                let data = r.get_bytes(&format!("/api/projects/{name}/builds/{}/files/{path}", j["build"]["id"]))?;
                let p = out.join(path);
                std::fs::create_dir_all(p.parent().unwrap())?;
                std::fs::write(&p, data)?;
                println!("  -> {}", p.display());
            }
        }
        Cmd::Export { dir, out, project, build } => {
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            let f = if out.to_string_lossy().ends_with(".zip") { "zip" } else { "tar.gz" };
            let b = build.map(|b| b.to_string()).unwrap_or_else(|| "latest".into());
            let bytes = r.get_bytes(&format!("/api/projects/{name}/builds/{b}/archive?format={f}"))?;
            std::fs::write(&out, &bytes)?;
            println!("{name} build {b} -> {} ({} bytes); unpack into the game's data folder", out.display(), bytes.len());
        }
        Cmd::Telemetry { port, out, local } => {
            let remote = (!local).then(|| remote::Remote::new(&cli.server));
            telemetry::run(port, &out, remote, &cli.server)?;
        }
        Cmd::Install { project, dir, push, build, game_dir } => {
            let game = match game_dir {
                Some(d) => d,
                None => default_game_dir().ok_or_else(|| anyhow::anyhow!("give the game's data folder: --game-dir or SWB_GAME_DIR"))?,
            };
            if !game.is_dir() {
                anyhow::bail!("{} is not a folder (the game's data folder holds vehicles/ and microprocessors/; give --game-dir)", game.display());
            }
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            let j = match build {
                Some(b) => r.get_json(&format!("/api/projects/{name}/builds/{b}"))?,
                None => remote_build(&r, &dir, &name, push, false)?,
            };
            if j["report"]["ok"] != true && j["build"]["ok"] != true {
                anyhow::bail!("build {} failed", j["build"]["id"]);
            }
            let id = &j["build"]["id"];
            let mut addons = std::collections::BTreeSet::new();
            for f in j["files"].as_array().cloned().unwrap_or_default() {
                let path = f["path"].as_str().or(f.as_str()).unwrap_or_default();
                swb_store::validate_path(path)?;
                let data = r.get_bytes(&format!("/api/projects/{name}/builds/{id}/files/{path}"))?;
                if let Some(rest) = path.strip_prefix("missions/") {
                    addons.insert(rest.split('/').next().unwrap_or_default().to_string());
                }
                let p = path.split('/').fold(game.clone(), |p, seg| p.join(seg));
                std::fs::create_dir_all(p.parent().unwrap())?;
                std::fs::write(&p, data)?;
                println!("  -> {}", p.display());
            }
            println!("{name} build {id} installed; in game open it from the workbench's saved vehicles");
            for a in &addons {
                println!("addon {a}: enable it when creating a new save (the game reads addons at start: restart it if it runs)");
            }
        }
        Cmd::Run { vehicle, dir, project, build } => {
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            if build {
                let j = remote_build(&r, &dir, &name, true, false)?;
                if j["report"]["ok"] != true {
                    anyhow::bail!("build {} failed", j["build"]["id"]);
                }
            }
            let j = r.send_json("POST", "/api/sessions", &serde_json::json!({"project": name, "vehicle": vehicle}))?;
            let id = j["id"].as_str().unwrap_or_default();
            println!("session {id}: {}/?session={id}", cli.server.trim_end_matches('/'));
        }
        Cmd::Test { dir, filter, remote: true, project, verbose, trace, .. } => {
            let r = remote::Remote::new(&cli.server);
            let name = remote::project_name(&dir, project);
            let rep = remote::push(&r, &dir, &name, "test from cli")?;
            if let Some(rev) = rep.revision {
                println!("{name}: pushed revision {rev}");
            }
            let j = r.send_json("POST", &format!("/api/projects/{name}/test"), &serde_json::json!({"filter": filter}))?;
            if let Some(e) = j["error"].as_str() {
                for d in j["report"]["diagnostics"].as_array().cloned().unwrap_or_default() {
                    eprintln!("{}:{}:{}: {}: {}", d["path"].as_str().unwrap_or(""), d["line"], d["col"], d["severity"].as_str().unwrap_or(""), d["message"].as_str().unwrap_or(""));
                }
                anyhow::bail!("{e}");
            }
            let tests: Vec<swb_server::testing::TestView> = serde_json::from_value(j["tests"].clone())?;
            println!("build {} of r{}", j["build"]["id"], j["build"]["revision"]);
            if !print_tests(&tests, verbose, trace) {
                std::process::exit(1);
            }
        }
        Cmd::Test { dir, filter, verbose, trace, csv, engine, site, port, .. } => {
            if csv.is_some() {
                swb_sim::scenario::TRACE_EVERY.store(1, std::sync::atomic::Ordering::Relaxed);
            }
            let cat = load_catalog(&cli.catalog)?;
            let (vehicles, tests, cfg) = local_project(&dir, &cat)?;
            let sum = match engine.as_str() {
                "sim" => swb_server::testing::run(&tests, &vehicles, &cat, &cfg, filter.as_deref()),
                "game" => {
                    use swb_gamehost::{Agent, engine::Site, server};
                    let site = match site {
                        None => Site::StartTile,
                        Some(s) => {
                            let v: Vec<f64> = s.split(',').map(|x| x.trim().parse()).collect::<Result<_, _>>()?;
                            anyhow::ensure!(v.len() == 3, "--site x,y,z");
                            Site::At([v[0], v[1], v[2]])
                        }
                    };
                    let paths = server::Paths::default_paths()?;
                    let mut running = None;
                    let mut agent = match Agent::connect(port) {
                        Ok(a) => a,
                        Err(_) => {
                            eprintln!("starting the game server (Wine)...");
                            let (srv, a) = server::start(&paths, port)?;
                            running = Some(srv);
                            a
                        }
                    };
                    let sum = swb_server::testing::run_each(&tests, &vehicles, filter.as_deref(), &mut |path, t, name, v| {
                        swb_gamehost::run_test(&mut agent, &paths, path, t, name, v, &cat, site)
                    });
                    drop(running);
                    sum
                }
                other => anyhow::bail!("unknown engine `{other}` (sim or game)"),
            };
            let views: Vec<swb_server::testing::TestView> = serde_json::from_value(serde_json::to_value(&sum.tests)?)?;
            if let Some(dir) = &csv {
                write_trace_csv(dir, &views)?;
            }
            if !print_tests(&views, verbose, trace) {
                std::process::exit(1);
            }
        }
        Cmd::Build { file, out, .. } => {
            let Some(file) = file else { anyhow::bail!("give a .swbl file, or --remote for the project") };
            let cat = load_catalog(&cli.catalog)?;
            let o = compile(&file, &cat)?;
            for (name, v) in &o.vehicles {
                let p = out.join("vehicles").join(format!("{}.xml", safe_name(name)));
                std::fs::create_dir_all(p.parent().unwrap())?;
                std::fs::write(&p, v.to_xml())?;
                println!("vehicle {name}: {} parts, {} bodies, {} wires -> {}", v.component_count(), v.bodies.len(), v.links.len(), p.display());
            }
            for (name, m) in &o.microcontrollers {
                let p = out.join("microprocessors").join(format!("{}.xml", safe_name(name)));
                std::fs::create_dir_all(p.parent().unwrap())?;
                std::fs::write(&p, m.to_xml())?;
                println!("microcontroller {name}: {} components -> {}", m.components.len() + m.bridges.len(), p.display());
            }
        }
        Cmd::Inspect { file, wires, pipes } => {
            let cat = load_catalog(&cli.catalog)?;
            let v = swb_vehicle::Vehicle::load(&file)?;
            let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
            let mut mass = 0.0;
            for (_, c) in v.components() {
                *counts.entry(c.part.as_str()).or_default() += 1;
                mass += cat.part(&c.part).map(|p| p.mass).unwrap_or(0.0);
            }
            println!("{}: {} parts on {} bodies, mass {mass}", file.display(), v.component_count(), v.bodies.len());
            for (k, n) in &counts {
                let title = cat.part(k).map(|p| p.title.as_str()).unwrap_or("UNKNOWN PART");
                println!("  {n:5} x {k} ({title})");
            }
            for (_, c) in v.components() {
                if let Some(m) = &c.microcontroller {
                    println!("  microcontroller \"{}\" {}x{}: {} components, ports: {}", m.name, m.width, m.length, m.components.len(),
                        m.nodes.iter().map(|n| format!("{} {} {}", if n.input { "in" } else { "out" }, n.ty.name(), n.label)).collect::<Vec<_>>().join(", "));
                }
            }
            let (ok, bad) = v.resolve_links(&cat);
            println!("wires: {} resolved, {} unresolved", ok.len(), bad.len());
            for b in &bad {
                println!("  ! {b}");
            }
            if wires {
                for l in &ok {
                    let name = |r: swb_vehicle::NodeRef| {
                        let c = v.component(r.comp);
                        let label = c.microcontroller.as_ref().map(|m| m.nodes[r.node].label.clone())
                            .or_else(|| cat.part(&c.part).map(|p| p.nodes[r.node].label.clone())).unwrap_or_default();
                        format!("{}@{:?}.{}", c.part, c.vp, label)
                    };
                    println!("  {:9} {} -- {}", l.ty.name(), name(l.a), name(l.b));
                }
            }
            if pipes {
                let nets = swbl::pipes::networks(&v, &cat);
                let groups = nets.groups();
                println!("pipe networks with part nodes: {}", groups.len());
                for (n, ends) in groups {
                    let kind = if ends.iter().all(|&i| nets.ends[i].kind == 1) { "power" } else if ends.iter().all(|&i| nets.ends[i].kind == 2) { "fluid" } else { "MIXED" };
                    println!("  {kind} network, {} pipes:", nets.pipe_count(n));
                    for i in ends {
                        let e = &nets.ends[i];
                        let c = v.component(e.comp);
                        let label = cat.part(&c.part).and_then(|p| e.node.map(|k| p.nodes[k].label.clone())).unwrap_or_default();
                        println!("    {}@{:?} {}  (voxel {:?} facing {:?})", c.part, c.vp, label, e.voxel, e.dir);
                    }
                }
            }
        }
        Cmd::Decompile { file, out, graphs } => {
            let cat = load_catalog(&cli.catalog)?;
            if graphs {
                let doc = swb_xml::parse(&std::fs::read_to_string(&file)?)?;
                if matches!(doc.root.name.as_str(), "microprocessor" | "microprocessor_definition") {
                    let mc = swb_vehicle::Microcontroller::from_element(&doc.root)?;
                    let dest = out.unwrap_or_else(|| file.with_extension("swmc"));
                    if let Some(dir) = dest.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    std::fs::write(&dest, swbl::syntax::graph::source(&mc))?;
                    println!("{} -> {}", file.display(), dest.display());
                    return Ok(());
                }
            }
            let v = swb_vehicle::Vehicle::load(&file)?;
            let name = file.file_stem().unwrap().to_string_lossy().to_string();
            let d = swbl::decompile::decompile_with_graphs(&v, &cat, &name, graphs);
            let out = out.unwrap_or_else(|| file.with_extension("swbl"));
            let dir = out.parent().unwrap_or(std::path::Path::new("."));
            std::fs::create_dir_all(dir)?;
            for (f, xml) in &d.microcontrollers {
                std::fs::write(dir.join(f), xml)?;
            }
            std::fs::write(&out, &d.source)?;
            for n in &d.notes {
                eprintln!("note: {n}");
            }
            println!("{} -> {} ({} lines, {} microcontrollers)", file.display(), out.display(), d.source.lines().count(), d.microcontrollers.len());
        }
        Cmd::Sim { file, seconds, controls, water, ground, params, csv, every, signals } => {
            let cat = load_catalog(&cli.catalog)?;
            let v = swb_server::session::load_vehicle(&file.to_string_lossy(), &cat)?;
            let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&cat), ..Default::default() };
            cfg.water = water;
            cfg.ground = if ground == "none" { None } else { Some(ground.parse()?) };
            if let Some(p) = params {
                cfg.params = serde_json::from_str(&std::fs::read_to_string(p)?)?;
            }
            let mut w = swb_sim::World::new(cfg);
            let name = file.file_stem().unwrap().to_string_lossy().to_string();
            let i = w.spawn(&v, &cat, &name)?;
            for wmsg in &w.vehicles[i].warnings {
                eprintln!("warning: {wmsg}");
            }
            for c in &controls {
                let (k, x) = c.split_once('=').ok_or_else(|| anyhow::anyhow!("--control wants name=value"))?;
                if !w.vehicles[i].set_control(k, x.parse()?) {
                    let names: Vec<String> = w.vehicles[i].control_list().into_iter().map(|c| c.name).collect();
                    anyhow::bail!("no control `{k}`; controls: {}", names.join(", "));
                }
            }
            let filt: Vec<String> = signals.map(|s| s.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default();
            let keep = |k: &str| filt.is_empty() || filt.iter().any(|f| k.contains(f.as_str()));
            let mut out = csv.map(std::fs::File::create).transpose()?;
            let ticks = (seconds * 60.0).round() as u64;
            anyhow::ensure!(ticks <= swb_sim::MAX_TICKS, "--seconds: at most {} (an hour of game time)", swb_sim::MAX_TICKS / 60);
            let t0 = std::time::Instant::now();
            let mut header: Option<Vec<String>> = None;
            for t in 0..=ticks {
                if t % every == 0 {
                    if let Some(f) = out.as_mut() {
                        use std::io::Write;
                        let sig = w.vehicles[i].signals();
                        let p = w.vehicle_position(i);
                        let h = header.get_or_insert_with(|| sig.keys().filter(|k| keep(k)).cloned().collect());
                        if t == 0 {
                            writeln!(f, "time,x,y,z,{}", h.join(","))?;
                        }
                        let vals: Vec<String> = h.iter().map(|k| sig.get(k).map(|v| v.to_string()).unwrap_or_default()).collect();
                        writeln!(f, "{:.4},{},{},{},{}", w.time(), p[0], p[1], p[2], vals.join(","))?;
                    }
                }
                if t < ticks {
                    w.step();
                }
            }
            let wall = t0.elapsed().as_secs_f64();
            let p = w.vehicle_position(i);
            println!("{name}: {seconds} s simulated in {wall:.2} s ({:.0}x real time)", seconds / wall.max(1e-9));
            println!("position x {:.2}  y {:.2}  z {:.2}", p[0], p[1], p[2]);
            for (k, x) in w.vehicles[i].signals() {
                if keep(&k) {
                    println!("  {k:40} {x:.4}");
                }
            }
            for e in &w.vehicles[i].script_errors {
                eprintln!("script error: {e}");
            }
            if !w.vehicles[i].http_log.is_empty() {
                println!("  ({} HTTP requests from scripts)", w.vehicles[i].http_log.len());
            }
        }
        Cmd::Serve { file, host, port, db, water, ground, paused, downloads, telemetry } => {
            let cat = load_catalog(&cli.catalog)?;
            let store = swb_store::Store::open(&db)?;
            println!("projects: {} ({} projects)", db.display(), store.projects()?.len());
            let mut app = swb_server::App::new(cat, store);
            if let Some(d) = downloads {
                println!("downloads: {}", d.display());
                app.downloads = Some(d);
            }
            let tel = telemetry.unwrap_or_else(|| db.parent().unwrap_or(std::path::Path::new(".")).join("telemetry"));
            println!("telemetry: {}  (POST /api/telemetry/<name>, GET /log<name>?d=...)", tel.display());
            app.telemetry = Some(tel);
            if let Some(f) = file {
                let mut config = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(&app.cat), ..Default::default() };
                config.water = water;
                config.ground = if ground == "none" { None } else { Some(ground.parse()?) };
                let id = app.create(swb_server::session::SessionSpec { vehicle: f.to_string_lossy().to_string(), project: None, build: None, config: Some(config), paused })?;
                println!("session {id}: {}", f.display());
            }
            let addr: std::net::SocketAddr = format!("{host}:{port}").parse()?;
            println!("swb simulator: http://{addr}/   (API under /api, Ctrl+C to stop)");
            tokio::runtime::Runtime::new()?.block_on(swb_server::serve(app, addr))?;
        }
        Cmd::Check { file } => {
            let cat = load_catalog(&cli.catalog)?;
            let o = compile(&file, &cat)?;
            println!("ok: {} vehicles, {} microcontrollers", o.vehicles.len(), o.microcontrollers.len());
        }
        Cmd::Catalog { cmd } => match cmd {
            CatalogCmd::Import { game_dir, out } => {
                let c = swb_catalog::import(&game_dir)?;
                c.save(&out)?;
                println!("{} parts, {} constants -> {}", c.parts.len(), c.constants.len(), out.display());
            }
            CatalogCmd::Learn { paths } => {
                let path = cli.catalog.clone().unwrap_or_else(Catalog::default_path);
                let mut c = Catalog::load(&path)?;
                let mut files = vec![];
                for p in &paths {
                    collect_xml(p, &mut files);
                }
                let vehicles: Vec<_> = files.iter().filter_map(|f| swb_vehicle::Vehicle::load(f).ok()).collect();
                let n = swb_vehicle::learn::learn_props(&mut c, &vehicles);
                let f = swb_vehicle::learn::inherit_family_props(&mut c);
                c.save(&path)?;
                println!("learned properties for {n} parts from {} vehicles, {f} more from their size siblings -> {}", vehicles.len(), path.display());
            }
            CatalogCmd::Search { query } => {
                let c = load_catalog(&cli.catalog)?;
                for p in c.search(&query) {
                    println!("{:32} {}{}", p.id, p.title, if p.deprecated() { "  (deprecated)" } else { "" });
                }
            }
            CatalogCmd::Show { id } => {
                let c = load_catalog(&cli.catalog)?;
                let p = c.part(&id).ok_or_else(|| anyhow::anyhow!("no part `{id}`"))?;
                println!("{} — {}{}\n  {}", p.id, p.title, if p.deprecated() { " (deprecated: not in the editor)" } else { "" }, p.short_description);
                println!("  mass {}  voxels {}  bounds {:?}..{:?}", p.mass, p.voxels.len(), p.voxel_min, p.voxel_max);
                if let Some(ch) = &p.child {
                    println!("  child part {} at {:?}", ch.part, ch.voxel_location);
                }
                for (k, sp) in &p.props {
                    println!("  prop {k} ({:?}) default {:?}", sp.kind, sp.default.as_deref().or(sp.template.as_deref()).unwrap_or(""));
                }
                for n in &p.nodes {
                    println!(
                        "  {:>3} {:9} {:24} at {:?} face {}",
                        if n.input { "in" } else { "out" },
                        n.ty.name(),
                        n.label,
                        n.pos,
                        n.orientation
                    );
                }
            }
        },
    }
    Ok(())
}

fn collect_xml(p: &std::path::Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                collect_xml(&e.path(), out);
            }
        }
    } else if p.extension().is_some_and(|x| x == "xml") {
        out.push(p.to_path_buf());
    }
}

/// Compiles every .swbl/.swmc file of a project directory; returns its vehicles, its tests and
/// the simulation settings of its swb.toml.
fn local_project(dir: &std::path::Path, cat: &Catalog) -> Result<(Vec<(String, swb_vehicle::Vehicle)>, Vec<(String, String)>, swb_sim::SimConfig)> {
    let mut vehicles = vec![];
    let mut tests = vec![];
    let mut stack = vec![dir.to_path_buf()];
    let mut entries = vec![];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let p = e?.path();
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            if name.starts_with('.') || name == "out" || name == "target" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = p.strip_prefix(dir).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            if rel.ends_with(".swbl") || rel.ends_with(".swmc") {
                entries.push(p);
            } else if swb_server::testing::is_test(&rel) {
                tests.push((rel, std::fs::read_to_string(&p)?));
            }
        }
    }
    entries.sort();
    for p in entries {
        let o = match swbl::compile_file(&p, cat) {
            Ok(o) => o,
            Err(d) => anyhow::bail!("{d}"),
        };
        vehicles.extend(o.vehicles);
    }
    let manifest = std::fs::read_to_string(dir.join("swb.toml")).unwrap_or_default();
    let mut cfg = swb_sim::SimConfig { params: swb_sim::Params::from_catalog(cat), ..Default::default() };
    swb_server::projects::apply_manifest(&mut cfg, &manifest).map_err(|e| anyhow::anyhow!(e))?;
    Ok((vehicles, tests, cfg))
}

/// Prints test results; true when all passed.
/// One CSV per test: a time column, then every traced signal (empty where it was not sampled).
fn write_trace_csv(dir: &Path, tests: &[swb_server::testing::TestView]) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    for t in tests {
        let stem = Path::new(&t.file).file_stem().and_then(|s| s.to_str()).unwrap_or("test");
        let names: Vec<&String> = t.trace.keys().collect();
        let mut rows: std::collections::BTreeMap<i64, Vec<Option<f32>>> = Default::default();
        for (k, n) in names.iter().enumerate() {
            for (time, x) in &t.trace[*n] {
                let key = (time * 1e4).round() as i64;
                rows.entry(key).or_insert_with(|| vec![None; names.len()])[k] = Some(*x);
            }
        }
        let mut out = String::from("t");
        for n in &names {
            out += &format!(",{n}");
        }
        out.push('\n');
        for (key, vals) in rows {
            out += &format!("{:.4}", key as f64 / 1e4);
            for v in vals {
                out.push(',');
                if let Some(x) = v {
                    out += &x.to_string();
                }
            }
            out.push('\n');
        }
        std::fs::write(dir.join(format!("{stem}.csv")), out)?;
    }
    Ok(())
}

fn print_tests(tests: &[swb_server::testing::TestView], verbose: bool, trace: bool) -> bool {
    let mut passed = 0;
    for t in tests {
        let mark = if t.ok { "ok  " } else { "FAIL" };
        println!("{mark} {}  ({}, {:.1} s simulated)", t.name, t.file, t.seconds);
        if verbose || !t.ok {
            for (step, c, v, ok) in &t.checks {
                println!("       step {step}: {c}   [{v:.3}] {}", if *ok { "ok" } else { "FAILED" });
            }
        }
        for f in &t.failures {
            if !f.condition.is_empty() && t.checks.iter().any(|c| c.1 == f.condition && c.0 == f.step) {
                continue;
            }
            let what = if f.condition.is_empty() { String::new() } else { format!("{}: ", f.condition) };
            println!("       step {}: {what}{}", f.step, f.message);
        }
        if trace && !t.trace.is_empty() {
            let names: Vec<&String> = t.trace.keys().collect();
            // Rows by time (signals can start in later steps), every 0.5 s.
            let mut rows: std::collections::BTreeMap<i64, Vec<Option<f32>>> = Default::default();
            for (k, n) in names.iter().enumerate() {
                for (time, x) in &t.trace[*n] {
                    let key = (time * 10.0).round() as i64;
                    if key % 5 == 0 {
                        rows.entry(key).or_insert_with(|| vec![None; names.len()])[k] = Some(*x);
                    }
                }
            }
            println!("       {:>6}  {}", "t", names.iter().map(|n| format!("{n:>16}")).collect::<Vec<_>>().join(" "));
            for (key, vals) in rows {
                let row: Vec<String> = vals.iter().map(|v| v.map(|x| format!("{x:>16.3}")).unwrap_or_else(|| format!("{:>16}", "-"))).collect();
                println!("       {:>6.1}  {}", key as f64 / 10.0, row.join(" "));
            }
        }
        passed += t.ok as usize;
    }
    println!("{passed} passed, {} failed", tests.len() - passed);
    passed == tests.len()
}

fn compile(file: &std::path::Path, cat: &Catalog) -> Result<swbl::Output> {
    match swbl::compile_file(file, cat) {
        Ok(o) => {
            for w in &o.warnings {
                eprintln!("{w}\n");
            }
            Ok(o)
        }
        Err(d) => {
            eprintln!("{d}");
            std::process::exit(1);
        }
    }
}

/// Pushes (optionally), builds on the server and prints diagnostics like a compiler.
fn remote_build(r: &remote::Remote, dir: &std::path::Path, name: &str, push: bool, force: bool) -> Result<serde_json::Value> {
    if push {
        let rep = remote::push(r, dir, name, "build from cli")?;
        if let Some(rev) = rep.revision {
            println!("{name}: pushed revision {rev}");
        }
    }
    let j = r.send_json("POST", &format!("/api/projects/{name}/build"), &serde_json::json!({"force": force}))?;
    let rep = &j["report"];
    for d in rep["diagnostics"].as_array().cloned().unwrap_or_default() {
        eprintln!("{}:{}:{}: {}: {}", d["path"].as_str().unwrap_or(""), d["line"], d["col"], d["severity"].as_str().unwrap_or(""), d["message"].as_str().unwrap_or(""));
    }
    let reused = if j["reused"] == true { ", reused" } else { "" };
    println!(
        "build {} of r{}: {} ({} compiled, {} cached{reused})",
        j["build"]["id"],
        j["build"]["revision"],
        if rep["ok"] == true { "ok" } else { "FAILED" },
        rep["compiled"],
        rep["cached"]
    );
    for a in rep["artifacts"].as_array().cloned().unwrap_or_default() {
        println!("  {} {:20} {}  (from {})", a["kind"].as_str().unwrap_or(""), a["name"].as_str().unwrap_or(""), a["path"].as_str().unwrap_or(""), a["source"].as_str().unwrap_or(""));
    }
    Ok(j)
}

/// The game's data folder: %APPDATA%\Stormworks\data on Windows.
fn default_game_dir() -> Option<PathBuf> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Some(PathBuf::from(appdata).join("Stormworks").join("data"));
    }
    // Steam on Linux runs the game under Proton, in a per-game prefix.
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [".local/share/Steam", ".steam/steam"]
        .iter()
        .map(|s| home.join(s).join("steamapps/compatdata/573090/pfx/drive_c/users/steamuser/AppData/Roaming/Stormworks/data"))
        .find(|p| p.is_dir())
}

fn safe_name(n: &str) -> String {
    n.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}
