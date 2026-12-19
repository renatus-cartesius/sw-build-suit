# Cargo Copter (`examples/cargo_copter`)

Details, history of the six flight logs and in-game checks: `examples/cargo_copter/README.md`.

## Requirements

### Requirement: Diesel-electric power only
The copter SHALL be lifted by four Aircraft Propellers, each driven only by its own Medium
Electric Motor; the modular diesel engine SHALL only turn the generator (through its clutch) that
charges the battery. No pipe network joins an engine part and a propeller.

#### Scenario: Power networks
- **WHEN** the vehicle compiles
- **THEN** each propeller shares a power network with exactly one motor and with no engine part
  (`crates/swb-server/tests/cargo_copter_scenarios.rs`)

### Requirement: No gyro
Stabilisation SHALL come from the chips (sensor → flight → mixer) reading a physics sensor; no
gyro part is allowed.

#### Scenario: Parts list
- **WHEN** the vehicle compiles
- **THEN** it contains no part whose id contains `gyro`

### Requirement: Thrust vectoring
Each motor and propeller SHALL sit on a Robotic Pivot whose axis runs along x, so the propeller
tilts fore and aft with its thrust line through the pivot axis. The mixer SHALL make "Vector
share" of the forward tilt target by a common propeller tilt and turn the copter by opposite
tilts left and right ("Yaw vector"), within "Max vector"; pitch and roll moments come from
differential collective.

#### Scenario: Forward flight
- **WHEN** W is held in flight
- **THEN** the propellers tilt forward and the copter flies at cruise speed (test 04)

### Requirement: Folding wheel gear and taxiing
Four 5x5 suspension wheels on Robotic Hinges SHALL hold the skids about 0.7 m up when down and
fold outwards and up on key 3. Landed with the wheels down, W/S and A/D SHALL taxi it by tilting
the propellers at "Taxi lift"; otherwise the brakes hold it.

#### Scenario: Settling onto a container
- **WHEN** it stands on its wheels astride a container with the magnets on and the legs fold
- **THEN** the magnets reach the roof and it lifts the container (test 27; also 25, 26)

### Requirement: Container carrying
It SHALL carry one shipping container (1392 kg) on four Mag-Alls whose faces sit at the roof when
the skids are on the ground, hover level with it and fly it at least 500 m with the generator
running.

#### Scenario: Long haul
- **WHEN** test 12 runs
- **THEN** it covers 350 m or more in a minute at a steady height and stops

### Requirement: Robust to the game's unknowns
Its controllers SHALL pass gusty wind (12 m/s, gusts 0.6), a blade pitch 2.5-3× slower than the
model, 1.5× inertia and 1.5-2.5× the modelled dead time, and sensor dropouts (tests 13-23).
Its blade-pitch dead-time margin in the simulator is about 0.2 s; a lighter frame reduces it.

#### Scenario: Worst case
- **WHEN** test 17 runs (slower pitch, 1.5× inertia, gusty wind, container)
- **THEN** tilt stays under 25° and it stops after full W

### Requirement: Telemetry logger
The logger chip SHALL send, every 0.1 s, the raw sensor channels (including 15-17), the flight
chip's commands, the four collectives, the left/right propeller tilts, the battery charge and the
sensor's validity to `localhost:8765/log_cargo`.

#### Scenario: Calibrating the propellers
- **WHEN** the user flies with `swb telemetry` running
- **THEN** the server's `flight_log_cargo.csv` has the columns needed to fit `prop_*`
