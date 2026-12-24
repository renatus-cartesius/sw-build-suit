---
name: stormworks-build
description: Create, change or test a Stormworks vehicle or microcontroller project with this suite — SWBL source, Lua chips, scenario tests on the simulator and on the game's own engine, and a build on the swb server. Use when asked to build, design, fix, tune or extend a vehicle, car, boat, aircraft, copter, drivetrain, engine setup or microcontroller (chip) for Stormworks, to work on an existing vehicle project under examples/, or to write tests for one. Several agents may work on different projects at once.
---

# Building Stormworks vehicles and microcontrollers

The deliverable is a **project that builds without warnings, passes its scenario tests on the
simulator and on the game engine (or names each gap), and is kept current on the local swb
server while you work** — not just XML.
Never hand over a vehicle that has not been driven in a test. Write every file (SWBL, Lua, TOML,
README, comments, TODO and KNOWLEDGE entries) in English, whatever language the chat is in.

## The three rules

Several agents work on vehicle projects at once, each on its own project, while a main agent
maintains the suite (`crates/`, `docs/`, `openspec/`, this skill).

1. **Stay inside your project folder** (`examples/<project>/`). Create and change files only
   there. Do not edit the suite (`crates/`, `tools/`, `docs/`, `openspec/`, `catalog/`, this
   skill, `Cargo.*`), other projects, or shared config; do not run `cargo` (it rebuilds the
   `swb` binary other agents are using) or `docker`. Scratch files go in your own temp folder or
   `examples/<project>/out/` (ignored by git). Read anything you like.
2. **Suite problems go to `TODO.md`** (repository root). When the suite gets in your way — a
   compiler error you believe is wrong, a part or signal the simulator lacks, a test feature you
   need, a game-engine limit, a simulator result that contradicts the game — do not patch the
   suite and do not hack around it silently. Append an entry (format below), work around it
   inside your project if you can, say so in your project's STATUS.md, and carry on.
3. **What you learn goes to `KNOWLEDGE.md`** (repository root): facts about the game or its
   parts, measurements, results of experiments, things that did not work and why, pitfalls in
   the process. The main agent checks them and moves verified facts into
   `openspec/specs/game-facts/spec.md` and this skill.

Both files are shared: **append only**, with one shell command, so parallel agents never
overwrite each other's entries. Never rewrite or reorder them; the main agent curates them.

```sh
cat >> TODO.md <<'EOF'

## 2026-12-20 · cargo_steady · game engine cannot spawn test objects
- Need: run tests 10-12 and 27 (a container) with `--engine game`.
- Seen: "test objects are not supported on the game engine yet".
- Workaround: those tests run on the simulator only (STATUS.md says so).
EOF

cat >> KNOWLEDGE.md <<'EOF'

## 2026-12-20 · cargo_steady · vertical speed is noisy on the ground in the game
- Fact: standing on its wheels the copter's vertical speed wanders about ±0.5 m/s.
- Source: test 08 on the game engine (`--csv`), compared with the simulator's ±0.05.
- Confidence: verified in game (game engine).
- Use: detect a landing by height above the takeoff point, not by vertical speed.
EOF
```

Confidence is one of: *verified in game* (game engine run, flight log or in-game trial),
*simulator only*, or *hypothesis*.

## Keep the project on the local server

**Mandatory for every new or modified vehicle project.** The user installs from the local
swb server and follows revision history there. A local build alone is incomplete.

1. Before any server operation, run `task projects` from the repository root. Prefer the
   Taskfile for all server commands. For direct `swb` commands anywhere in this skill, run
   this setup from the repository root in each new shell, matching the Taskfile.

   ```sh
   if [ -z "$SWB_SERVER" ] && [ -f .env ]; then
       set -a
       . ./.env
       set +a
   fi
   export SWB_SERVER="${SWB_SERVER:-http://${SWB_BIND:-127.0.0.1}:${SWB_PORT:-8770}}"
   target/release/swb project list
   ```

