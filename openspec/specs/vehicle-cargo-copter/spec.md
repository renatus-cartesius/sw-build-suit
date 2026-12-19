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

### Requirement: Controls
In flight W/S SHALL set forward speed, A/D sideways speed (rolling the copter), the up/down arrows
climb rate and the left/right arrows the turn rate.

#### Scenario: Sideways
- **WHEN** D is held in a hover
- **THEN** it flies to the right (test 06)

### Requirement: Fixed propellers and yaw fans
The four propellers and their motors SHALL be on the main body, with no joint: the copter moves
forward and sideways by tilting the whole frame, pitch and roll moments from differential
collective. Two builds with the propellers on pivots (Robotic Pivots, then Velocity Pivots for
thrust vectoring) lifted only at the front in game and flipped nose up (eighth and eleventh
flight logs). Four Small Ducted Fans on Small Electric Motors at the nose and tail, blowing
sideways, SHALL turn it: the right-turn pair (nose right, tail left) at "Yaw fan bias" + u, the
left-turn pair at bias − u, u = yaw command × "Yaw fan gain" × "Yaw fan sign"; all off when landed.

The loops SHALL work in thrust units (1 ≈ 24 kN per propeller) and the mixer SHALL map them to
collectives by "Collective scale" (0.35: the game's propellers give about 70 kN at full
collective), so one number calibrates the copter.

#### Scenario: Forward flight
- **WHEN** W is held in flight
- **THEN** the frame tilts nose down and the copter flies at cruise speed (test 04)

#### Scenario: Turn
- **WHEN** the right arrow is held in a hover
- **THEN** the yaw fans turn it right and, released, it settles on the new heading without a yaw
  pendulum (tests 07, 18, 19)

### Requirement: Ground drive on the wheels
The four wheels SHALL be fixed (no joints). Landed, the copter SHALL drive like a car: a Small
Electric Motor on each wheel (W/S × "Drive throttle"), both axles steering (A/D, the rear axle
opposite), brakes when W/S are released, the propellers off. The up arrow takes off from the
wheels; the copter counts as landed again only after the down arrow has commanded a descent,
it has touched down and stopped sinking for 2 s.

#### Scenario: Driving
- **WHEN** W is held on the wheels
- **THEN** it drives forward with the propeller motors off; released, the brakes stop it (test 26)

### Requirement: Lowering the magnets
Each Mag-All SHALL hang 0.5 m under an electric Velocity Pivot (axis along z) on the deck's
underside. Key 3 SHALL toggle the arms: up (±"Arm up", outwards on both sides, the state at
spawn) or straight down, where the magnets' faces meet the roof of a container under the copter
standing on its wheels. The gear chip SHALL close each arm's angle loop on its Current Rotation.

#### Scenario: Picking up a container on the wheels
- **WHEN** it stands on its wheels astride a container, key 3 is pressed and the magnets are on
- **THEN** all four magnets connect and it lifts the container (test 27; also 25)

### Requirement: Container carrying
It SHALL carry one shipping container (1392 kg) on four Mag-Alls whose faces, lowered, sit at the
roof when the wheels are on the ground, hover level with it and fly it at least 500 m with the generator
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
