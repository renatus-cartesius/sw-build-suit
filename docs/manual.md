# sw-build-suit manual

The reference for the CLI, SWBL, the simulator, the server and the API. The front page is the [README](../README.md).

A build and test suite for **Stormworks: Build and Rescue** vehicles and microcontrollers:

- **SWBL**, a declarative language for vehicles and microcontrollers, compiled to the game's XML
  (and game XML decompiled back to SWBL);
- a **simulator** on Bullet Physics, the engine the game itself uses, with the game's logic and
  Lua 5.3 scripts, running headless or in a **3D web UI**;
- a **CLI** and an **HTTP/WebSocket API** over the same engine.

Design and status: [DESIGN.md](../DESIGN.md). Microcontroller component reference:
[mc-components.md](mc-components.md). Notes from real flights: [bird1.md](bird1.md). Next steps for projects, editing and the simulation service: [plan-projects.md](plan-projects.md).

## Setup

Needs Rust (1.85+) and a C++ compiler (Bullet is built from source, `crates/swb-bullet/bullet`).

```sh
cargo build --release          # binary: target/release/swb
```

The suite never reads the game install at runtime, but its part catalog is generated once from
your game files (they are not redistributed here):

```sh
swb catalog import "<Stormworks install dir>"                 # 759 parts + world constants
swb catalog learn "<Stormworks install dir>/rom/data" vehicles  # editor properties from saved vehicles
```

This writes `catalog/catalog.json`; commands find it from the current directory upwards, or via
`--catalog` / `$SWB_CATALOG`.

## Commands

```sh
# SWBL -> game XML (out/vehicles/*.xml, out/microprocessors/*.xml)
swb build examples/quad.swbl -o out
swb check examples/quad.swbl

# game XML -> SWBL (microcontrollers are saved next to it and imported)
swb decompile vehicles/bird1.xml -o out/bird1.swbl

# parts, wiring and microcontrollers of any vehicle file
swb inspect vehicles/bird1.xml --wires
swb catalog search pivot
swb catalog show motor_medium

# headless simulation: XML or SWBL, controls, CSV of signals
swb sim vehicles/bird1_log_v3.xml -s 30 --ground 16.765 -c button_throttle_lever_1=30 \
    --signals altitude --csv out/run.csv

# simulator with web UI and API: http://127.0.0.1:8770/
swb serve vehicles/bird1_log_v3.xml --ground 16.765
```

`swb sim` and `swb serve` take `--water <sea level>` for boats, and `--ground none` for open water
or air. Simulation parameters (fan model, drag, inertia model…) can be overridden with
`swb sim --params params.json` (fields of `swb_sim::Params`).

## Projects on the server

`swb serve` keeps projects in a SQLite database (`--db workspace.db`): every change is an
internal commit, with history and restore. Files go in and out through the API, the CLI and
archives (zip, tar.gz); the server never reads or writes host paths.

```sh
swb init my-copters              # swb.toml, src/my-copters.swbl, lua/
swb push my-copters              # upload changes as one revision (creates the project)
swb pull my-copters              # download changes; local edits are never overwritten
swb watch my-copters             # push on every save
swb project list | files <p> | history <p> | restore <p> <rev>
swb project export <p> -o p.zip  # archive of the whole project
swb project import <p> p.zip [--replace]
swb project rename <p> <new> | copy <p> <new> | builds <p>

swb build --remote my-copters    # push, build on the server, print errors, download out/
swb export my-copters -o b.zip   # newest build, laid out like the game's data folder
swb run pivot_arm -C my-copters  # simulate a vehicle of the newest build; prints the web link
```

**Builds.** Every `.swbl` and `.swmc` file in a project is compiled (imports and `lua file`
paths are relative to the importing file), and every `.lua` file gets a syntax check. Each
compiled file is cached with the hashes of the files it read, so an edit recompiles only what
depends on it. Outputs are `vehicles/<name>.xml` and `microprocessors/<name>.xml`; unpack an
exported build into the game's `data/` folder. Errors come back as `path:line:col`, and
`POST /api/projects/{p}/check` checks unsaved text (for the web editor) without storing anything.