2. Push immediately after creating the compiling scaffold, after every passing step,
   and after any remaining changes including documentation before handoff. Run
   `task push P=<project> M="<what changed>"`. The first push creates the server project
   and local `.swb/` state. Never push a broken build. Document known test failures in
   `STATUS.md`.
3. At milestones and before handoff, run `task test:remote P=<project>` to build and test
   the uploaded project. Run `task projects` again and verify the exact project name and
   revision match the final upload. Report the project name, revision, build ID and test
   results to the user.
4. If a command fails, check the resolved endpoint against the repository configuration
   and retry. A refused connection to the CLI default alone does not establish a server
   outage. If the upload or verification remains blocked, report the attempted endpoint,
   error and outstanding work. Do not mark the project complete.

## Project layout

Every project is a folder under `examples/` with its own name, which is also its project name on
the server (`swb.toml` `name`):

```
examples/<project>/
  swb.toml        name, [sim] ground/water and calibrated simulator numbers
  src/*.swbl      the vehicle(s)
  mc/*.swmc       microcontrollers;  lua/*.lua  their scripts (4096 characters each at most)
  tests/*.toml    scenario tests, one per file
  README.md       what it is, controls, design, chip properties, results on both engines,
                  what to check by hand in the game
  STATUS.md       where the work stands: done, open, known gaps (with TODO.md references), next
                  steps; written so another agent can continue without the conversation
  out/            build output and CSVs (ignored by git)
```

Tools: `swb` is `target/release/swb` (built by the main agent). Run every command from the
project folder. The repository's Taskfile wraps the common ones and sets `SWB_SERVER` from
`.env`; from the repository root: `task test:project P=<project> [F=<test>]`,
`task test:game P=<project> [F=<test>]` (takes the game-engine lock for you),
`task test:compare P=<project> F=<test>` (both engines, per-tick CSVs in `out/sim` and
`out/game`), `task push P=<project>`, `task new P=<project>`. Leave the `server:*`, `build*`,
`game:stop` and `test` tasks to the main agent. Reference material: [reference.md](reference.md) (SWBL), `docs/manual.md`
(commands), `docs/game-engine.md` (the game engine), `docs/drivetrain.md` (pipes, wheels,
gearboxes), `docs/mc-components.md` (chip components), `openspec/specs/game-facts/spec.md`
(verified game facts: read it before you design), and `KNOWLEDGE.md` (recent findings, not yet
curated). Worked examples:
- `examples/jeep/`: modular engine, 5-speed box, automatic clutch.
- `examples/port_crane/`: electric drive, robotic arm, Mag-All spreader, a moved container.
- `examples/cargo_steady/`: diesel-electric copter on collective propellers, own stabilisation,
  landing; checked on both engines.
- `examples/bizjet/`: experimental jet with a fly-by-wire chip.
- `examples/cargo_copter/`: superseded history of the copter.

## Developing a new vehicle

1. **Goal in testable terms**: what must work (starts, top speed, climbs, floats, hovers, lands,
   carries…) and the controls (seat axes, hotkeys, buttons). Ask the user if unclear.
2. **Check the name is free**: no `examples/<project>/` and no server project of that name
   (`swb project list`). Then `task new P=<project>` (or `swb init examples/<project>` and add
   `tests/`, `mc/`, `README.md`, `STATUS.md`), and push it to the server at once.
3. **Find a reference in the game's own files** before designing anything mechanical. Use the
   current presets (`game-data/Stormworks/rom/data/preset_vehicles_advanced/`: `preset_engines`,
   `preset_tractor`, …), not mission vehicles (many predate modular engines):
   ```sh
   swb decompile ../../game-data/.../preset_engines.xml -o out/ref/engines.swbl
   swb inspect --pipes ../../game-data/.../preset_tractor.xml
   ```
   Copy engine/drivetrain clusters part for part with one fixed offset, and rename the parts you
   wire.
