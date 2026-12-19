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
Force emitters SHALL spool towards the shaft speed of the motor driving them (`fan_delay` dead
time, `fan_tau_up/down`, `fan_exponent`), thrust = full × spool². Ducted fans use
`fan_thrust_full × force_emitter_max_force / 10000`. Parts with a Collective input (Aircraft
Propeller) use `prop_thrust_full × spool² × pitch`, the blade pitch following the collective
(clamped 0-1) after `prop_delay` with time constant `prop_tau`. Signals: `<part>.spool`, and
`<part>.pitch` for propellers. Reaction and drag torque are not modelled.

#### Scenario: Collective sets thrust
- **WHEN** the motor runs at full speed and the collective steps from 0.2 to 0.4
- **THEN** thrust doubles after the dead time with a 0.2 s lag (defaults 70 kN, 0.1 s, 0.2 s)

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
- **WHEN** a test sets `sim = { prop_tau = 0.5 }`
- **THEN** only that test runs with the slower blade pitch
