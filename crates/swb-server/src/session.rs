//! One simulation session: a `World` owned by its own thread (Lua state is not `Send`), driven
//! by commands and publishing frames.

use serde::Deserialize;
use serde_json::{Value as J, json};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use swb_catalog::Catalog;
use swb_sim::{SimConfig, World};
use swb_vehicle::Vehicle;
use tokio::sync::broadcast;

/// What a session simulates.
#[derive(Debug, Clone, Deserialize)]
pub struct SessionSpec {
    /// With `project`: the vehicle's output path in the build (`vehicles/quad.xml`) or its name.
    /// Without (only from the command line): a host file, game XML or SWBL.
    pub vehicle: String,
    #[serde(default)]
    pub project: Option<String>,
    /// Build id; default the newest.
    #[serde(default)]
    pub build: Option<i64>,
    #[serde(default)]
    pub config: Option<SimConfig>,
    /// Start paused.
    #[serde(default)]
    pub paused: bool,
}

pub enum Cmd {
    Control { vehicle: usize, name: String, value: f32, reply: Sender<J> },
    Pause,
    Resume,
    Speed(f32),
    Reset,
    Run { ticks: u64, reply: Sender<J> },
    Drop { at: Option<[f32; 3]>, half: [f32; 3], mass: f32, reply: Sender<J> },
    Push { vehicle: usize, impulse: [f32; 3], at: Option<[f32; 3]>, reply: Sender<J> },
    Info(Sender<J>),
    Geometry(Sender<J>),
    State(Sender<J>),
    Stop,
}

pub struct SessionHandle {
    pub id: String,
    pub spec: SessionSpec,
    pub tx: Sender<Cmd>,
    pub frames: broadcast::Sender<Arc<String>>,
}

impl SessionHandle {
    /// Sends a command that replies, and waits for the reply.
    pub fn ask(&self, make: impl FnOnce(Sender<J>) -> Cmd) -> anyhow::Result<J> {
        let (tx, rx) = channel();
        self.tx.send(make(tx)).map_err(|_| anyhow::anyhow!("session stopped"))?;
        rx.recv_timeout(Duration::from_secs(120)).map_err(|_| anyhow::anyhow!("session did not answer"))
    }
}

pub fn load_vehicle(path: &str, cat: &Catalog) -> anyhow::Result<Vehicle> {
    let p = std::path::Path::new(path);
    if p.extension().is_some_and(|x| x == "xml") {
        return Vehicle::load(p);
    }
    let out = swbl::compile_file(p, cat).map_err(|d| anyhow::anyhow!("{d}"))?;
    out.vehicles.into_iter().next().map(|v| v.1).ok_or_else(|| anyhow::anyhow!("{path} defines no vehicle"))
}

/// Starts a session thread. Fails if the vehicle cannot be loaded.
pub fn start(id: String, spec: SessionSpec, cat: Arc<Catalog>, vehicle: Vehicle) -> anyhow::Result<SessionHandle> {
    let name = std::path::Path::new(&spec.vehicle).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut cfg = spec.config.clone().unwrap_or_default();
    if spec.config.is_none() {
        cfg.params = swb_sim::Params::from_catalog(&cat);
    }
    let (tx, rx) = channel();
    let (frames, _) = broadcast::channel(16);
    let ftx = frames.clone();
    let paused = spec.paused;
    let (ready_tx, ready_rx) = channel::<Result<(), String>>();
    // The world holds Lua state (not Send), so it is built and run on its own thread.
    std::thread::Builder::new().name(format!("sim-{id}")).spawn(move || {
        let mut sess = Session { cat, vehicle, name, cfg, world: None, paused, speed: 1.0, frames: ftx };
        match sess.rebuild() {
            Ok(()) => {
                let _ = ready_tx.send(Ok(()));
                sess.run(rx);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(format!("{e:#}")));
            }
        }
    })?;
    ready_rx.recv().map_err(|_| anyhow::anyhow!("session thread failed"))?.map_err(|e| anyhow::anyhow!(e))?;
    Ok(SessionHandle { id, spec, tx, frames })
}

struct Session {
    cat: Arc<Catalog>,
    vehicle: Vehicle,
    name: String,
    cfg: SimConfig,
    world: Option<World>,
    paused: bool,
    speed: f32,
    frames: broadcast::Sender<Arc<String>>,
}

impl Session {
    fn rebuild(&mut self) -> anyhow::Result<()> {
        let mut w = World::new(self.cfg.clone());
        let r = w.spawn(&self.vehicle, &self.cat, &self.name).map(|_| ());
        self.world = Some(w);
        r
    }

    fn w(&mut self) -> &mut World {
        self.world.as_mut().unwrap()
    }

