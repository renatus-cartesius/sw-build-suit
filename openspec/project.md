# Project: sw-build-suit

## Purpose

Build Stormworks: Build and Rescue vehicles and microcontrollers **as code**: a text language
(SWBL) compiles to the game's XML, a physics simulator drives the result in scenario tests, and a
server with a web UI keeps projects, builds, test runs, live sessions and flight logs. A vehicle is
delivered only when it builds without warnings, passes its scenario tests and has been looked at in
a live session; what the simulator cannot prove is listed in the vehicle's README as in-game checks.

## Tech stack

- Rust workspace (`crates/`): `swbl` (language, compiler, decompiler, `loft` shapes), `swb-vehicle`
  (vehicle XML model), `swb-catalog` (part catalog from the game's definitions,
  `catalog/catalog.json`), `swb-sim` (simulator on Bullet 3.25 through `swb-bullet`, a C++ shim),
  `swb-store` (SQLite project store), `swb-server` (axum HTTP API, web UI in `web/index.html`),
  `swb-cli` (the `swb` command, cross-built to `swb.exe` for the game PC).
- Lua 5.x scripts inside microcontrollers (the game's API subset); TOML for manifests and tests.
- Docker compose service `swb` (port 8770 on the LAN address, volume `swb-db` at `/data/db`).

## Layout

| path | what |
| --- | --- |
| `crates/` | the workspace |
| `catalog/catalog.json` | parts, nodes, properties, constants extracted from the game |
| `examples/<name>/` | projects: `swb.toml`, `src/*.swbl`, `mc/*.swmc`, `lua/*.lua`, `tests/*.toml`, `README.md` |
| `docs/` | manual, drivetrain facts, microcontroller components, first quadcopter's flight facts |
| `.claude/skills/stormworks-build/` | the build workflow and lessons for AI assistants |
| `openspec/` | this specification |

## Conventions

- Every file in the repository (code, comments, docs, tests, commit messages) is in English, even
  when the conversation is not.
- Coordinates: 1 voxel = 0.25 m, +y up, +z front, +x the driver's right. 60 ticks per second.
- Microcontrollers are at most 6 x 6; Lua scripts at most 4096 characters (the compiler enforces
  both). Long explanations go in the README, not the script.
- Chip tunables are `property number` entries; Lua reads them with `property.getNumber` and a
  default. In the game `property.getNumber` returns the chip's stored value, so the Lua defaults
  must equal the `.swmc` defaults.
- Scenario test thresholds sit at about 70-80 % of what the simulator achieves.
- Never explain away a compiler warning; `allow overlaps` only for copies of game vehicles.
- Commit or push only when asked. Commit messages end with the attribution lines the session
  provides.

## Constraints

- The game's Lua `async.httpGet` reaches only `localhost`: telemetry needs a listener on the game
  PC (`swb telemetry`).
- The simulator is a model with tunable numbers. Fans were fitted to flight logs; propellers,
  wings, jets, wheels and engines are not calibrated. Electricity, fuel use, heat, fluids, gyros,
  rotors, damage and propeller reaction torque are not simulated.
- Each example may keep a `STATUS.md`: where its work stands, open problems and next steps, for
  whoever continues it (`examples/cargo_copter/STATUS.md`).
- A simulation runs at most one hour of game time (216 000 ticks).
