# Scenario tests

## Requirements

### Requirement: Test files
A project's `tests/*.toml` SHALL each describe one scenario: `name`, optional `vehicle`,
`description`, `sim` overrides, `[[object]]` boxes (name, at, size, mass) and ordered
`[[step]]`s with `set` (held controls), `press` (0.25 s pulses), `run` seconds, `expect` (at the
end of the step) and `always` (every tick) conditions over signals. A condition is
`signal op number` or `abs(signal) op number`; there is no arithmetic between signals.

#### Scenario: Unknown signal
- **WHEN** a condition names a signal that does not exist
- **THEN** the failure lists the signals that part has

### Requirement: Signals
Signals SHALL include every part output (`part.node`, names from `custom_name`, the chip's name or
`<part id>_<n>`), engines, electric motors, wheels, fans/propellers (`spool`; `pitch`, `rps`, `net_rps`,
`inflow` and `thrust` for propellers), Mag-All
faces, test objects (`<object>.x/y/z/tilt/speed`) and `vehicle.x/y/z/speed/forward_speed/kmh/
clearance/tilt`.

#### Scenario: Container tracking
- **WHEN** a test spawns `[[object]] name = "container"`
- **THEN** `container.y` and `container.tilt` are available

### Requirement: Running tests
`swb test` SHALL run a project's tests locally (`-f` filter, `-v` values, `--trace` time series of
the signals in the conditions, so a signal to watch goes in an `always` condition; `--csv DIR`
writes every tick of them), on the simulator or, with `--engine game`, in the game itself
(`docs/game-engine.md`);
`swb test --remote` SHALL push, build and test on the server (`SWB_SERVER`), whose simulator is
the one built into its Docker image (rebuild with `docker compose up -d --build` after changing
the simulator). For tick-level traces, `cargo run --release -p swb-sim --example drive --
<vehicle.xml> <every> <sig,…> <t:control=value>…` runs from the repository root with the
simulator's default parameters (not a project's `swb.toml`). Each example also has a Rust test in `crates/swb-server/tests/` that runs its
scenarios in `cargo test`.

#### Scenario: Regression in CI
- **WHEN** `cargo test --release` runs
- **THEN** every example's scenarios pass (jeep, port crane, Cargo Steady, bizjet) except the
  known gaps each Rust test names with its reason (jeep 2, port crane 10: seat-axis ramp);
  the old cargo copter is checked for its layout only