**Web UI.** The Project panel picks a project; its ⋯ menu creates, renames, duplicates,
imports, downloads and deletes projects. Build shows errors and outputs, Run simulates the
chosen vehicle with the ground and water from `swb.toml` (`[sim] ground = 0`, `water = 0`), and
the Files, History (with restore) and Builds lists open below. Over the API, simulations start
only from project builds; `swb serve <file>` still opens a local file for quick looks.

**Into the game in one command.** `swb install <project>` builds the project's newest revision
on the server (or reuses that build; `--build <id>` for an older one, `--push` to upload the
project directory first) and writes its vehicles and microcontrollers into the game's data
folder: `%APPDATA%\Stormworks\data` on Windows, the Steam Proton prefix's on Linux
(`~/.local/share/Steam/steamapps/compatdata/573090/...`), else `--game-dir` / `SWB_GAME_DIR`.
The game lists them among the saved vehicles at the workbench.

**Addons.** A project folder with a `playlist.xml` is an addon (a Stormworks mission script):
the server build publishes its files as they are under `missions/<folder>/`, `<folder>` from the
playlist's `folder_path="data/missions/<folder>"`. Its Lua gets a syntax check but no
4096-character limit. `swb install` and `swb export` carry the addon with the vehicles; in the
game enable it when creating a new save (the game reads addons when it starts).
Example: `examples/rescue_boat/addon/`.

`--server` (or `SWB_SERVER`) selects the server, default `http://127.0.0.1:8770` (a binary
built with `SWB_DEFAULT_SERVER` set defaults to that address instead). Each synced
directory keeps `.swb/state.json`; if a file changed on both sides, `push` stops and `pull`
writes the server's version next to yours as `<file>.server`. Plan and next milestones:
[docs/plan-projects.md](plan-projects.md).

## SWBL

```swbl
import "copter_brain.swmc" as brain_chip

vehicle "quad_demo" {
    paint default = #C2C3C7
    fill block from (-11, 0, 0) to (11, 0, 0)
    bat   = battery_large at (0, 3, 0)
    lever = button_throttle_lever at (2, 1, 5) { max_lever_value = 300  starting_lever_value = 30 }

    for (i, dir) in [(1, +x), (2, +z), (3, -x), (4, -z)] {
        fan[i]   = fan_large    at dir * 18 + (0, 1, 0) facing -dir
        motor[i] = motor_medium at dir * 13 + (0, 1, 0) up -dir facing +y
        wire motor[i].rps -> fan[i].rps          // power connects by touching nodes: checked
        wire bat.electric -> motor[i].electric
    }

    brain = microcontroller brain_chip at (-2, 1, -7)
    wire lever.throttle -> brain.set_alt
    for i in 1..4 { wire brain.m[i] -> motor[i].throttle }
}
```

```swbl
microcontroller "Copter Brain" (5 x 2) {
    in composite phys at (1, 0)
    in number alt at (2, 0)
    in number set_alt at (3, 0)
    for i in 1..4 { out number m[i] at (4 - i, 1) }
    property number kd_att = 3.0
    script = lua file "copter_v3.lua" { input phys  input set_alt -> 18  input alt -> 19 }
    for i in 1..4 { m[i] = clamp(script.out[i] * 0.14, 0, 1) }   // one function block each
}
```

**Shapes.** `loft along z hollow 1 { at -30 ellipse(1, 1)  at 0 superellipse(6, 5, 0, 3) ... }`
builds a solid from cross-sections (`ellipse`, `rect`, `superellipse`; half sizes in voxels, an
offset along the second axis; numbers interpolate between stations), optionally a one-voxel
shell (`hollow 1`) with doors and windows cut by `skip from (...) to (...)`. See
`examples/bizjet` and [the language reference](../.claude/skills/stormworks-build/reference.md).

Coordinates are voxels (0.25 m), x east, y up, z north (facing +z, +x is the right). `rot default`
writes a part without a rotation attribute, which the game treats differently from the identity
(see [docs/drivetrain.md](drivetrain.md)). Parts are catalog ids (`block`, `wedge`…
are short names); `facing`/`up` orient them; `{ ... }` sets editor properties; `on pivot { ... }`
places parts on a multi-body part's moving side; nodes are named after their labels
(`seat.axis_1`, `altimeter.altitude`). The compiler checks overlaps, node names, wire types and
directions, power and fluid paths through pipes, and microcontroller size (at most 6 x 6, as in
the game); it warns about parts the game has deprecated, and reports errors with the source line.
Drivetrain notes (pipes, deprecated parts, wheels): [docs/drivetrain.md](drivetrain.md). Full examples: [examples/](../examples/).

