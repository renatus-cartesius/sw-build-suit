---
name: stormworks-build
description: Create or change a Stormworks vehicle or microcontroller with this suite — SWBL source, Lua, scenario tests, simulation and a game-ready build. Use when asked to build, design, fix or extend a vehicle, car, boat, aircraft, drivetrain, engine setup or microcontroller (chip) for Stormworks, or to write tests for one.
---

# Building Stormworks vehicles and microcontrollers

The deliverable is a **project that builds without warnings, passes scenario tests in the
simulator, and can be opened in the web UI** — not just XML. Never hand over a vehicle that has
not been driven in the simulator. Write every file (SWBL, Lua, TOML, README, comments) in English.

Language reference: [reference.md](reference.md). Worked examples: `examples/jeep/` (modular
engine, 5-speed box, automatic clutch, 12 tests), `examples/port_crane/` (electric drive,
robotic arm with inverse kinematics, Mag-All spreader, a container moved in the tests) and
`examples/cargo_copter/` (diesel-electric copter on vectored propellers with folding wheel legs, own PID stabilisation, wind and slow-response
robustness tests) and `examples/bizjet/` (an experimental eight-seat jet with a fly-by-wire
chip). Facts about pipes, wheels and gearboxes: `docs/drivetrain.md`. Chip components:
`docs/mc-components.md`. Facts verified in the game (sensor channels and signs, fan lag, part
quirks) and the requirements per capability: `openspec/specs/` (start with
`game-facts/spec.md`); record new in-game facts there.

## Workflow

1. **Understand the goal** in testable terms: what must work (starts, top speed, climbs,
   floats, hovers at altitude…) and the controls (seat axes, hotkeys, buttons).
2. **Find a reference in the game's own files** before designing anything mechanical. Use the
   current presets (`game-data/Stormworks/rom/data/preset_vehicles_advanced/`:
   `preset_engines`, `preset_tractor`, …), not mission vehicles (many predate modular engines).
   ```sh
   swb decompile game-data/.../preset_engines.xml -o /tmp/ref/engines.swbl
   swb inspect --pipes game-data/.../preset_tractor.xml
   ```
   Copy engine/drivetrain clusters part for part with one fixed offset (a small script that
   shifts `at (x, y, z)` works), and rename the parts you wire.
3. **Pick parts** with the catalog; avoid parts marked deprecated:
   ```sh
   swb catalog search gearbox        # "(deprecated)" = not in the game's editor
   swb catalog show wheel_advanced_5_sus   # size, nodes (names to use in wires), properties
   ```
4. **Create the project**: `swb init <name>` (or copy `examples/jeep` structure):
   `swb.toml` (`[sim] ground = 0` / `water = 0`), `src/<name>.swbl`, `mc/*.swmc`, `lua/*.lua`,
   `tests/*.toml`, `README.md` (controls, chip properties, what to check in game).
5. **Write the tests first** (see below), then the vehicle, then iterate:
   ```sh
   swb check src/<name>.swbl          # zero errors AND zero warnings
   swb build src/<name>.swbl -o out && swb inspect --pipes out/vehicles/<Name>.xml
   swb test                           # in the project dir; -v values, --trace time series
   ```
