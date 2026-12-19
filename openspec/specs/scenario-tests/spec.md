# Scenario tests

## Requirements

### Requirement: Test files
A project's `tests/*.toml` SHALL each describe one scenario: `name`, optional `vehicle`,
`description`, `sim` overrides, `[[object]]` boxes (name, at, size, mass) and ordered
`[[step]]`s with `set` (held controls), `press` (0.25 s pulses), `run` seconds, `expect` (at the
end of the step) and `always` (every tick) conditions over signals.

#### Scenario: Unknown signal
- **WHEN** a condition names a signal that does not exist
- **THEN** the failure lists the signals that part has

### Requirement: Signals
Signals SHALL include every part output (`part.node`, names from `custom_name`, the chip's name or
`<part id>_<n>`), engines, electric motors, wheels, fans/propellers (`spool`, `pitch`), Mag-All
faces, test objects (`<object>.x/y/z/tilt/speed`) and `vehicle.x/y/z/speed/forward_speed/kmh/
clearance/tilt`.

#### Scenario: Container tracking
- **WHEN** a test spawns `[[object]] name = "container"`
- **THEN** `container.y` and `container.tilt` are available

### Requirement: Running tests
`swb test` SHALL run a project's tests locally (`-f` filter, `-v` values, `--trace` time series of
the signals in the conditions); `swb test --remote` SHALL push, build and test on the server
(`SWB_SERVER`). Each example also has a Rust test in `crates/swb-server/tests/` that runs its
scenarios in `cargo test`.

#### Scenario: Regression in CI
- **WHEN** `cargo test --release` runs
- **THEN** every example's scenarios pass (jeep, port crane, cargo copter, bizjet)
