# Example vehicles (`examples/`)

Each example is a complete project with a README (controls, layout, controllers, tests, what the
simulator does not prove, what to check in game) and a Rust test running its scenarios.

## Requirements

### Requirement: Jeep
`examples/jeep` SHALL be a car with the game's modular 1x1 engine, a 5-speed gearbox with a final
drive, an automatic clutch (PID on engine speed while pulling away), a governor idle, a rev limiter
and instruments; 12 scenario tests (2 are known gaps since the seat-axis ramp).

#### Scenario: Pulling away
- **WHEN** W is held in first gear
- **THEN** the engine never sags below idle and the jeep accelerates

### Requirement: Port crane
`examples/port_crane` SHALL be an all-electric wheeled manipulator (turret, shoulder, elbow, wrist
pivots, a magnetic spreader) that moves a shipping container; 14 scenario tests (10 are known gaps since the seat-axis ramp: retune on the
game engine).

#### Scenario: Arm mode
- **WHEN** hotkey 1 switches to arm mode
- **THEN** the brakes hold the vehicle and W/S move the arm

### Requirement: Business jet
`examples/bizjet` SHALL be an experimental 8-seat jet (game engine module copied from
`vehicle_45` with `allow overlaps`, lofted fuselage, flat-plate wings) with 9 scenario tests;
it is not verified in game.

#### Scenario: Takeoff in the simulator
- **WHEN** the takeoff test runs
- **THEN** it rotates and climbs on the aero model

### Requirement: Cargo copter
`examples/cargo_copter`: see `specs/vehicle-cargo-copter/spec.md`; its history is in
`examples/cargo_copter/STATUS.md`. Its tests were tuned to a propeller model the game disproved;
`examples/cargo_steady` supersedes it.

#### Scenario: Layout
- **WHEN** `cargo test` runs `cargo_copter_scenarios.rs`
- **THEN** it checks the layout only

### Requirement: Cargo Steady
`examples/cargo_steady` SHALL be the cargo copter on four collective-controlled Aircraft
Propellers (Medium motors at full throttle through 1:1 gearboxes; `blade_pitch` 0), seat axis
sensitivity 1, and a landing that slows near the ground and detects touchdown by height; 30
scenario tests, passing on the simulator, and its flight tests (takeoff, hover, forward, reverse,
strafe, turn settling, landing, hands-off hover) passing on the game engine. See
`specs/vehicle-cargo-copter/spec.md`, "Cargo Steady".

#### Scenario: Both engines
- **WHEN** `swb test examples/cargo_steady` and the same with `--engine game --site
  15959,23.5,-3173` run
- **THEN** all 30 pass on the simulator, and on the game every test without objects or `sim`
  parameters passes except 02 (generator speed), 07 (yaw rate), 25 (no Mag-All position) and 26
  (taxi)