6. **Deliver on the server**: `swb test --remote` (pushes, builds, tests), then start a session
   (`swb run <Vehicle>` or the web UI's Run) and give the user the `?session=` link and the
   build download. Report what passed, what the simulator does not model, and what to check in
   game.

## Rules learned the hard way

- **Never explain away a warning.** Every overlap and "neither touch nor share a pipe network"
  warning on the first jeep was a real fault in game. `allow overlaps` is only for copying a
  game vehicle's known overlaps.
- **Microcontrollers are at most 6 x 6**; the game cuts larger chips and drops ports. Lua
  scripts are at most 4096 characters (the compiler enforces both) — keep long explanations in
  the README, not in the script.
- **Wheels** (`wheel_advanced_*`): place them with no orientation (axle along x, rolling along
  z; written without `r`), as `preset_tractor` does; right-hand wheels (+x) are mirrored with
  `c_t = 2`, and a mirrored wheel needs the opposite steering signal: a plain wheel turns
  left for +1, a mirrored one right (`steer_l = -steer`, `steer_r = steer`).
  They take power on their axle ends (local ±x): feed both wheels of an axle from a pipe T
  between them. Use `wheel_size`; leave suspension factors at their defaults.
- **Drivetrain**: power travels through touching transfer surfaces and pipes, never through
  wires. Gearbox ratio index table and direction convention: `docs/drivetrain.md`. Give a car a
  final drive; 1:1 top gear on a 0.58 m wheel is far too tall.
- **Modular engines** need air and fuel manifold throttles (fuel ≈ 0.5–1 × air), a starter on
  the drive belt, electricity for starters and gearboxes, and a clutch between flywheel and
  gearbox. Copy the whole engine cluster from `preset_engines`.
- **Controllers must be robust to the game**:
  - the starter stops by itself once the engine runs (hotkeys may latch);
  - idle by a governor (PI on engine RPS), not a fixed throttle; rev limiter with margin;
  - clutch: never closes in a step (the game's clutch stalls the engine if slammed); while
    pulling away a PID on engine speed holds a launch RPS (throttle held back), its P term
    letting go at once on a sag; lock once road speed (linear speed sensor) turns the gearbox at
    engine speed; open fast when braking or near a stall; PID gains as chip properties;
  - ramp the throttle up; integrate the idle governor only while the engine runs;
  - expose tunables as chip properties (`property number "Idle RPS" = 5`), read them with
    `property.getNumber` and a default.
- Coordinates: 1 voxel = 0.25 m, +y up, front is +z, and **+x is the driver's right**.
- **No rotation ≠ identity**: a part the game saves without `r` needs `rot default` in SWBL
  (the decompiler writes it); an explicit identity can turn it inside out (engine blocks) or make
  it vanish (wheels). Copy clusters from a fresh decompile so these marks come along.
- SWBL `for` loops iterate numbers/tuples, not part names: unroll wires to named parts.
- **Propellers and motors**: the simulator now uses the game's own propeller and motor rules
  (`openspec/specs/game-facts/spec.md`, "Aircraft propeller thrust", "Electric motors"). Pitch is
  `blade_pitch + collective`; `swbl` writes `blade_pitch = 0`, so the collective is the pitch. A
  motor at throttle 1 holds about 19.8 rps under any load (Medium motors in Cargo Steady): control thrust by the collective
  (about 17 kN · p² per propeller at 1:1), not by motor throttle. Motors on one battery share its
  supply. `examples/cargo_steady` is the working pattern, verified on the game engine.
- **Seats**: the game ramps seat axes (1% of the way per tick at the default sensitivity 0.1);
  set `e_axis_sensitivity` to `<axis_sensitivity x="1" y="1" z="1" w="1"/>` on a seat whose chip
  wants crisp inputs. `swbl` writes the hotkeys as push buttons (`hotkey_N = "1"`); set one to
  `"0"` for a toggle.
- **Check on the game engine**: `swb test . --engine game --site 15959,23.5,-3173` runs the same
  tests in the game's dedicated server (`docs/game-engine.md`). Run it before handing a vehicle
  over; a test that passes on the simulator and fails there is a simulator gap to report.
- **Hand-over**: keep the example's `STATUS.md` current (state, open problems, next steps,
  telemetry layout) so another agent can continue without the conversation.
- **Arms and heavy loads** (`examples/port_crane`): measure each joint's sign in the simulator
  (drive one joint at a time, watch a Mag-All's `.x/.y/.z`) before writing kinematics. Pivots on
  one axis facing each other need opposite targets. **Robotic Pivot (Power) and Robotic Hinge
  have no force of their own in game** (they take it from an RPS shaft): an arm built of them
  folded under its weight, and the cargo copter's propeller servos flopped (it flipped) and its
  leg hinges never moved. Before using any joint, check whether it has an RPS node; if it does
  and nothing turns that node, do not use it. Use electric Velocity Pivots with a PI position servo in the chip on each joint's
  Current Rotation, and level a wrist from the measured joint angles, not the computed ones. Light parts (1 kg blocks) carrying
  a heavy load make the joints soft: build spreaders and wrists of weight blocks. Soft
  suspension lets the whole vehicle lean under a load (`stiffness_factor = 1`).
- **Joint direction and speed (from the game)**: a positive Rotational Speed turns a turret
  ring or velocity pivot clockwise looking along its up axis, and Current Rotation counts the
  same way (the simulator now does this; the first crane had every arm axis mirrored). A
  turret ring's speed at input 1 is small (Large: 0.5 rad/s, ~0.08 turns/s): never limit its
  command below 1, and never let a slew set point run ahead of the ring (clamp the lead), or
  the operator has to press against the overshoot.
- **Electric drive torque**: a Large Electric Motor per axle through 3:1 spins the wheels of
  a ~10 t vehicle at the slightest throttle. One Medium motor through 9:1 (two 3:1 gearboxes)
  on one axle and a throttle ramp are plenty for 20 km/h; replace the motors' lost mass with
  ballast if the vehicle carries loads out to the side.
- **Multicopters** (`examples/cargo_copter`): stabilise in a chip (PID on the physics
  sensor), never with the gyro part. Fans lag (spin-up ~0.5–2 s, spin-down longer, slower at
  low thrust): a first copter tuned for the simulator's fans swung itself over in game.
  **Fly a logger chip in game first** (`swb telemetry`, `examples/cargo_copter/lua/logger.lua`)
  and fit the simulator to the log (fan lag, dead time, inertia: `[sim]` numbers in `swb.toml`
  override `swb_sim::Params`). Tuned against the default fans the copter climbed in game and
  then swung over: the real fans lag ~1 s and have ~0.2 s dead time, which a bare PD cannot
  stabilise at a useful stiffness; a lead filter on the roll/pitch/yaw commands (the mixer
  chip) can. Check the margin on paper too: a Padé model of the dead time and a pole search
  (plant gain 5-10, lag 0.8-1.2 s) showed the first gains at 0.55 s of delay margin when the
  log said 0.5 s of dead time; stiff gains look great in a simulator whose dead time is too
  small. Rate-limit every set point the outer loop hands to the attitude loop. The game's physics sensor drops out when the electrics run low (height 0, roll and
  pitch ±π, rates still right): never let a controller differentiate or trust raw angles; put a
  conditioning chip in front (`sim = { sensor_glitch_period = 30, sensor_glitch_len = 12 }` makes
  the simulator drop out too), start a generator by battery charge, and do not take off tilted.
  Prove it with tests that perturb `sim = { fan_tau_up = 1.0, fan_tau_down = 2.0 }`
  and gusty wind (`wind_speed = 12, wind_gust = 0.6`). Use the physics sensor's direct local-tilt
  channels 15/16 (turns) and compass 17, not a small-angle conversion of Euler channels 4–6: the
  game changes Euler branches near gimbal lock, and a linear conversion produced a false −6.25 rad
  roll at 85°. Rate channels 10 and 12 are **not body rates**: they turn with the heading (nose-up
  tilt rate = −(cos h·ch10 + sin h·ch12), h = compass × 2π; roll fits no single formula). Take
  tilt rates from the per-tick change of channels 15/16 instead, and test flying facing backwards
  (cargo copter test 28), or the damping flips sign at some headings. Compass
  heading is left-positive but yaw rate (ch11) is right-positive: convert their signs independently. Project body velocities onto the
  exact up axis for vertical speed. Scale roll and pitch commands by each axis' authority/inertia. Thrust ≈
  sqrt(throttle): mix thrust shares and square them.
- **Aircraft** (`examples/bizjet`, experimental): the simulator models wings and control
  surfaces as flat plates (`swb_sim::aero`: the game's `rudder_surface_area`, wings place as the
  game's aircraft place them: `up -x`, span along the part's y, chord z; control surfaces `facing
  +x up -z`, chord y, span z), a camber lift, and a jet engine as a spool state with thrust along
  each exhaust's local -y. All uncalibrated, so build a fly-by-wire chip (attitude hold with
  integrators, sensor-dropout protection) rather than relying on trim, expose every control
  surface's sign as a chip property, and fly a logger first. The jet engine module is copied from
  the game's own jet (`default_ai_aircraft/vehicle_45`), because its gas path and start logic are
  not documented; the compressor's start input and the chamber's throttle are what the chip
  drives. `swb.toml [sim]` takes `air_drag`, `linear_damping`, `jet_thrust_full`,
  `wing_camber`, `surface_area_unit` for the aircraft's numbers.
