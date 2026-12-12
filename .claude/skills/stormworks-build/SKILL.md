---
name: stormworks-build
description: Create or change a Stormworks vehicle or microcontroller with this suite — SWBL source, Lua, scenario tests, simulation and a game-ready build. Use when asked to build, design, fix or extend a vehicle, car, boat, aircraft, drivetrain, engine setup or microcontroller (chip) for Stormworks, or to write tests for one.
---

# Building Stormworks vehicles and microcontrollers

The deliverable is a **project that builds without warnings, passes scenario tests in the
simulator, and can be opened in the web UI** — not just XML. Never hand over a vehicle that has
not been driven in the simulator. Write every file (SWBL, Lua, TOML, README, comments) in English.

Language reference: [reference.md](reference.md). Worked example: `examples/jeep/` (modular
engine, 5-speed box, automatic clutch, 9 tests). Facts about pipes, wheels and gearboxes:
`docs/drivetrain.md`. Chip components: `docs/mc-components.md`.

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
- Signals: part outputs `part.node`; `engine_N.rps/torque/firing`;
  `<wheel>.rps/load/force/side/contact`; `vehicle.x/y/z/speed/forward_speed/kmh/clearance`.
  Echo internal script state on spare chip outputs (`running`, `engine_rps`) to test it.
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
