# Game facts

Facts verified in Stormworks itself (flight logs fed back through `swb telemetry`, decompiled
presets, in-game trials). The simulator, the examples and the skill must agree with them. Each
requirement names its source.

## Requirements

### Requirement: Physics sensor Euler channels
The physics sensor's channels 4-6 SHALL be treated as the game's Euler angles, not as body pitch
and roll: ch4 is a tilt about the **world** x axis (nose down positive when facing +z), ch5 the
heading, ch6 a roll about the sensor's own forward axis (right side up positive). For small tilts
the body's pitch is `ch4 · cos(ch5)` and its roll `ch6 − ch4 · sin(ch5)`.
Source: cargo copter's fourth flight log (rate channels matched these derivatives at 0.999
correlation; the raw angles read a quarter of the pitch rate at heading 1.35 rad).

#### Scenario: Hovering turned away from the start heading
- **WHEN** a controller hovers at heading 1.35 rad
- **THEN** it SHALL derive pitch and roll from the direct tilt channels (or the conversion above),
  never from raw ch4/ch6 (`examples/cargo_copter/tests/24_hover_turned.toml`)

### Requirement: Euler branch jumps
The Euler channels SHALL be expected to jump to another valid branch (A = B = ±π with zero rates)
near a gimbal lock; attitude control SHALL use the direct local-tilt channels 15 (tilt about the
local Z axis, nose-up positive, turns) and 16 (local X, right-side-up positive, turns) and the
compass on channel 17 (turns, left-positive).
Source: fifth flight log (heading 1.48 rad on the ground; the old conversion invented a −6.25 rad
roll just after takeoff).

#### Scenario: Branch jump during a hover
- **WHEN** the Euler output jumps through its ±π branch
- **THEN** the controller's tilt stays continuous and the sensor stays valid (test 24 injects it)