4. **Pick parts** with the catalog; avoid parts marked deprecated:
   ```sh
   swb catalog search gearbox        # "(deprecated)" = not in the game's editor
   swb catalog show wheel_advanced_5_sus   # size, nodes (names to use in wires), properties
   ```
5. **Write the tests first** ("Developing through tests"), then the vehicle and its chips, one
   behaviour at a time.
6. **Iterate on the simulator** (fast, parallel, safe to run any time):
   ```sh
   swb check src/<name>.swbl                 # zero errors AND zero warnings
   swb build src/<name>.swbl -o out
   swb test .                                # -f <name> one test, -v values, --trace series
   swb test . -f <name> --csv out/sim        # every tick of the traced signals
   ```
7. **Check on the game engine** (slow, one run at a time on this machine; see below):
   ```sh
   flock /tmp/swb-game-engine.lock swb test . --engine game --site 15959,23.5,-3173 --csv out/game
   ```
   Compare `out/sim/<test>.csv` with `out/game/<test>.csv` where they disagree. A difference you
   can explain goes to KNOWLEDGE.md; one that needs a simulator fix goes to TODO.md.
8. **Push after every green step** ("Keep the project on the local server"), and at milestones
   check the server's build: `swb test --remote .`. The user installs it in the game with
   `swb install <project>` on the game PC. A folder with a `playlist.xml` is published as an
   addon under `missions/<folder>/` and installed with the vehicle (docs/manual.md, "Addons").
9. **Hand over**: README and STATUS.md current; report what passed on each engine, the known
   gaps (with their TODO.md entries), and what to check by hand in the game.

## Working on an existing project

1. Read its README.md and STATUS.md, then the relevant TODO.md and KNOWLEDGE.md entries.
2. **Baseline first**: run `swb test .` (and the game engine if the change is about game
   behaviour) before you change anything, and note what already fails. Your change must not make
   a passing test fail; if a threshold was wrong, say why in the test file and in STATUS.md.
3. Sync with the server: `swb pull .` if someone may have changed it there. A folder without
   `.swb/` whose project already exists on the server cannot push (every file conflicts): ask the
   main agent, or replace the server copy with
   `tar czf out/p.tgz swb.toml src mc lua tests && swb project import <project> out/p.tgz --replace`
   only when the folder is the source of truth.
4. Change in small steps; after each step that passes, push (`swb push . -m "…"`). Test on
   both engines, update STATUS.md and README.md, and report the revision and build.
5. Never regenerate a project from another one's tools (for example
   `examples/cargo_copter/tools/bench.py` overwrites the server's `cargo_steady`).

## The game engine is shared

`swb test --engine game` starts the game's dedicated server under Wine in `out/gamehost/` of the
repository, with the agent on port 18800. There is one per machine: two runs at once share its
Wine prefix and work folder, and a second run attaches to the first one's server. Always wrap
game-engine runs in `flock /tmp/swb-game-engine.lock …` (it waits for the other run), keep them
short (`-f` the tests you need), and never kill a `server64.exe` you did not start. A run takes
about 1/5.5 of the simulated time plus ~30 s start-up.

