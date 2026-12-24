# CLI (`crates/swb-cli`, `swb` / `swb.exe`)

## Requirements

### Requirement: Local tools
`swb` SHALL offer `build`, `check`, `decompile`, `inspect` (`--wires`, `--pipes`), `catalog
search|show`, `sim` (headless runs, `--set` parameters, CSV), `test` (`-f`, `-v`, `--trace`, `--csv DIR`,
`--remote`, `--engine sim|game` with `--site` and `--port`) and `serve` (local server with the web UI, `--telemetry`).

#### Scenario: Checking a vehicle
- **WHEN** `swb check src/x.swbl` runs
- **THEN** it prints errors and warnings with source lines and exits non-zero on errors

### Requirement: Server projects
`swb` SHALL work with the server named by `SWB_SERVER` (or built into the binary): `init`, `push`,
`pull`, `watch`, `project ...` (list, create, delete, files, history, restore, rename, copy,
builds, export, import), `build`, `export`, `run` (start a live session).

#### Scenario: Remote tests
- **WHEN** `SWB_SERVER=http://host:8770 swb test --remote` runs in a project directory
- **THEN** the project is pushed, built and tested on the server

### Requirement: Game PC commands
`swb.exe install <project>` SHALL build on the server and copy the vehicle, microcontrollers and
addons (`missions/<folder>/`) into the game's data folder (`%APPDATA%\Stormworks\data`; on
Linux the Steam Proton prefix's); `swb.exe telemetry` SHALL listen on
port 8765 and forward `/log<name>?c=&d=` rows to the server (`--local` keeps CSVs on the PC).
The Windows binary is cross-built and downloadable from the web UI (Project menu → Download CLI).

#### Scenario: Updating the copter in game
- **WHEN** the user runs `.\swb.exe install cargo_copter`
- **THEN** the game's vehicle list has the new build, with its revision and build id

#### Scenario: Installing an addon
- **WHEN** the user runs `swb install -C examples/rescue_boat --push` on a Linux game PC
- **THEN** the Sea Chart addon lands in the Proton prefix's `data/missions/sea_chart/` and the
  command says to enable it in a new save

### Requirement: Tests on the game engine
`swb test --engine game` SHALL run a project's tests in the game's dedicated server under Wine
(`crates/swb-gamehost`, `docs/game-engine.md`): it starts the server unless an agent answers on
`--port` (18800), spawns each test's vehicle above `--site x,y,z`, runs the steps in lockstep and
stops the server it started. Tests with `[[object]]`s or `sim` parameters fail with a message
saying why. The Windows binary builds without it (Linux only).

#### Scenario: Landing on the runway
- **WHEN** `swb test examples/cargo_steady --engine game --site 15959,23.5,-3173 -f 08_land` runs
- **THEN** the copter lands in the game and the test passes

### Requirement: Trace CSVs
`swb test --csv DIR` SHALL write `DIR/<test file stem>.csv` with a `t` column and every traced
signal at every tick; without `--csv` traces are sampled every 0.1 s (`TRACE_EVERY`), which
keeps server replies small.

#### Scenario: Comparing engines
- **WHEN** the same test runs with `--csv` on both engines
- **THEN** the two CSVs have the same columns, one row per tick

### Requirement: Decompile controller graphs
The CLI SHALL accept `swb decompile --graphs` for vehicles and standalone controller XML.

#### Scenario: Editable vehicle imports
- **WHEN** the option is supplied for a vehicle
- **THEN** every embedded controller is written as an imported SWBL graph in a .swmc file
- **AND** without the option the existing XML companion workflow remains available

#### Scenario: Standalone chip
- **WHEN** the option is supplied for a controller
- **THEN** the CLI writes a standalone .swmc graph or the path specified with -o
