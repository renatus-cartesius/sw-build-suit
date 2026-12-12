# stormsim: debugging the bird1 quadcopter outside Stormworks

A small offline simulator for Stormworks vehicles, built to debug the **bird1** quadcopter. It:

- loads the vehicle XML the game saves, wires up its logic using the game's own part definitions,
- runs the microcontroller's logic and its **real Lua script** in a Lua 5.3 runtime (the same version the game uses),
- simulates the vehicle as one rigid body, with fan physics calibrated from real flight logs,
- shows the results in a light 3D viewer: voxels over a grid floor, drawn on a plain 2D canvas, as a replay or flown live.

The agent handoff notes are in [AGENT.md](AGENT.md).

## Setup (Windows, Python 3.11+)

```powershell
python -m venv .venv
.venv\Scripts\pip install -r requirements.txt
```

Run every command from this folder with `.venv\Scripts\python`.

By default the vehicles are read from `%APPDATA%\Stormworks\data\vehicles`. You can also give a path to an XML file, such as `vehicles\bird1_log_v2.xml` in this archive.

Part definitions are read from the game install. If the game is somewhere other than the default Steam folder, set `STORMWORKS_DIR`. Without the game, the bundled `stormsim\parts_cache.json` is used, which covers every part bird1 uses.

## Commands

```powershell
# simulate 60 s, with a 3D replay page and a CSV of the state
.venv\Scripts\python -m stormsim run vehicles\bird1_log_v2.xml --seconds 60 --lever 30 --html run.html --csv run.csv

# try a different script or microcontroller property without editing the vehicle
.venv\Scripts\python -m stormsim run vehicles\bird1_log_v2.xml --lua copter_v3.lua --lever 30 --html v3.html
.venv\Scripts\python -m stormsim run vehicles\bird1_log_v2.xml --prop kd_alt=1.0

# 3D replay of a real flight log, optionally with the simulator flying alongside
.venv\Scripts\python -m stormsim replay --log flight_log_v2.csv --vehicle vehicles\bird1_log_v2.xml --with-sim --seconds 60 --html replay_v2.html

# fly the simulator live in a browser: http://127.0.0.1:8770/
.venv\Scripts\python -m stormsim live vehicles\bird1_log_v2.xml --lever 30 --lua copter_v3.lua

# refit the physics to new logs (writes params.json)
.venv\Scripts\python -m stormsim calibrate vehicles\bird1_log.xml flight_log.csv flight_log_v2.csv

# search controller gains for the v3 script (uses every CPU core; about 5 min)
.venv\Scripts\python tune.py 110
```

Live mode keys:

- `+`/`-` (or PgUp/PgDn): throttle lever, which sets the target altitude
- WASD and the arrow keys: seat axes
- `R`: reset
- `P`: pause
- Mouse: drag to orbit, wheel to zoom

## Logging real flights from the game

1. Run `python telemetry_server.py`. It listens on port 8765.
2. Spawn a vehicle whose script calls `async.httpGet(8765, '/log<suffix>?d=...')`.

Each `/log<suffix>` path is written to `flight_log<suffix>.csv`. The column layout is in `telemetry_server.py`.