Every vehicle the game ships decompiles to SWBL and compiles back to the same parts, properties,
bodies and links (`crates/swbl/tests/roundtrip.rs`).

## Simulator

- Physics: Bullet 3.25 (`btDiscreteDynamicsWorld`, sequential-impulse solver), one rigid body per
  vehicle body built from merged voxel boxes, Bullet compound inertia, hinge/slider constraints
  for pivots, hinges and pistons, 60 Hz fixed steps; gravity, damping and densities from the
  game's constants; air drag, buoyancy, and wind with gusts (`Params.wind_speed/heading/gust`:
  drag on the speed through the air, applied at the voxels' centre so wind also tips a vehicle).
- A world runs at most an hour of game time (`swb_sim::MAX_TICKS`, 216 000 ticks): a live
  session then stops (Reset starts it again), and longer tests or `swb sim` runs are refused.
- Logic: links and node networks from the vehicle file, power shafts by touching nodes,
  microcontrollers (all component types the game's files use) and Lua with the game's API
  (`input`, `output`, `property`, `screen`, `map`, `async.httpGet`).
- Parts: seats, buttons, levers, keypads, constants and logic gates, sensors (altimeter, physics,
  tilt, angular/linear speed, compass, GPS), electric motors, fans/propellers/rotors, joints.
- Drivetrain (`swb_sim::drivetrain`): modular engines (cylinders, air/fuel throttles, starters,
  flywheel, engine clutch), shafts from power networks, gearboxes (ratio by switch), clutches,
  advanced wheels with raycast suspension, tyre friction, brakes and steering. A wheel on a
  sub-body (a folding leg on a hinge) carries the whole vehicle's weight. A model with tunable
  numbers (`Params.drive`), not yet calibrated against the game.
- Fans and propellers: force emitters whose spool follows the shaft speed of the motor driving
  them (`fan_tau_up/down`, `fan_delay`; thrust = full × spool²). Ducted fans scale
  `fan_thrust_full` by their `force_emitter_max_force`. Parts with a Collective input (Aircraft
  Propeller) have a shaft speed w of their own: the motor drives it towards its throttle ×
  max speed (dead time `fan_delay`, lag `motor_tau`) with a torque limited to its
  `max_motor_force` × `motor_torque_scale`, the blades' drag `prop_torque_k` × (`prop_drag` +
  a²) × w² holds it back, thrust = `prop_thrust_k` × a × w², a = `prop_base_pitch` + the blade
  pitch (which follows the collective with `prop_delay` and `prop_tau`). So a weak motor bogs
  down and more collective can give less thrust. The constants are placeholders (fitted to a
  questioned reading of the cargo copter's twelfth log). Signal `<part>.rps`.
- Physics sensor: position (ch1–3), the game's Euler angles (ch4 a tilt about the world x axis,
  ch5 heading left-positive, ch6 a roll about the sensor's forward axis), body velocities
  (ch7–9), body angular rates in turns/s (ch10–12; ch11 right-positive), speed, angular speed,
  direct local tilts Z/X and compass in turns (ch15–17). See `docs/bird1.md` and the cargo
  copter's flight-log sections for how these were established.
- Aircraft (`swb_sim::aero`, new and uncalibrated): wings and control surfaces as flat plates with
  a stall and a camber lift, jet engines as a spool state that pushes along each exhaust, and a
  sensor dropout and battery charge for testing controllers. See `examples/bizjet`.
- Not simulated yet: old fixed engines, propellers' blade physics, drag torque and reaction
  torque, gyros, fluids, heat, electric power flow and damage.

Signals for tests and plots: every part output (`part.node`; names from `custom_name`, the
chip's name, or `<part id>_<n>`), `engine_N.rps/torque/firing`, electric motors'
`<motor>.rps/torque`, fans' and propellers' `<part>.spool` and propellers' `<part>.pitch`,
`<wheel>.rps/load/force/side/contact`, joints' outputs such as `<hinge>.current_rotation`, a Mag-All's magnet face
`<magall>.x/y/z`, `vehicle.x/y/z/speed/forward_speed/kmh/clearance/tilt`.

### Scenario tests

A project's `tests/*.toml` drive a vehicle in the simulator and check its signals:

```toml
name = "Engine starts on hotkey 3"
vehicle = "Jeep"                 # optional when the project builds one vehicle

[[step]]
press = ["driver.hotkey_3"]      # on for press_time (0.25 s), then off
set = { "driver.axis_2" = 0 }    # controls stay set
run = 4                          # seconds
expect = ["engine_1.rps > 4", "jeep_drivetrain.starter == 0"]   # at the end of the step
always = ["vehicle.speed < 0.3"]                                 # on every tick of the step

[[object]]                       # a loose box placed before the first step
name = "container"               # signals container.x/y/z/speed/tilt
at = [4.25, 1.375, 0]            # centre, game metres
size = [2.75, 2.75, 7.25]        # full extents, metres
mass = 1392
```

A test can change simulation parameters (any number field of `swb_sim::Params`) to check a
vehicle where the model is uncertain, e.g. `sim = { wind_speed = 12, wind_gust = 0.6 }` or
slower fans `sim = { fan_tau_up = 1.0, fan_tau_down = 2.0 }` or a slower blade pitch
`sim = { prop_tau = 0.5 }`. Any number field of `swb_sim::Params` can be set this way, and in
`swb.toml`'s `[sim]` table for every test of a project.

```sh
swb test examples/jeep                 # compile locally and run (parallel, one world per test)
swb test examples/jeep -v --trace      # every checked value; the named signals every 0.5 s
swb test --remote examples/jeep        # push, build and test on the server
swb test examples/jeep --csv out/sim   # also write every tick of the named signals to CSV files
swb test examples/cargo_steady --engine game --site 15959,23.5,-3173   # on the game's own engine
```

`--engine game` runs the same tests in the game's dedicated server under Wine (Linux only; setup,
limits and comparing the engines: [game-engine.md](game-engine.md)).

The web UI's **Test** button does the same for the open project; `POST /api/projects/{p}/test`
returns the report (checks, failures, signal traces). Worked examples: `examples/jeep` (twelve
tests), `examples/port_crane` (an electric container crane; fourteen tests, one moving a
container), `examples/cargo_copter` (a diesel-electric multicopter that carries a container,
stabilised by its own PID chips; superseded) and
`examples/bizjet` (an experimental eight-seat jet; nine tests). `examples/cargo_steady` is the
cargo copter on collective-controlled propellers, verified on both engines.

### Web UI

`swb serve` serves it at `/`: the vehicle in 3D (three.js, loaded from a CDN), WASD/arrows for
the seat axes, 1–6 hotkeys, Space pause, R reset, B drop a box, F follow; panels for the
vehicle's buttons and levers, dropping boxes and pushing the vehicle, live signals with plots,
and script errors.

### API

```
GET    /api/sessions                    POST /api/sessions {vehicle, config?, paused?}
GET    /api/sessions/{id}               DELETE /api/sessions/{id}
GET    /api/sessions/{id}/geometry      GET  /api/sessions/{id}/state
POST   /api/sessions/{id}/control       {name, value}
POST   /api/sessions/{id}/run           {seconds | ticks}   (steps now, returns the frame)
POST   /api/sessions/{id}/pause|resume|reset|speed
POST   /api/sessions/{id}/drop          {at?, size?, mass?}
POST   /api/sessions/{id}/push          {impulse, at?}
WS     /api/sessions/{id}/ws            frames at 30 Hz; accepts {"cmd": "control", ...}
```

## Logging real flights

The game's Lua `async.httpGet` reaches only localhost, so something on the game PC must listen.
`swb telemetry` (on the game PC, next to `swb.exe`) listens on port 8765 and forwards every
`/log<suffix>?c=<columns>&d=<values>` row to the server it was built for (`POST
/api/telemetry/{name}`; listed at `GET /api/telemetry`, stored under `/data/db/telemetry` in the
Docker volume); `--local` keeps the CSV on the PC instead. `python3 tools/telemetry_server.py`
does the same locally. These logs are what the simulator is calibrated against (see
[docs/bird1.md](bird1.md) and `examples/cargo_copter/README.md`).

## Docker

The server runs as one compose service, published only on your LAN address:

```sh
cp .env.example .env            # set SWB_BIND to this machine's LAN IP (`ip -4 -br addr`)
docker compose up -d --build    # http://<SWB_BIND>:8770/
export SWB_SERVER=http://<SWB_BIND>:8770   # point the CLI at it from any machine on the LAN
docker compose logs -f swb
```

The same through the Taskfile ([taskfile.dev](https://taskfile.dev), `task` lists every task;
it reads `SWB_SERVER` or `.env`):

```sh
task server:deploy        # rebuild the image from the working tree and restart on the same volume
task server:status        # container state and whether the API answers
task server:logs          # follow the log;  server:restart, server:stop, server:backup
task build                # target/release/swb;  build:dll for the game-engine agent
task test                 # every Rust test;  test:examples runs each example's suite
task test:project P=jeep  # one project on the simulator (F=<filter>, CSV=<dir>)
task test:game P=cargo_steady F=08_land   # on the game engine, one run at a time (flock)
task test:compare P=cargo_steady F=08_land  # both engines, per-tick CSVs in out/sim, out/game
task push P=jeep          # project folder -> server; pull, replace, builds, projects
task new P=my_boat        # examples/my_boat with the standard layout
task game:status          # game servers started from this repository; game:stop, game:dev
```

The image also cross-builds the CLI for Windows (MinGW, statically linked) with the server's
LAN address built in, and offers it at `http://<SWB_BIND>:8770/download/swb.exe` (web UI:
Project ⋯ menu → Download CLI; `swb-linux` too). On the Windows machine that runs the game:

```powershell
curl.exe -o swb.exe http://<SWB_BIND>:8770/download/swb.exe
.\swb.exe install port_crane       # -> %APPDATA%\Stormworks\data\vehicles, \microprocessors
.\swb.exe telemetry                # flight logs: the game's Lua calls localhost:8765/log_x?d=1,2,3; rows go to the server (GET /api/telemetry)
```

`swb serve --downloads <dir>` (`SWB_DOWNLOADS`) offers any folder's plain files the same way.

Projects live in the `swb-db` volume; `catalog/catalog.json` is mounted read-only (generate it
first, see [catalog/README.md](../catalog/README.md)). Back up the projects with
`swb project export <p> -o p.zip`. There is no login: publish it only on a network you trust.
Docker's published ports bypass ufw, so the bind address is what limits who can connect.

## Layout

| path | |
| --- | --- |
| `crates/swb-xml` | lossless XML for game files |
| `crates/swb-catalog` | part catalog (import from game files) |
| `crates/swb-vehicle` | vehicle and microcontroller model |
| `crates/swbl` | SWBL compiler and decompiler |
| `crates/swb-logic` | microcontroller and Lua runtime |
| `crates/swb-bullet` | vendored Bullet + safe API |
| `crates/swb-sim` | simulation engine |
| `crates/swb-store` | project store (SQLite, revisions, archives) |
| `crates/swb-server` | API server and web UI |
| `crates/swb-cli` | the `swb` command |
| `examples/` | SWBL examples |
| `vehicles/` | bird1 vehicle files used in tests |
| `tools/` | telemetry server and logging script |

## Editing existing controller graphs

Use `swb decompile --graphs vehicle.xml -o study/vehicle.swbl` to generate a vehicle with editable SWBL controller imports. Use `swb decompile --graphs chip.xml -o study/chip.swmc` for a standalone chip. Build the resulting files with the normal `swb build` command. Vehicle decompilation without this flag continues to write XML companions.

A `graph` is the low-level alternative to a `microcontroller` declaration. Its IDs match the editor graph. For example, this chip connects a number input directly to an output.

```swbl
graph "Pass through" (2 x 1) {
    in number 1 "Source" at (0, 0) bridge 10 ""
    out number 2 "Result" at (1, 0) bridge 11 ""
    bridge 10 type 2 { field "out1" {} }
    bridge 11 type 3 { pin "in1" from 10 }
}
```

A port gives its direction, signal type, port ID, label, position, bridge ID and description. A `block` or `bridge` starts with its component ID and numeric editor type. See [component types](mc-components.md) for the known mappings. A connection such as `pin "in1" from 12 output 1` selects the second output of component 12. The default output index is zero. Feedback and forward references are allowed. Use `attr` for string settings including Lua source and `field` for nested settings such as editor positions and unwired pins. The compiler checks references but does not infer the meaning of arbitrary block types. Preserve editor IDs and counters when editing existing graphs.
