# Bizjet (experimental)

An eight-seat business jet: two pilots and six passengers in a pressurised-looking cabin, one
jet engine with two nozzles, low straight wings, a T-tail, fixed tricycle gear and a fly-by-wire
flight computer (the pilot sets a pitch and a bank, not a control surface). It builds without
other warnings than the game's own overlaps in the engine module, and nine scenario tests pass in
the simulator (`swb test`): engine start, takeoff and climb, pitch hold, banked turns, steering,
a crosswind, sensor dropouts and a landing.

> **Experimental.** The simulator's aerodynamics and jet engine are new, simplified and *not
> calibrated against the game*, and nothing here has flown in the game yet. The tests prove the
> airplane is stable and controllable in the model; whether it lifts off, which way a surface
> turns and whether the engine starts is for the first game flight to show (see "Check in game").
> The flight logger records exactly what is needed to calibrate the model.

| file | |
| --- | --- |
| `src/bizjet.swbl` | vehicle: fuselage, engine module, wings, tail, gear, seats, wiring |
| `mc/flight.swmc`, `lua/flight.lua` | flight computer (6 x 6): engine start, pitch and bank attitude control, rudder, nose-wheel steering, brakes |
| `mc/logger.swmc`, `lua/logger.lua` | telemetry to `swb telemetry` on the game PC |
| `tests/*.toml` | scenario tests (below) |

```sh
swb test examples/bizjet            # run the tests locally
swb install bizjet                  # on the game PC: build on the server, copy into the game
swb telemetry                       # on the game PC while flying: logs to flight_log_bizjet.csv
```

## Controls

The pilot sits front right (the copilot's seat has no controls).

| key | |
| --- | --- |
| hotkey 1 | engine start / stop |
| hotkey 2 | parking brake on / off (on at spawn, and whenever the engine is off and it stands still) |
| up / down arrows | throttle up / down (a lever that stays where you leave it) |
| S / W | pitch up / down: the stick sets a pitch attitude (±0.35 rad) that holds when released |
| D / A | bank right / left: the stick sets a bank angle (±0.6 rad); released, the wings come back level |
| right / left arrows | rudder, and nose-wheel steering on the ground |

Takeoff: release the brake, start the engine, wait for the starter to end (the engine idles on
its own), full throttle, rotate with a short pull of S (at about 60 m/s in the simulator) and let
the pitch hold. To land, throttle back and keep the nose level; brake with hotkey 2 once down.

## Layout

Front is +z, +x is the pilot's right; 1 voxel = 0.25 m. Mass about 3.4 t.

- **Engine module**: the game's own jet engine (intake, compressor, combustion chamber, turbine,
  two exhausts, two fuel tanks, shaft pipes, start motor, gearbox, two generators) copied part
  for part from the shipped jet `default_ai_aircraft/vehicle_45` (parts and coordinates), which is
  why the airframe is built around it: the engine sits above and behind the cabin, the nozzles at
  the sides of the tail boom. The fuel tank overlaps the combustion chamber in the game's file
  too. There is no fuel port (an open port leaks fuel): fill the tanks at the workbench.
- **Airframe**: one `loft` shell (a 1-voxel skin through nine cross-sections: slender tail cone
  rising to the fin, a deep section around the engine, the cabin, a long nose) with a door on
  the left, cabin windows and the cockpit windscreen cut out with `skip`. Wings: four `wing_xl` sections (about 28 m² by the game's surface areas) placed as
  the game's own aircraft place wings (`up -x`, span along the part's y, chord along z), ailerons
  on the trailing edge outboard. Tail: a `wing_xl` fin with a rudder, a T-tail stabiliser of three
  `wing_large` sections with two elevators. All control surfaces are `control_surface_medium`.
- **Gear**: a steerable `wheel_advanced_3_sus` at the nose, two `wheel_advanced_5_sus` mains
  behind the centre of gravity. Fixed gear.
- **Power**: the generators on the engine shaft charge two medium batteries that run the start
  motor, compressor, turbine, gearboxes, control surfaces and the sensor.

## Controller

