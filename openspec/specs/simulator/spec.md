# Simulator (`crates/swb-sim`)

## Requirements

### Requirement: Rigid bodies and joints
The simulator SHALL build one Bullet rigid body per vehicle body from merged voxel boxes, with
compound inertia scaled by `inertia_scale`, and join bodies with hinge (pivots, hinges) and slider
(pistons) constraints driven by Bullet motors: position drive for "Rotation Target" parts, velocity
drive for "Rotational Speed" parts, extension for pistons. A joint's force is `max_motor_force ×
gear_ratio × max_force_scalar`; an omitted `gear_ratio` counts as 1 (not the editor's default).

#### Scenario: Folding legs
- **WHEN** the cargo copter's gear chip sets its robotic hinges to ±0.25
- **THEN** the legs fold a quarter turn (test 25)

### Requirement: Physics sensor
The physics sensor composite SHALL report position (ch1-3), the game's Euler angles (ch4 tilt
about world x, ch5 heading left-positive, ch6 roll about the forward axis; `aero::game_euler`),
body velocities (ch7-9), body angular rates from the change of the sensor's axes in turns/s
(ch10-12, yaw right-positive), speed (ch13), angular speed (ch14) and direct local tilts Z/X and
the compass in turns (ch15-17). `sensor_glitch_*` injects dropouts (height 0, angles ±π).

#### Scenario: Euler round trip
- **WHEN** `game_euler` decomposes axes built from known angles at any heading
- **THEN** it returns those angles (unit test `euler_angles_round_trip_at_any_heading`)

### Requirement: Fans and propellers
Force emitters without a Collective input (ducted fans) SHALL spool towards the shaft speed of
the motor driving them (`fan_delay` dead time, `fan_tau_up/down`, `fan_exponent`), thrust =
`fan_thrust_full × force_emitter_max_force / 10000` × spool².
Parts with a Collective input (Aircraft Propellers, rotors) SHALL follow the game's own
propeller and motor rules (game-facts, "Aircraft propeller thrust" and "Electric motors"): each
tick every electric motor on the propeller's shaft group (directly or through gearboxes, speeds
scaled by the ratio) moves the shaft towards ±20 rps with the game's motor law and supply factor
`motor_supply`, adding its `force_emitter_max_force` as inertia; the blades take the speed `e`
of the game's formula from the shaft and push `e · I · 1500 · efficiency` along their axis, with
the axial inflow of the previous tick. A geared pair's lumped inertia is doubled (the game moves
torque through a gearbox on alternate ticks). Signals: `<part>.rps` (shaft speed after the
blades), `<part>.net_rps`, `<part>.inflow`, `<part>.thrust` and `<part>.pitch`. Reaction torque
on the frame is not modelled (the game has none in steady running).

#### Scenario: Collective sets thrust on a Large motor
- **WHEN** a Large Electric Motor at throttle 1 drives an Aircraft Propeller at collective 0, 0.5
  and 1
- **THEN** the shaft stays at 18.5-20.5 rps and the thrust is 0, then grows about fourfold from 0.5
  to 1 (unit test `collective_sets_propeller_thrust_on_a_large_motor`)

#### Scenario: Prop rig against the game
- **WHEN** the same throttle and collective steps run on both engines
- **THEN** steady shaft speeds agree within 0.2 rps

### Requirement: Seats
A seat's axis outputs SHALL ramp towards the pressed value as in the game,
`value += (target − value) · s²` per tick with s from the seat's `<axis_sensitivity>` (0.1 when
absent). Its hotkeys SHALL be push buttons where the seat has `hotkey_N="1"` and toggle on each
press otherwise.

#### Scenario: Default seat
- **WHEN** a test holds `pilot.axis_2 = 1` on a seat without `axis_sensitivity`
- **THEN** the axis output is about 0.45 after one second

### Requirement: What is not simulated
The simulator SHALL be taken as not modelling electricity (batteries never run down, motors draw
nothing; the motor supply factor is the constant `motor_supply`), fuel use, heat, fluids, damage, propeller reaction torque, helicopter rotors and their
cyclic, the gyro part, and the game's spawn at editor height (vehicles spawn at `spawn` or on the
ground). Vehicles relying on these list in-game checks in their README.

#### Scenario: A design on rotors
- **WHEN** a vehicle uses rotors or the gyro
- **THEN** its tests cover only what else it does, and its README says flight is unproven

### Requirement: Wheels
Advanced wheels SHALL be raycast suspensions with tyre friction, brakes and steering. Suspension
rates and tyre impulses SHALL use the whole vehicle's mass shared over its grounded wheels, so a
wheel on a sub-body (a leg on a hinge) carries the frame.

#### Scenario: Driving on folding legs
- **WHEN** the cargo copter drives on its four leg-mounted wheels and their motors
- **THEN** it rolls at several m/s and the brakes stop it (test 26)

### Requirement: Aerodynamics and jets
Wings, control surfaces and fins SHALL be flat plates with stall and camber lift
(`rudder_surface_area × surface_area_unit`); jet engines a spool state pushing along each exhaust.
Uncalibrated.

#### Scenario: A plate lifts and stalls
- **WHEN** the angle of attack passes the stall
- **THEN** lift falls (unit test `a_plate_lifts_against_the_flow_and_stalls`)

### Requirement: Environment and limits
The simulator SHALL apply gravity, damping, air drag, buoyancy and gusty wind (`wind_speed`,
`wind_heading`, `wind_gust`) at the voxels' centre, and SHALL stop a world after one hour of game
time (`MAX_TICKS` = 216 000).

#### Scenario: Long test
- **WHEN** a scenario's steps add up to more than an hour
- **THEN** the run is refused

### Requirement: Parameter overrides
Every number field of `Params` SHALL be settable by name (`Params::set_numbers`) from a project's
`swb.toml [sim]`, a test's `sim = {...}` and `swb sim --set`; an unknown name is an error.

#### Scenario: Robustness test
- **WHEN** a test sets `sim = { motor_tau = 1.0 }`
- **THEN** only that test runs with the slower motors
