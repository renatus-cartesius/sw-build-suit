# Cargo Copter (`examples/cargo_copter`)

Details, history of the six flight logs and in-game checks: `examples/cargo_copter/README.md`.
The flying version is Cargo Steady (`examples/cargo_steady`, last section); the requirements above
it describe `examples/cargo_copter`, whose thrust-by-motor-speed design the game disproved.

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

### Requirement: Thrust vectoring
Each motor and propeller SHALL sit on an electric Velocity Pivot whose axis runs along x, so the
propeller tilts fore and aft with its thrust line through the pivot axis. The mixer SHALL close
each pivot's angle loop on its Current Rotation (speed = "Vector gain" × error wrapped to ±0.5 turn, within ±1; gear ratio 4, gain 10: a quarter of the first loop gain, after the ninth log showed the propellers swinging) and
hold the target at 0 when landed. Robotic Pivots (Power) SHALL NOT be used: without an RPS shaft
they hang limp (eighth flight log: the rear propellers stalled, the copter flipped nose up). The mixer SHALL make "Vector
share" of the forward tilt target by a common propeller tilt and turn the copter by opposite
tilts left and right ("Yaw vector"), within "Max vector"; pitch and roll moments come from
differential motor speed.

### Requirement: Thrust by motor speed
Each propeller SHALL run on its own Large Electric Motor at a fixed blade pitch ("Blade pitch"
0.23), its thrust set by that motor's throttle. The loops SHALL work in thrust units (1 ≈ 24 kN
per propeller) and the mixer SHALL map them to throttles by √("Throttle scale" × command), so one
number calibrates the copter. This replaced collective control after the twelfth flight log; the
game's propellers are still not understood (every build has flipped nose up with the rear
propellers giving less thrust than the front ones; `examples/cargo_copter/STATUS.md`).

#### Scenario: Forward flight
- **WHEN** W is held in flight
- **THEN** the propellers tilt forward and the copter flies at cruise speed (test 04)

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
Its controllers SHALL pass gusty wind (12 m/s, gusts 0.6), motors 2-2.4× slower than the model
(`motor_tau`), 1.5× inertia with wind and a container, 1.25× (empty) and 2.25× (container) the
modelled 0.2 s motor dead time, and sensor dropouts (tests 13-23). The dead-time margin is about
0.25 s empty; a lighter frame reduces it.

#### Scenario: Worst case
- **WHEN** test 17 runs (1.5× inertia, gusty wind, container)
- **THEN** tilt stays under 25° and it stops after full W

### Requirement: Telemetry logger
The logger chip SHALL send, every 0.1 s, the raw sensor channels (including 15-17), the flight
chip's commands, the four motor throttles, the left/right propeller tilts, the battery charge and the
sensor's validity to `localhost:8765/log_cargo`.

#### Scenario: Calibrating the propellers
- **WHEN** the user flies with `swb telemetry` running
- **THEN** the server's `_cargo` log has the commands and attitude; the propellers' speeds are not
  logged yet (a Torque Meter per shaft is the plan, STATUS.md)

## Cargo Steady (`examples/cargo_steady`)

### Requirement: Thrust by collective
Each propeller SHALL run behind a 1:1 gearbox on a Medium Electric Motor held at throttle 1 in
flight (0 when landed), with `blade_pitch` 0 so the collective is the blade pitch. The mixer SHALL
turn each propeller's thrust share into a collective `√share / (rps / "Full rps")^1.5` (shaft
speed from that propeller's torque meter, at least half of "Full rps" 19.8), because the game's
thrust grows with pitch² and the shaft speed (game-facts, "Aircraft propeller thrust").

#### Scenario: Hover on the game engine
- **WHEN** test `hover` runs with `--engine game`
- **THEN** the copter holds level for 40 s without input (attitude within about ±2°)

### Requirement: Crisp seat axes
The pilot seat SHALL set `<axis_sensitivity x="1" y="1" z="1" w="1"/>` so the axes reach the
pressed value in one tick, as the chips' set points assume (game default: 1% a tick).

#### Scenario: Climb input
- **WHEN** the up arrow is pressed
- **THEN** `pilot.axis_4` is 1 on the next tick on both engines

### Requirement: Landing by height
The flight chip SHALL remember the sensor height while landed; when the pilot commands a descent
it SHALL limit the sink rate to `max("Touchdown speed" 0.7, 0.3 · (height above that ground −
0.3))` m/s, and count as landed when the descent is commanded and either the copter is within
0.6 m of that height (1 s) or the lift is 0.1 under hover and the vertical speed under 0.3 m/s
(2 s, for ground at another height). The vertical speed alone is not trusted (game-facts, "Height
and vertical speed on the ground").

#### Scenario: Landing
- **WHEN** the down arrow is held from 20 m
- **THEN** it touches down slowly and its propellers stop (test 08 on both engines)

### Requirement: Known game differences
Cargo Steady's yaw SHALL be expected to be about 20% slower in the game than in the simulator
(test 07 fails on the game engine); a yaw integral that closed the gap broke seven simulator
tests and was removed. Container tests run on the simulator only until the game engine spawns
test objects.

#### Scenario: Yaw on the game engine
- **WHEN** test 07 runs with `--engine game`
- **THEN** the heading after the turn is about 0.124 turns (0.14 expected)