- `custom_name` only where `swb catalog show` lists it; otherwise test names are `<part id>_<n>`.

## Scenario tests

`tests/*.toml`, one scenario per file, steps run in order:

```toml
name = "Engine starts on hotkey 3 and settles at idle"
vehicle = "Jeep"                     # optional with one vehicle

[[step]]
press = ["driver.hotkey_3"]          # on for 0.25 s (press_time), then off
run = 4
expect = ["jeep_drivetrain.running == 1", "jeep_drivetrain.starter == 0"]

[[step]]
set = { "driver.axis_2" = 1 }        # stays set
run = 6
expect = ["engine_1.rps > 15", "engine_1.rps < 18.5"]   # end of step
always = ["vehicle.speed < 0.3", "abs(engine_1.torque) < 2000"]  # every tick
```

- Controls: `<seat>.axis_1..4` (1 = A/D, 2 = W/S), `<seat>.hotkey_1..6`, buttons/levers by
  name. Part names come from `custom_name` (lowercased, `_`), a chip's name (`"Jeep
  Drivetrain"` → `jeep_drivetrain`), else `<part id>_<n>`. Unknown names fail with the list of
  what exists — run once and read it.
- Signals: part outputs `part.node`; `engine_N.rps/torque/firing`; electric motors
  `<motor>.rps/torque`; `<wheel>.rps/load/force/side/contact`;
  `vehicle.x/y/z/speed/forward_speed/kmh/clearance/tilt` (tilt: degrees from level); a Mag-All's
  magnet face `<magall>.x/y/z` (game metres) besides its `connected`/`force` outputs.
  Echo internal script state on spare chip outputs (`running`, `engine_rps`) to test it.
- Uncertain model numbers: `sim = { wind_speed = 12, wind_gust = 0.6 }` (or any number field
  of `swb_sim::Params`) at the top of a test. A test runs at most an hour of game time.
- Loose objects (a container to pick up): `[[object]]` with `name`, `at` (centre, game metres),
  `size` (full extents, m) and `mass`; signals `<name>.x/y/z/speed/tilt`.
- Cover: start/idle, every gear or mode, braking/stopping, reverse, steering direction,
  limits (rev limit, altitude hold, no creep), smoothness (no jumps, no sag below idle), each
  hotkey, and the instruments. Set thresholds at ~70–80 % of
  what the simulator achieves, so tests catch regressions without being brittle.
- Debug with `swb test -f <name> --trace` or `cargo run --release -p swb-sim --example drive
  -- <vehicle.xml> <every> <sig,sig> <t:control=value> …` for tick-level traces.

## What the simulator does not prove

Engine, tyre and damping numbers are an uncalibrated model (`swb_sim::DriveParams`); old fixed
engines, jet engines, control surfaces, gyros, fluids and heat are not simulated. Say so in the
project README and list the in-game checks (gear direction, steering sign, tunable properties).