### Requirement: Angular rate channels
Channels 10-12 are angular rates in **turns per second** (×2π for rad/s). Channels 10 and 12
SHALL NOT be read as body pitch and roll rates: they turn with the heading. With h the compass
(channel 17, ×2π), the rate of the direct nose-up tilt (channel 15) is −(cos h·ch10 + sin h·ch12)
(tenth flight log, r = 0.985, slope 1.00, across headings 0 and 165°) and the rate of the
right-side-up tilt (channel 16) is taken as sin h·ch10 − cos h·ch12 (the orthogonal rotation;
the log's roll motion was small, r ≈ 0.66). Read as body rates, the tilt loop's damping changed
sign facing backwards and the cargo copter flipped nose up at takeoff. The roll relation did not
hold at every heading, so controllers SHALL take tilt rates from the per-tick change of channels
15 and 16 (as the cargo copter and bizjet do), not from channels 10 and 12. Channel 11 is the yaw
rate. The yaw-rate channel is right-positive while the
compass heading is left-positive, so their signs SHALL be converted independently ("Yaw sign"
and "Yaw rate sign").
Source: `docs/bird1.md` (units), sixth flight log (shared sign made a left spin command more left
yaw until the copter rolled over).

#### Scenario: Taking off facing backwards
- **WHEN** the copter takes off or hovers facing about 180° from north
- **THEN** its tilt damping still damps (test 28; the old body-rate reading flips it)

#### Scenario: Holding a heading
- **WHEN** the copter yaws left
- **THEN** the compass increases and ch11 is negative, and the heading loop damps the turn
  (tests 07, 18, 19)

### Requirement: Sensor dropouts at low power
Controllers SHALL survive physics-sensor dropouts: height reads 0 and roll/pitch ±π while the
rates stay right, seen when the electrics run low.
Source: second flight log.

#### Scenario: Dropout in flight
- **WHEN** the sensor drops out for 12 s every 30 s
- **THEN** the copter dead-reckons from the rates and stays level (test 20)

### Requirement: Ducted fan response
Large Ducted Fans driven by Medium Electric Motors SHALL be modelled with thrust proportional to
the spool squared, spool following √throttle with a lag of about 1 s and a dead time of 0.2-0.5 s;
a fan share of 1 gives about 13.8 kN; the frame turned about 1.5× faster per unit of command than
Bullet's compound inertia (`inertia_scale` 0.65).
Source: cargo copter's first and third flight logs (`examples/cargo_copter/README.md`).

#### Scenario: Calibrated project
- **WHEN** the cargo copter's tests run
- **THEN** `swb.toml [sim]` applies `fan_tau_up/down = 1.0`, `fan_delay = 0.2`, `inertia_scale = 0.65`

### Requirement: Telemetry path
A vehicle's Lua SHALL send logs only to `localhost` (`async.httpGet(port, path)`); a listener on
the game PC forwards them.
Source: game API (no remote hosts); `swb telemetry`.

#### Scenario: Logging a flight
- **WHEN** the logger chip calls `async.httpGet(8765, '/log_cargo?c=...&d=...')`
- **THEN** `swb telemetry` on the game PC posts the row to the server's `/api/telemetry/cargo`

### Requirement: Chip properties in Lua
Lua SHALL read tunables with `property.getNumber(name)` and fall back to a default equal to the
chip's `.swmc` default; in game the call returns the chip's stored value.

#### Scenario: Changing a default
- **WHEN** a `.swmc` property default changes
- **THEN** the Lua fallback changes with it

### Requirement: Wheels and steering
Advanced wheels SHALL be placed with no rotation (axle along x, written without `r`), right-hand
wheels mirrored (`c_t = 2`); a plain wheel steers left for +1, a mirrored one right; wheels take
power on their axle ends.
Source: `preset_tractor`, jeep trials (`docs/drivetrain.md`).

#### Scenario: Unmirrored right wheels
- **WHEN** the right wheels are not mirrored
- **THEN** the vehicle creeps sideways (the cargo copter drifted 0.9 m at spawn in the simulator)

### Requirement: Part placement quirks
A part the game saves without `r` SHALL be written `rot default`; an explicit identity can turn it
inside out (engine blocks) or hide it (wheels). The Linear Speed Sensor SHALL face +y with up +z
to measure forward speed. A rudder's positive input turns the nose left. A positive velocity on a
turret or velocity pivot turns it clockwise looking along its axis.
Source: decompiled presets, jeep, bizjet and port crane trials.

#### Scenario: Engine copied from a preset
- **WHEN** an engine cluster is copied from `preset_engines`
- **THEN** its `rot default` marks come along from a fresh decompile

### Requirement: Fuel and engines
Fuel tanks SHALL have no open fluid port (it leaks fuel; fill at the workbench). A modular
engine's clutch SHALL never close in a step (the game stalls the engine).
Source: user reports on the jeep and the cargo copter.

#### Scenario: Diesel generator
- **WHEN** the generator chip starts the engine
- **THEN** the clutch closes over seconds once the engine runs and opens at once on a sag

### Requirement: Shipping container
The game's container (`preset_vehicles_advanced/container.xml`) SHALL be taken as 11 x 11 x 29
voxels (2.75 x 2.75 x 7.25 m), 1392 kg.

#### Scenario: Container tests
- **WHEN** a test spawns a container
- **THEN** it uses `size = [2.75, 2.75, 7.25]`, `mass = 1392`

### Requirement: Aircraft propeller thrust
Aircraft Propellers SHALL be modelled as the game computes them (`force_emitter` tick, read in
`server64.exe` and checked live; formula in `crates/swb-gamehost/re/README.md`): the blade pitch
is `clamp(blade_pitch + collective, −1, 1)`; the blades take a speed `e` from the shaft network
that grows with shaft speed, pitch and axial inflow and saturates, and the thrust is
`e · I · 1500 · efficiency` (I = 0.125 · blades · max_force / 1000, 35 for the 4-blade
propeller). The propeller is a drag on its shaft: it never drives it. With an electric motor at full
throttle (Medium, through a 1:1 gearbox, in Cargo Steady) the shaft holds about 19.8 rps whatever the load, so the collective sets the thrust:
about 17 kN · p² per propeller at 1:1. The blades spin as a separate body: no steady reaction
torque reaches the frame.
A part saved without `blade_pitch` takes `force_emitter_default_pitch` (1 for aircraft
propellers and main rotors, 0 for the tail rotor), so pitch = 1 + collective: full thrust from
spawn. This, with motors competing for one battery's supply, is the most likely reason every
earlier propeller cargo copter flipped; `swbl` now writes `blade_pitch="0"`.
Source: decompiled `force_emitter` tick, live read e = 0.08185 at p 0.5 and 19.89 rps (formula:
0.0818); prop rig on the game engine against the simulator (shaft speeds within 0.2 rps).

#### Scenario: Collective sets thrust
- **WHEN** an electric motor at throttle 1 drives an Aircraft Propeller with `blade_pitch` 0
- **THEN** the shaft runs near 19.8 rps and the thrust follows the collective squared
  (`examples/cargo_steady`, tests 03 and hover on both engines)

#### Scenario: Missing blade_pitch
- **WHEN** a vehicle file has no `blade_pitch` on an aircraft propeller
- **THEN** the propeller runs at pitch 1 plus the collective

### Requirement: Electric motors
Electric motors SHALL be taken from the catalog: Small max_motor_force 400, Medium 2000, Large
10 000 (catalog `max_motor_speed` 10, but in the game a motor at throttle 1 runs its shaft
towards 20 rps, see below); mass 5, 100, 400 kg; sizes 1, 3x3x3, 5x5x5.
They have Throttle, Electric and an RPS power node only: no speed output. Each tick the motor
moves its speed S towards ±20 rps by `clamp((±20 − S)·|throttle|, ±2·|throttle|)` scaled by the
electric supply factor f (the share of the demand the battery network delivers, about 0.758),
then `S = 0.995·S`; it adds its definition's `force_emitter_max_force` (Small 2, Medium 60,
Large 250) to the shaft network's inertia. Motors on one battery share its supply. Through a
gearbox, torque moves on alternate ticks (half the mean rate). A Torque Meter
(`torque_meter`: one power node, RPS and Torque number outputs) reads a power network's speed.
The game's AI aircraft drive their propellers from a Medium motor through two 1x1 gearboxes.
Source: game definitions, `missions/default_ai_aircraft/vehicle_49.xml`.

