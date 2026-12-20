//! Replay tick-indexed seat outputs on an exported vehicle, reporting simulator signals.
//! stdin: JSON lines {"tick": 6, "controls": {"pilot.axis_4": 0.1}}.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, env, fs, io};
use swb_sim::{Params, SimConfig, World};

#[derive(Deserialize)]
struct Sample {
    tick: u64,
    controls: BTreeMap<String, f32>,
    #[serde(default)]
    shafts: BTreeMap<String, f32>,
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let vehicle = swb_vehicle::Vehicle::load(args.next().context("missing vehicle XML")?)?;
    let manifest = fs::read_to_string(args.next().context("missing swb.toml")?)?;
    let cat = swb_catalog::Catalog::load("catalog/catalog.json")?;
    let mut cfg = SimConfig {
        params: Params::from_catalog(&cat),
        ..Default::default()
    };
    swb_server::projects::apply_manifest(&mut cfg, &manifest).map_err(anyhow::Error::msg)?;
    let mut w = World::new(cfg);
    w.spawn(&vehicle, &cat, "replay")?;
    let names: Vec<_> = args.collect();
    let mut last = None;
    let mut previous = BTreeMap::<String, f32>::new();
    for line in io::stdin().lines() {
        let row: Sample = serde_json::from_str(&line?)?;
        ensure!(
            row.tick <= swb_sim::MAX_TICKS && last.is_none_or(|t| row.tick > t),
            "invalid tick {}",
            row.tick
        );
        // Hold the previous sample until the new command is observed.
        let start = w.tick;
        while w.tick < row.tick {
            let frac = (w.tick + 1 - start) as f32 / (row.tick - start) as f32;
            for (name, value) in &row.shafts {
                let from = previous.get(name).copied().unwrap_or(*value);
                ensure!(
                    w.vehicles[0].replay_propeller_rps(name, from + frac * (value - from)),
                    "invalid shaft sample {name}"
                );
            }
            w.step();
        }
        previous = row.shafts;
        ensure!(
            w.vehicles[0].script_errors.is_empty(),
            "Lua errors: {:?}",
            w.vehicles[0].script_errors
        );
        let signals = w.vehicles[0].signals();
        let mut out = BTreeMap::new();
        for name in &names {
            let value = signals
                .get(name)
                .with_context(|| format!("unknown signal {name}"))?;
            ensure!(value.is_finite(), "non-finite {name}");
            out.insert(name, value);
        }
        let http = std::mem::take(&mut w.vehicles[0].http_log);
        println!(
            "{}",
            serde_json::json!({"tick": row.tick, "signals": out, "http": http})
        );
        for (key, value) in row.controls {
            ensure!(
                w.vehicles[0].set_control(&key, value),
                "unknown control {key}"
            );
        }
        last = Some(row.tick);
    }
    ensure!(last.is_some(), "no input samples");
    Ok(())
}
