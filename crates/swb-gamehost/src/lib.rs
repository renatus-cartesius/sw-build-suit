//! Client for the swb-gamehost agent.
//!
//! The agent (`dll/agent.c`) runs inside the Stormworks dedicated server in place of
//! `steam_api64.dll` and controls its main loop: `mode realtime|free|lockstep` and `step N`
//! (exactly N ticks, replying once they completed). `dev-run.sh` prepares a work folder from
//! the installed game and starts the server under Wine. Reverse-engineering notes and tools
//! are in `re/`; anything they produce goes to `out/gamehost/` and is never committed.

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