#### Scenario: Logging a shaft's speed
- **WHEN** a log needs a propeller's or wheel's speed
- **THEN** a Torque Meter on that power network supplies it

### Requirement: Spawn height
A vehicle SHALL be expected to load at the height it was saved at in the editor and drop to the
ground (the cargo copter fell about 10 m, 13 m/s); `editor_placement_offset` in the XML (bird1
has y = −5.5) shifts the placement. A controller SHALL not count the drop as flight.
Source: cargo copter session 20 (`y` 22.8 → 13.06 m before any input).

#### Scenario: Landing on spawn
- **WHEN** the vehicle loads above the ground
- **THEN** its chips stay in the landed state through the drop

### Requirement: Rotors and the gyro
Helicopter rotors (`rotor_coaxial_light` 10 kN, `_small` 50 kN, `_large` 200 kN, `tail_rotor`
4 kN; the old `*_rotor` parts are deprecated) take Collective plus cyclic Pitch and Roll inputs
and a power shaft; the `gyro` part takes yaw, pitch, roll and up/down and outputs stabilised
values (Auto-hover input, needs electricity). A working workshop tandem cargo helicopter drives
two Light rotors from two modular engines through clutches, feeds the seat axes through the gyro
to both rotors' cyclic, and yaws by opposite lateral cyclic on the front and rear rotors.
The simulator models neither.
Source: game definitions; the user's `debug/cargo_copter_workshop.xml` (not in git).

#### Scenario: Choosing a lift system
- **WHEN** a heavy-lift vehicle is designed
- **THEN** rotors with cyclic and the gyro are an option the game itself supports, at the price
  of no simulator tests