The flight computer is **fly-by-wire without a gyro**: it takes pitch and bank from the physics
sensor's direct local-tilt channels 15/16 (avoiding Euler branch jumps), and their rates from the
body-rate channels.

- **Pitch**: the stick moves a target pitch (0.25 rad/s of stick, limited to ±0.35 rad and to
  within 0.3 rad of the actual pitch), a PID (P 1.5, D 1.2 on the pitch rate, I 0.4 that takes up
  the trim as speed changes, off below 25 m/s) drives both elevators.
- **Bank**: D / A set the target bank, a PID (P 1.2, D 0.8, I 0.1) drives the ailerons, left
  and right with opposite signs.
- **Rudder**: a yaw damper (gain 1) and the pedals.
- **Sensor dropouts**: the game's physics sensor was seen to drop out (height 0, roll and pitch at
  ±π, rates right) on the cargo copter; the computer follows the rate channels while the angles
  jump and takes the angles again when they agree (test 08).
- **Engine**: hotkey 1 starts it: the start motor and the compressors run at a throttle of 0.3
  until the chamber's RPS passes "Start RPS" (or 25 s), then it idles at 0.15 and the throttle
  lever adds up to full.

Properties (the chip's settings in game): the gains above, "Max pitch", "Max bank", **"Elevator
sign", "Aileron sign", "Rudder sign"** (1 or −1), "Start RPS" and "Steer gain".

## Tests

| test | |
| --- | --- |
| `01_on_ground` | stands level on its wheels, engine off, brake on |
| `02_engine_start` | the engine starts, idles, stops |
| `03_takeoff` | full throttle, rotation, lift-off and climb at a held pitch |
| `04_level_flight` | the stick sets a pitch that holds when released |
| `05_bank_turn` | D banks right and the airplane turns right; released, the wings level |
| `06_taxi_steering` | on the ground the right arrow steers to the right |
| `07_crosswind` | takeoff and climb in a gusty 10 m/s crosswind |
| `08_sensor_dropout` | the sensor drops out for 8 s every 20 s in flight |
| `09_landing` | throttle back, glide, touch down on the wheels, brake to a stop |

## In the simulator

New models in `swb-sim` (`crates/swb-sim/src/aero.rs`), uncalibrated:

- **Wings and control surfaces**: each is a flat plate (normal along the part's x) with the
  game's own `rudder_surface_area` (× 0.1 m² per unit) and a stall, plus a camber lift for main
  wing sections; a control surface turns its plate by its input (±0.5 rad at 1).
- **Jet engine**: a spool state (3 s up, 2 s down) follows the chamber's throttle (0.25 idle with
  the starter), every exhaust pushes the vehicle with `jet_thrust_full` (9000 N here) × spool²
  along the nozzle's axis; the chamber and compressors report their RPS (30 at full).
- **Not modelled**: the engine's gas path (a jet with unconnected parts still flies), fuel use,
  electricity, damage, ground effect, propeller effects, thrust falling with speed.

`swb.toml` sets the aircraft's numbers: a low fuselage drag (`air_drag`), a low `linear_damping`
(the game's 0.1 per second would be a strong brake at 70 m/s) and `jet_thrust_full`.

## Check in game

1. **Does it lift off, and which way do the wings lift?** The wings are placed as the game's
   own aircraft place theirs, but the aerofoil's camber side is unknown to the simulator. If it
   does not lift off at 60–80 m/s, or the nose keeps pitching down, flip the wing sections
   (`up -x` → `up +x`).
2. **Control directions**: with the stick back the elevators should raise the nose; D should roll
   right; the right arrow should yaw right. If a surface works the other way, set its sign
   property to −1.
3. **Engine start**: hotkey 1 should spin the engine up and keep it running. If the starter never
   ends, lower "Start RPS"; if the engine does not light, the module's plumbing needs a look in
   the game (it is copied from `vehicle_45` including its start logic as far as known).
4. **Thrust and speed**: the simulator's 9000 N per exhaust is a guess. Fly with `swb telemetry`
   running and send the log: the columns are the sensor's position, angles, speeds and rates, the
   surface commands, throttle and engine speed.
