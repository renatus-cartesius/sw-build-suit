//! Starting the dedicated server under Wine with the agent and the harness addon.
//!
//! Everything taken from the game install (the server executable, its DLLs, `rom/`) goes to a
//! work folder under `out/gamehost/`, which git ignores; nothing from the game enters the
//! repository.

use crate::Agent;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Where things are: the game install, the repository and the output folder.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Stormworks install (contains server64.exe and rom/).
    pub game: PathBuf,
    /// Repository root (for the agent sources and the harness addon).
    pub repo: PathBuf,
    /// Work folder, Wine prefix and logs: `<repo>/out/gamehost` by default.
    pub out: PathBuf,
}

impl Paths {
    /// `STORMWORKS_DIR` or the default Steam location on Linux; the repository this crate was
    /// built from.
    pub fn default_paths() -> Result<Self> {
        let game = match std::env::var_os("STORMWORKS_DIR") {
            Some(d) => PathBuf::from(d),
            None => {
                let home = std::env::var_os("HOME").context("HOME is not set")?;
                PathBuf::from(home).join(".local/share/Steam/steamapps/common/Stormworks")
            }
        };
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
        let out = repo.join("out/gamehost");
        Ok(Self { game, repo, out })
    }

    pub fn prefix(&self) -> PathBuf {
        self.out.join("prefix")
    }

    fn work(&self) -> PathBuf {
        self.out.join("work")
    }

    /// The server's `%APPDATA%/Stormworks` inside the prefix.
    pub fn appdata(&self) -> Result<PathBuf> {
        let user = std::env::var("USER").context("USER is not set")?;
        Ok(self.prefix().join("drive_c/users").join(user).join("AppData/Roaming/Stormworks"))
    }

    /// Folder `server.spawnVehicleSavefile(m, name)` loads `<name>.xml` from.
    pub fn vehicles(&self) -> Result<PathBuf> {
        Ok(self.appdata()?.join("data/vehicles"))
    }
}

const CONFIG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<server_data port="25564" name="swb-gamehost" seed="1" save_name="swb_gamehost" max_players="1" password="swb" base_island="data/tiles/island12.xml" infinite_resources="true" infinite_batteries="false" infinite_fuel="false" vehicle_damage="false" player_damage="false" npc_damage="false" lightning="false" override_weather="true" override_time="true" override_wind="true" wildlife_enabled="false" unlock_components="true">
	<admins/>
	<authorized/>
	<blacklist/>
	<whitelist/>
	<playlists>
		<path path="data/missions/swb_harness"/>
	</playlists>
	<mods/>
</server_data>
"#;

/// Builds the agent, prepares the work folder and the Wine prefix (once) and writes the server
/// configuration and the harness addon.
pub fn prepare(p: &Paths) -> Result<()> {
    let dll = p.repo.join("crates/swb-gamehost/dll");
    let st = Command::new("make").arg("-s").arg("-C").arg(&dll).arg(format!("OUT={}", p.out.display())).status().context("running make for the agent DLL")?;
    if !st.success() {
        bail!("building the agent DLL failed (needs x86_64-w64-mingw32-gcc)");
    }
    let work = p.work();
    std::fs::create_dir_all(&work)?;
    for f in ["server64.exe", "steamclient64.dll", "tier0_s64.dll", "vstdlib_s64.dll", "steam_appid.txt"] {
        copy_if_newer(&p.game.join(f), &work.join(f))?;
    }
    copy_if_newer(&p.game.join("steam_api64.dll"), &work.join("steam_api64_real.dll"))?;
    std::fs::copy(p.out.join("steam_api64.dll"), work.join("steam_api64.dll"))?;
    let rom = work.join("rom");
    if std::fs::symlink_metadata(&rom).is_err() {
        // The server runs under Wine, so this path is only taken on Unix hosts.
        #[cfg(unix)]
        std::os::unix::fs::symlink(p.game.join("rom"), &rom)?;
        #[cfg(not(unix))]
        bail!("the game engine runs the dedicated server under Wine: Linux only");
    }
    if !p.prefix().join("drive_c").exists() {
        let st = Command::new("wineboot").arg("-i").env("WINEPREFIX", p.prefix()).env("WINEDEBUG", "-all").stdout(Stdio::null()).stderr(Stdio::null()).status()?;
        if !st.success() {
            bail!("wineboot failed");
        }
    }
    let app = p.appdata()?;
    std::fs::create_dir_all(app.join("data/vehicles"))?;
    let addon = app.join("data/missions/swb_harness");
    std::fs::create_dir_all(&addon)?;
    for f in ["playlist.xml", "script.lua"] {
        std::fs::copy(p.repo.join("crates/swb-gamehost/addon").join(f), addon.join(f))?;
    }
    std::fs::write(app.join("server_config.xml"), CONFIG)?;
    Ok(())
}

fn copy_if_newer(from: &Path, to: &Path) -> Result<()> {
    let newer = match (std::fs::metadata(from), std::fs::metadata(to)) {
        (Ok(a), Ok(b)) => a.modified()? > b.modified()?,
        (Ok(_), Err(_)) => true,
        (Err(e), _) => return Err(e).with_context(|| format!("{}", from.display())),
    };
    if newer {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// A running server started by [`start`]; killed when dropped.
pub struct Server {
    child: Child,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts the server and waits until the agent answers and the harness addon runs.
pub fn start(p: &Paths, port: u16) -> Result<(Server, Agent)> {
    if Agent::connect(port).is_ok() {
        bail!("something already listens on the agent port {port}; stop it first");
    }
    prepare(p)?;
    let log = std::fs::File::create(p.out.join("server.log"))?;
    let child = Command::new("wine")
        .arg("server64.exe")
        .current_dir(p.work())
        .env("WINEPREFIX", p.prefix())
        .env("WINEDEBUG", "-all")
        .env("SWB_GAMEHOST_PORT", port.to_string())
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()
        .context("starting wine")?;
    let mut server = Server { child };
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut agent = loop {
        if let Some(st) = server.child.try_wait()? {
            bail!("the server exited ({st}); see {}", p.out.join("server.log").display());
        }
        if let Ok(a) = Agent::connect(port) {
            break a;
        }
        if Instant::now() > deadline {
            bail!("the agent did not answer within 3 minutes");
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    // The world loads after the agent starts; the harness runs once the addon is loaded.
    agent.command("mode lockstep")?;
    loop {
        if agent.command("lua return 1").is_ok() {
            break;
        }
        if let Some(st) = server.child.try_wait()? {
            bail!("the server exited ({st}); see {}", p.out.join("server.log").display());
        }
        if Instant::now() > deadline {
            bail!("the harness addon did not run within 3 minutes");
        }
        agent.command("mode realtime")?;
        std::thread::sleep(Duration::from_secs(1));
        agent.command("mode lockstep")?;
    }
    Ok((server, agent))
}
