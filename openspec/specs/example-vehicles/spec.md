# Example vehicles (`examples/`)

Each example is a complete project with a README (controls, layout, controllers, tests, what the
simulator does not prove, what to check in game) and a Rust test running its scenarios.

## Requirements

### Requirement: Jeep
`examples/jeep` SHALL be a car with the game's modular 1x1 engine, a 5-speed gearbox with a final
drive, an automatic clutch (PID on engine speed while pulling away), a governor idle, a rev limiter
and instruments; 12 scenario tests.

#### Scenario: Pulling away
- **WHEN** W is held in first gear
- **THEN** the engine never sags below idle and the jeep accelerates

### Requirement: Port crane
`examples/port_crane` SHALL be an all-electric wheeled manipulator (turret, shoulder, elbow, wrist
pivots, a magnetic spreader) that moves a shipping container; 14 scenario tests.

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
`examples/cargo_copter`: see `specs/vehicle-cargo-copter/spec.md`; its state and open problems are
in `examples/cargo_copter/STATUS.md`.

#### Scenario: Suite
- **WHEN** `swb test` runs in the project
- **THEN** all 28 scenarios pass
