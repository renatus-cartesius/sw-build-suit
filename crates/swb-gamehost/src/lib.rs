//! The game's own simulation as a test engine.
//!
//! The agent (`dll/agent.c`) runs inside the Stormworks dedicated server in place of
//! `steam_api64.dll`: it steps the game tick by tick (`mode lockstep`, `step N`), streams the
//! world around a chosen point without a player (`focus`), runs Lua inside the harness addon
//! (`addon/`) and reads the vehicles' logic slots. [`server`] starts the server under Wine;
//! [`engine`] runs scenario tests on it. Reverse-engineering notes and tools are in `re/`;
//! anything taken from or derived from the game goes to `out/gamehost/` and is never committed.

pub mod engine;
pub mod server;

use anyhow::{Context, Result, bail};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

/// A connection to the agent's command port (127.0.0.1:18800 by default).
pub struct Agent {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Agent {
    pub fn connect(port: u16) -> Result<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port)).context("connecting to the gamehost agent")?;
        stream.set_nodelay(true)?;
        Ok(Self { reader: BufReader::new(stream.try_clone()?), writer: stream })
    }

    /// Sends one command and returns its one-line reply; replies starting with `error` fail.
    pub fn command(&mut self, cmd: &str) -> Result<String> {
        writeln!(self.writer, "{cmd}")?;
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            bail!("agent closed the connection");
        }
        let line = line.trim_end().to_string();
        if line.starts_with("error") {
            bail!("agent: {line}");
        }
        Ok(line)
    }

    /// Runs exactly `n` ticks in lockstep and returns the total completed tick count.
    pub fn step(&mut self, n: u64) -> Result<u64> {
        let reply = self.command(&format!("step {n}"))?;
        reply.strip_prefix("ticks=").and_then(|t| t.parse().ok()).context("unexpected step reply")
    }
}

/// Runs one scenario test of a vehicle on the game: writes the vehicle file where the server
/// loads it, spawns it at the site, runs the steps and removes it again.
pub fn run_test(
    agent: &mut Agent,
    paths: &server::Paths,
    file: &str,
    t: &swb_sim::scenario::Test,
    vehicle_name: &str,
    v: &swb_vehicle::Vehicle,
    cat: &swb_catalog::Catalog,
    site: engine::Site,
) -> swb_sim::scenario::TestReport {
    use swb_sim::scenario;
    if !t.object.is_empty() {
        return scenario::failed(file, t, vehicle_name, "test objects are not supported on the game engine yet".into());
    }
    if !t.sim.is_empty() {
        return scenario::failed(file, t, vehicle_name, "`sim` parameters apply to the simulator only".into());
    }
    let prep = (|| -> Result<_> {
        // The simulator's layout names the parts and nodes, and gives the spawn point.
        let mut w = swb_sim::World::new(swb_sim::SimConfig::default());
        w.spawn(v, cat, vehicle_name)?;
        let sim = &w.vehicles[0];
        let (layout, aliases, spawn) = (sim.layout(), sim.aliases(), sim.spawn);
        let dir = paths.vehicles()?;
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("swb_test.xml"), v.to_xml())?;
        Ok((layout, aliases, spawn))
    })();
    let (layout, aliases, spawn) = match prep {
        Ok(x) => x,
        Err(e) => return scenario::failed(file, t, vehicle_name, format!("{e:#}")),
    };
    let mut e = match engine::GameEngine::spawn(agent, "swb_test", &layout, &aliases, spawn, site) {
        Ok(e) => e,
        Err(e) => return scenario::failed(file, t, vehicle_name, format!("game: {e:#}")),
    };
    let rep = scenario::run_on(&mut e, file, t, vehicle_name);
    let _ = e.despawn();
    rep
}