Game-engine limits today: tests with `[[object]]`s or `sim = {…}` parameters fail there by
design (they run on the simulator only); some simulator-only signals (a Mag-All's position) do
not exist. Do not count these as vehicle failures; list them as known gaps.

## Developing through tests

Tests are how a vehicle is designed here, not a check at the end. Every behaviour the user asks
for becomes a test before the parts and chips that make it happen; every bug becomes a test that
fails before it is fixed. A vehicle is as good as its tests: a behaviour no test checks is not
known to work.

**The loop**
1. Write the test for the next behaviour. Run it and watch it **fail for the reason you expect**
   (the wrong value, not a typo in a signal name).
2. Make the smallest change in the vehicle or a chip that should make it pass. Run only that
   test: `swb test . -f <test>`.
3. When it passes, run the whole suite on the simulator. Nothing that passed may fail now.
   Then push to the local server (`swb push . -m "<the behaviour>"`).
4. At milestones (a new mode works, before a hand-over) run the affected tests on the game
   engine. Where the engines disagree, compare CSVs before you change anything.

**Targeted tests**
- **One behaviour per test**, named as a claim a pilot would check: "Down arrow lands it; once
  down the propellers stop", not "landing test". The file name orders the suite
  (`01_on_ground`, `02_…`); keep the basic ones first.
- **Assert the outcome, plus the one or two invariants that prove it happened the right way**:
  `expect` for the end state of a step, `always` for what must hold throughout (no tilt over 5°,
  no sink faster than 4.2 m/s, no creep). Prefer physical signals (`vehicle.*`, a part's output)
  to a chip's own claim about itself; use echoed chip state (`flight.landed`) to pin the mode.
- **Short**: set up the situation in the fewest steps and seconds that reach it, and give each
  step just the run time its behaviour needs plus a margin. A suite that runs in seconds gets run
  after every change; the game engine runs at 5.5× real time, so a 60 s test costs 11 s there.
- **Thresholds with a reason**: about 70-80 % of what the vehicle achieves, or the user's
  requirement, whichever is stricter; never moved to make a failing test pass without writing
  down why (a comment in the test, a line in STATUS.md). A threshold that the game engine proves
  wrong is changed to the game's value, with the evidence.
- **Deterministic**: no dependence on another test's state; each test spawns fresh. The simulator's gusts and
  sensor glitches are fixed functions of time; keep them in their own robustness tests.
- **Engine-aware**: put tests that need `[[object]]`s or `sim = {…}` in their own files, so
  the rest of the suite runs on the game engine; say in the test's `description` which engine a
  test is for if not both.
- **Cover** start and idle, every mode and gear, each control and hotkey and its direction,
  stopping and braking, limits (rev limit, height hold, no creep), smoothness (no jumps, no sag
  below idle), recovery (sensor dropouts, low battery), robustness (wind, slower actuators, dead
  time: `sim` parameters) and the instruments.

**Debugging a failure**
- `swb test . -f <test> -v` prints every checked value; `--trace` the named signals every 0.5 s;
  `--csv out/sim` every tick, one CSV per test. To trace a signal, add it to an `always`
  condition that cannot fail (`"mixer.pitch > -100"`) while you debug, and remove it after.
- Expose what a chip computes on spare outputs (lift share, targets, mode) so tests and traces
  can see inside it; that costs nothing in game.
- Same test on both engines with `--csv` gives two CSVs with the same columns: the first tick
  where they part is where the simulator is wrong (TODO.md) or the vehicle relies on something
  the game does differently (fix the vehicle).
- Sweeping a tunable: copy the property into a small script that edits the `.swmc` default, runs
  `swb test . -f <test> --csv out/sweep`, and prints one line per value (keep it in `out/`).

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
- **The game engine decides**: a test that passes on the simulator and fails on the game
  engine is a simulator gap: tune the vehicle for the game, and report the gap in TODO.md.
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
- **Multicopters** (`examples/cargo_steady`; history in `examples/cargo_copter`): stabilise in a chip (PID on the physics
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

- Seat axes ramp in the game (1% a tick at the default sensitivity) and in the simulator; a test
  holding an axis for a short step measures the ramp, not the vehicle, unless the seat sets
  `axis_sensitivity` 1. `press` on a hotkey is a 0.25 s push; hotkeys are push buttons unless
  the seat sets `hotkey_N = "0"`.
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
- What to cover, how to set thresholds and how to debug: "Developing through tests" above.

## What the simulator does not prove

Engine, tyre and damping numbers are an uncalibrated model (`swb_sim::DriveParams`); old fixed
engines, jet engines, control surfaces, gyros, fluids and heat are not simulated. Say so in the
project README and list the in-game checks (gear direction, steering sign, tunable properties).