### Requirement: Robotic joints
Robotic Hinges (`multibody_robotic_hinge_01_a`) and Robotic Pivots (Power)
(`multibody_robotic_pivot_01_a`) SHALL be treated as shaft-powered: they take their force from an
RPS input and hang limp on electricity alone. Evidence: the port crane (its README), and the cargo
copter's propeller build, whose leg hinges never moved and whose vector pivots flopped (the rear
propellers stalled and the copter flipped nose up; seventh and eighth flight logs). A joint that
must move or hold under load on electric power alone SHALL be an electric one:
`multibody_velocity_pivot_a` (Rotational Speed in, Current Rotation out, force 1000 × gear
ratio), `multibody_compact_pivot_robotic_a` (force 200) or `linear_compact_base` (Slider Speed,
10 kN), with any angle loop closed in a chip on the Current Rotation, as the port crane does.

#### Scenario: Servo on electric power
- **WHEN** a part must turn to an angle and hold it with only a battery
- **THEN** it is a Velocity Pivot driven by speed = gain × (target − Current Rotation)

### Requirement: Unmeasured parts
Wings, control surfaces and
jet engines SHALL be treated as uncalibrated until a flight log fits them; their READMEs list the
in-game checks.

#### Scenario: New wing
- **WHEN** a winged vehicle flies in game
- **THEN** its log (speeds, angles, control inputs) or a game-engine test fits the plate model

### Requirement: Seat axes ramp
A seat's axis outputs SHALL be taken as moving towards the pressed value by
`value += (target − value) · s²` per tick, s being the axis sensitivity from the seat's
`<axis_sensitivity x y z w>` element (0.1 when absent: 1% of the remaining way per tick, 45%
after one second). A controller that needs crisp inputs sets the sensitivity to 1.
Source: seat update in `server64.exe` (`crates/swb-gamehost/re/README.md`, "Seats").

#### Scenario: Default sensitivity
- **WHEN** a pilot holds an arrow key on a seat without `axis_sensitivity`
- **THEN** the axis output reaches 0.45 after one second, not 1

### Requirement: Seat hotkey modes
Seat hotkeys 1-6 SHALL be push buttons only when the seat element has `hotkey_N="1"`
(N = 0-5); absent or 0 they toggle on every press. The game's seats save `"1"`.
Source: `server64.exe` seat update; cargo copter generator and magnet tests on the game engine.

#### Scenario: Compiled seat
- **WHEN** `swbl` compiles a seat without hotkey settings
- **THEN** it writes `hotkey_0` to `hotkey_5` = 1, and the simulator treats them as push buttons

### Requirement: Height and vertical speed on the ground
A controller SHALL NOT detect a landing from the vertical speed alone: standing on its wheels in
the game, the cargo copter's vertical speed wanders by about ±0.5 m/s. Height above the ground it
took off from (the physics sensor's height minus the height when landed) is reliable.
Source: Cargo Steady test 08 on the game engine.

#### Scenario: Touchdown
- **WHEN** the copter sinks onto the ground
- **THEN** it counts as landed once within 0.6 m of its takeoff height (test 08, both engines)

### Requirement: Microcontroller script size
A microcontroller's Lua script SHALL be at most 4096 characters; `swb` refuses a longer one.
Source: game editor limit.

#### Scenario: Long script
- **WHEN** a script grows past 4096 characters
- **THEN** `swb build` and `swb test` fail with its length

### Requirement: Open differences between game and simulator
The following SHALL be treated as not matched yet: Cargo Steady yaws about 20% slower in the game
for the same vectoring command (peak 0.36 against 0.46 turns/s, test 07); the game vehicle is
heavier (3405 kg against 3194 kg; fluids); a diesel generator holds 10.3 rps in the game where
the simulator gives more (test 02); the jeep and the port crane steer and pull away more slowly
in the game (jeep test 07: x 3.7 m in game, 9.8 m in the simulator).
Source: game-engine runs of 2026-12-20.

#### Scenario: Yaw test
- **WHEN** `examples/cargo_steady` test 07 runs on the game engine
- **THEN** it fails by turning 0.124 of a turn instead of more than 0.14
