# Server (`crates/swb-server`, `crates/swb-store`)

API list: `docs/manual.md` (API). Deployment: `docker compose up -d --build` (service `swb`,
port 8770 on the LAN address, volume `swb-db` at `/data/db`). No login: LAN only.

## Requirements

### Requirement: Projects with history
The server SHALL keep projects as files with a revision history (`/api/projects/{p}/files`,
`/history`, `/revisions/{r}`, `/restore`, `/archive?revision=r`), so any earlier state can be
inspected and restored.

#### Scenario: Recovering an overwritten example
- **WHEN** a project's files were replaced by another session
- **THEN** `GET /api/projects/{p}/archive?revision=r` returns the earlier files (how the fan cargo
  copter was recovered from revision 36)

### Requirement: Builds and server-stamped ids
`POST /api/projects/{p}/build` SHALL compile the project, cache unchanged outputs, and before the
build becomes visible stamp every `gate_float_constant` named "SWB Revision" / "SWB Build" in the
vehicle XML with the project revision and the build id (`Store::save_build_with`).

#### Scenario: Verifying what the game loaded
- **WHEN** a vehicle has displays wired to those constants
- **THEN** the game shows the revision and build id that `swb install` printed
  (`crates/swb-server/tests/projects_api.rs`)

### Requirement: Addons in builds
A project folder holding a `playlist.xml` SHALL be built as an addon: each of its files becomes a
build output `missions/<folder>/<path>`, `<folder>` from the playlist's
`folder_path="data/missions/<folder>"` (letters, digits, `_`, `-`). Its Lua files SHALL get a
syntax check without the 4096-character chip limit; a missing or bad `folder_path` or a Lua
syntax error SHALL fail the build. SWBL and Lua inside an addon folder are not built as chips.

#### Scenario: Publishing the Sea Chart addon
- **WHEN** `examples/rescue_boat` is built on the server
- **THEN** the build holds `missions/sea_chart/playlist.xml` and `missions/sea_chart/script.lua`
  next to the vehicle (`crates/swb-server/tests/projects_api.rs`,
  `addon_folders_are_published_under_missions`)

### Requirement: Manifest simulation settings
A project's `swb.toml [sim]` SHALL set the ground, water and any number field of the simulator's
`Params` for its tests and sessions (`projects::apply_manifest`).

#### Scenario: Calibrated fans
- **WHEN** the cargo copter is tested on the server
- **THEN** its `[sim]` values are applied as locally

### Requirement: Live sessions
The server SHALL run live simulator sessions (`/api/sessions`: create, state, control, run,
pause, resume, reset, speed, drop, push, WebSocket frames at 30 Hz) shown in the web UI, and stop a
session after one hour of game time.

#### Scenario: Looking at a vehicle
- **WHEN** `swb run <Vehicle>` or the web UI's Run starts a session
- **THEN** a `?session=` link shows it in 3D with its controls

### Requirement: Telemetry
The server SHALL accept flight-log rows at `POST /api/telemetry/{name}` (columns and values), list
logs at `GET /api/telemetry` and serve each CSV; they are stored under `/data/db/telemetry`. A log
is named after the game path (`/log_cargo` → `_cargo`). The CSV SHALL be read as having no header
row and no session marks: column 1 is the server's receive time, then the vehicle's values in the
order of its logger of the time; a new session starts where the tick column drops, and builds
with different loggers share one file (`examples/cargo_copter/tools/telemetry.py` splits it).

#### Scenario: A flight from the game
- **WHEN** `swb telemetry` forwards rows from the game PC
- **THEN** `flight_log_<name>.csv` grows on the server
