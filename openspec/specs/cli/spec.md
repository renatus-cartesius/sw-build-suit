# CLI (`crates/swb-cli`, `swb` / `swb.exe`)

## Requirements

### Requirement: Local tools
`swb` SHALL offer `build`, `check`, `decompile`, `inspect` (`--wires`, `--pipes`), `catalog
search|show`, `sim` (headless runs, `--set` parameters, CSV), `test` (`-f`, `-v`, `--trace`,
`--remote`) and `serve` (local server with the web UI, `--telemetry`).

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
`swb.exe install <project>` SHALL build on the server and copy the vehicle and microcontrollers
into the game's data folder (`%APPDATA%\Stormworks\data`); `swb.exe telemetry` SHALL listen on
port 8765 and forward `/log<name>?c=&d=` rows to the server (`--local` keeps CSVs on the PC).
The Windows binary is cross-built and downloadable from the web UI (Project menu → Download CLI).

#### Scenario: Updating the copter in game
- **WHEN** the user runs `.\swb.exe install cargo_copter`
- **THEN** the game's vehicle list has the new build, with its revision and build id