    fn run(&mut self, rx: Receiver<Cmd>) {
        let mut sim_clock = Instant::now();
        let mut last_frame = Instant::now() - Duration::from_secs(1);
        let mut frame_no: u64 = 0;
        loop {
            match rx.recv_timeout(Duration::from_millis(4)) {
                Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(cmd) => {
                    self.handle(cmd);
                    // Handle any queued commands before stepping.
                    while let Ok(c) = rx.try_recv() {
                        if matches!(c, Cmd::Stop) {
                            return;
                        }
                        self.handle(c);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.paused {
                sim_clock = Instant::now();
            } else {
                // Real time x speed; at most 0.25 s of catch-up per loop.
                let due = sim_clock.elapsed().as_secs_f32() * self.speed;
                let ticks = ((due / swb_sim::DT) as u32).min(15 * self.speed.max(1.0) as u32);
                for _ in 0..ticks {
                    self.w().step();
                }
                // An hour of game time: the world stops; Reset starts it again.
                if self.w().at_limit() {
                    self.paused = true;
                }
                if ticks > 0 {
                    sim_clock += Duration::from_secs_f32(ticks as f32 * swb_sim::DT / self.speed);
                }
            }
            if last_frame.elapsed() >= Duration::from_millis(33) && self.frames.receiver_count() > 0 {
                last_frame = Instant::now();
                frame_no += 1;
                let with_signals = frame_no % 3 == 0;
                let msg = self.frame_json(with_signals);
                let _ = self.frames.send(Arc::new(msg.to_string()));
            }
        }
    }

    fn frame_json(&mut self, with_signals: bool) -> J {
        let paused = self.paused;
        let w = self.w();
        let f = w.frame();
        let objects: Vec<J> = w.objects.iter().zip(&f.objects).map(|(o, p)| json!({"pose": p, "half": o.half, "color": o.color})).collect();
        let limit = w.at_limit();
        let mut j = json!({"type": "frame", "tick": f.tick, "time": f.time, "paused": paused, "limit": limit, "vehicles": f.vehicles, "objects": objects, "wheels": f.wheels});
        if with_signals {
            let sig: Vec<J> = w
                .vehicles
                .iter()
                .map(|v| json!({"signals": v.signals(), "controls": v.controls, "errors": v.script_errors}))
                .collect();
            j["vehicle_state"] = J::Array(sig);
        }
        j
    }

    fn info(&mut self) -> J {
        let (paused, speed, name) = (self.paused, self.speed, self.name.clone());
        let cfg = serde_json::to_value(&self.cfg).unwrap_or_default();
        let w = self.w();
        json!({
            "name": name,
            "tick": w.tick,
            "time": w.time(),
            "paused": paused,
            "limit": w.at_limit(),
            "max_ticks": swb_sim::MAX_TICKS,
            "speed": speed,
            "config": cfg,
            "vehicles": w.vehicles.iter().map(|v| json!({
                "name": v.name,
                "bodies": v.bodies.len(),
                "controls": v.control_list(),
                "warnings": v.warnings,
                "script_errors": v.script_errors,
            })).collect::<Vec<_>>(),
        })
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Control { vehicle, name, value, reply } => {
                let ok = self.w().vehicles.get_mut(vehicle).is_some_and(|v| v.set_control(&name, value));
                let _ = reply.send(json!({"ok": ok}));
            }
            Cmd::Pause => self.paused = true,
            Cmd::Resume => self.paused = self.w().at_limit(),
            Cmd::Speed(s) => self.speed = s.clamp(0.05, 50.0),
            Cmd::Reset => {
                let _ = self.rebuild();
            }
            Cmd::Run { ticks, reply } => {
                let t0 = Instant::now();
                let ticks = ticks.min(swb_sim::MAX_TICKS.saturating_sub(self.w().tick));
                for _ in 0..ticks {
                    self.w().step();
                }
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                let mut j = self.frame_json(true);
                j["wall_ms"] = json!(ms);
                let _ = reply.send(j);
            }
            Cmd::Drop { at, half, mass, reply } => {
                let w = self.w();
                let at = at.unwrap_or_else(|| {
                    let p = if w.vehicles.is_empty() { [0.0; 3] } else { w.vehicle_position(0) };
                    let n = w.objects.len() as f32;
                    [p[0] + (n * 1.7).sin() * 1.5, p[1] + 8.0, p[2] + (n * 2.3).cos() * 1.5]
                });
                let i = w.drop_box(at, half, mass, [0.0; 3]);
                let _ = reply.send(json!({"object": i, "at": at}));
            }
            Cmd::Push { vehicle, impulse, at, reply } => {
                self.w().push(vehicle, impulse, at);
                let _ = reply.send(json!({"ok": true}));
            }
            Cmd::Info(r) => {
                let _ = r.send(self.info());
            }
            Cmd::Geometry(r) => {
                let g: Vec<J> = self.w().vehicles.iter().map(|v| serde_json::to_value(v.geometry()).unwrap_or_default()).collect();
                let _ = r.send(json!({"vehicles": g, "ground": self.cfg.ground, "water": self.cfg.water}));
            }
            Cmd::State(r) => {
                let mut j = self.frame_json(true);
                j["info"] = self.info();
                let _ = r.send(j);
            }
            Cmd::Stop => {}
        }
    }
}
