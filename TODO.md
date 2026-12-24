# TODO: suite work requested by vehicle projects

Agents working on a vehicle project append here what the suite (compiler, simulator, game engine,
CLI, server, docs) should do for them; the main agent fixes it and moves the entry to "Done".
Append only, in English, one entry per problem:

```
## <date> · <project> · <one-line problem>
- Need: what you were trying to do.
- Seen: the command and the error or the wrong result (numbers, test name, CSV path).
- Workaround: what you did instead inside your project, or "none".
```

## Open

## 2026-12-20 · cargo_steady · game engine cannot spawn test objects
- Need: run the container tests (10, 11, 12, 27) with `--engine game`.
- Seen: "test objects are not supported on the game engine yet".
- Workaround: they run on the simulator only.

## 2026-12-20 · cargo_steady · `sim` parameters on the game engine
- Need: robustness tests (wind, slower motors, dead time) on the game engine.
- Seen: "`sim` parameters apply to the simulator only". Wind could be set through the game's
  weather; the others are simulator-only by nature.
- Workaround: simulator only.

## 2026-12-20 · cargo_steady · Mag-All position missing on the game engine
- Need: test 25 checks `mag_lf.y`.
- Seen: no such signal in the game.
- Workaround: none.

## 2026-12-20 · cargo_steady · game yaws about 20% slower than the simulator
- Need: test 07 to agree on both engines.
- Seen: same vectoring command, peak yaw rate 0.36 (game) vs 0.46 turns/s (simulator); heading
  0.124 vs > 0.14. Suspect yaw inertia or the vectoring force.
- Workaround: none; a yaw integral broke seven simulator tests.

## 2026-12-20 · jeep, port_crane · tests fail since the seat-axis ramp
- Need: retune the thresholds (or the seats' `axis_sensitivity`) on the game engine.
- Seen: jeep 07 and 12, crane 02, 02b, 04, 04b, 05, 06, 07, 08, 09, 11; listed as known gaps in
  `crates/swb-server/tests/{jeep,port_crane}_scenarios.rs`. Jeep 07 reaches x 3.7 m in the game,
  9.8 m in the simulator: wheels and drivetrain also differ.
- Workaround: known gaps.

## 2026-12-20 · cargo_steady · diesel generator speed and taxi differ in the game
- Seen: test 02 engine 10.3 rps (needs > 10.5), stops slowly (4.8 for < 4); test 26 drifts 4.5 m
  sideways on its wheels.
- Workaround: none.

## 2026-12-20 · all · serialize game-engine runs inside swb
- Need: parallel agents share one game server (Wine prefix, work folder, port 18800).
- Workaround: the skill wraps runs in `flock /tmp/swb-game-engine.lock` (`task test:game` does);
  `swb` should take the lock itself (or give each run its own prefix and ports).

## 2026-12-20 · all · CLI default server
- Need: `swb` built locally defaults to http://127.0.0.1:8770 while the server listens on the
  LAN address from `.env`; agents need `SWB_SERVER` set.
- Workaround: set `SWB_SERVER`, or use the Taskfile's tasks (they read `.env`).

## Done

## 2026-12-21 · Dockhand · game telemetry and loose cargo
- Need: read custom-named velocity pivots and compass directly in game tests, and spawn the standard container from carry.toml.
- Seen: game reports no signal for shoulder1.current_rotation and heading.compass_reading. Simulator resolves these paths. Game engine does not support scenario objects.
- Workaround: mirror measured shoulder positions and relative heading through Loader. Check loose cargo in the simulator only.

## 2026-12-21 · rescue_boat · boat propellers: written with no pitch, and pushed the wrong way in the simulator
- Need: a Small Propeller (`propeller`, no Collective input) that thrusts in both engines as in game.
- Seen: (1) `swbl` writes `blade_pitch="0"` on every propeller; a boat propeller has no collective,
  so in game it gives no thrust at all (the boat sat still at full throttle). The game's
  `starter_boat` leaves `blade_pitch` out (default 1). (2) With `blade_pitch = 1`, mounted
  `facing +y up -z` at the stern (as `starter_boat`) on a Medium Electric Motor at throttle +1,
  the game drives the boat forward (+z) at 17 m/s; the simulator pushes it backwards (thrust along
  the part's local +y) at -48 m/s and capsizes it. (3) The simulator clamps negative shaft speed
  to no thrust, so reverse is not simulated.
- Workaround: `rescue_boat` sets `blade_pitch = 1` on its propellers; its forward-motion tests fail
  on the simulator until thrust direction is fixed (STATUS.md).

## 2026-12-21 · rescue_boat · cause of the boat propeller entry above: force_dir and default pitch ignored
- Need: the simulator to honour a force emitter's `force_dir` and the compiler to keep
  `force_emitter_default_pitch` on parts without a Collective input.
- Seen: `definitions/propeller.xml` has `force_dir y="-1"` and `force_emitter_default_pitch="1"`
  (the aircraft propeller has `y="1"`). `swb_sim::vehicle` reads `force_dir` and drops it (`let _ = d`),
  pushing every fan/propeller along local +y; `swbl` writes `blade_pitch="0"`.
- Workaround: none for direction; rescue_boat's motion tests are checked on the game engine.

## 2026-12-21 · rescue_boat · simulator buoyancy: solid parts float far too well, enclosed air not modelled
- Need: boat drafts and stability that match the game.
- Seen: see KNOWLEDGE.md (same date): in game a solid part lifts ~1.5 kg, the simulator gives
  15.6 kg per voxel; game boats float on sealed hollow hulls, which the simulator does not model
  (only part voxels are buoyant).
- Workaround: rescue_boat uses a hollow sealed hull and is judged on the game engine.

## 2026-12-21 · rescue_boat · simulator Compass Sensor a quarter turn off the game
- Need: `compass_sensor` reading as in game (KNOWLEDGE.md, same date: -0.25 facing north).
- Seen: the simulator gives 0 facing north (`Sensor::Compass` uses the part's local z).
- Workaround: rescue_boat's navigator has a "Compass offset" property (0.25, the game's value);
  its simulator-only test 05 fails until the simulator matches the game.

## 2026-12-21 · rescue_boat · simulator: no Small Engine, so a boat on Small Engines can only be tested in game
- Need: run rescue_boat tests 02-04 and 10-15 (start, idle, clutch, speed, autopilot, turns) on
  the simulator. The boat uses two Small Engines (`engine`, the old fixed engine), as the game's
  starter boat does.
- Seen: the engines never fire on the simulator (`engine_l.engine_rps` 0), so every driving test
  fails there. docs/manual.md says old fixed engines are not simulated; this is a request to add
  them (throttle, starter, fuel/air/exhaust, temperature and coolant, RPS output), because the
  Small Engine is the natural engine for small boats.
- Workaround: all driving tests are for the game engine; the simulator runs 01 and 16.

## 2026-12-21 · rescue_boat · scenario expect has no OR, so either-side route checks are loose
- Need: assert that a planned first waypoint goes around either the west or east side of an
  island (e.g. `wp_x < 15450 || wp_x > 16250`) without choosing a side.
- Seen: `crates/swb-sim/src/scenario.rs` parses only `signal op value` with `> < >= <= == !=`;
  test 17 falls back to `planner.wp_y < -2900` and `planner.route_n > 1`, which allow a route
  around either side but cannot assert the lateral offset directly.
- Workaround: assert the waypoint is south/north of the island buffer and that the route has
  more than one waypoint; arrival with no grounding proves the boat went around.

## 2026-12-21 · rescue_boat · game scenario trigger control
- Need: operate the captain seat trigger from a game test.
- Seen: captain.trigger wires to a microcontroller and builds, but the game test runner
  reports no such control. The listed seat controls are axes 1–4 and hotkeys 1–6.
- Workaround: use a second tap of hotkey 2 to confirm the displayed route.

## 2026-12-21 · delegated rescue_boat · BUG-001: pack_planner.py indent-based end detection
- File: tools/pack_planner.py line 103
- Need: laser block removal in --map mode must use exact indent matching, not startswith().
  Inner 'end' at deeper indent is consumed first; outer 'end' leaks through.
- Workaround: test_chart.py uses exact indent length comparison instead.

## 2026-12-21 · delegated rescue_boat · BUG-002: build_map_lua double-floors cell coordinates
- File: tools/pack_planner.py line 48
- Need: chart .map stores cellX, cellY already floored to 100m. x//100 and y//100
  floor AGAIN. Fix to x * B + y (no //100).
- Severity: charted mode is unusable (all 55 cells collapse to 1 key 65535).

## 2026-12-21 · delegated rescue_boat · BUG-003: plan() simplification discards valid routes
- File: tools/planner.lua line 84 (examples/rescue_boat/tools/)
- Need: return n==0 and r or {} discards 6 good waypoints when #r<6 cap exits with n>0.
- Fix: return #r > 0 and r or {} or track goal proximity.
- Severity: any route requiring >1 simplification step is rejected.

## 2026-12-21 · rescue_boat · BUG-001 to BUG-003 above are obsolete
- The laser planner and `tools/pack_planner.py` they concern are replaced by the chart planner
  (`examples/rescue_boat/tools/build_chart.py`, `tools/chart_planner.lua`).

## 2026-12-21 · rescue_boat · `swb test --site` with a negative x
- Need: `swb test --engine game --site -17500,1,-7000` fails with "unexpected argument '-1'".
- Workaround: `--site=-17500,1,-7000`.
- Fix idea: `allow_hyphen_values` on `--site`.

## 2026-12-21 · rescue_boat · game tests on another seed
- Need: run game scenario tests on seed 5103 (the user's world). `swb test --engine game` starts
  its server on the suite's own config and has no seed option.
- Workaround: `examples/rescue_boat/tools/game5103.py` starts an isolated server with
  `seed="5103"` on its own prefix and port 18821, then runs `swb test --port 18821`.
- Fix idea: `--seed` (and keep a prefix per seed) in swb-gamehost.

## 2026-12-21 · rescue_boat · water charts from map geometry
- Need: autopilots need the coast. `examples/rescue_boat/tools/build_chart.py` reads tile
  `*_map_geometry.bin` into a 100 m water grid for one area; the tile list must be read from a
  running server for the seed (KNOWLEDGE.md 2026-12-21).
- Fix idea: a suite command that makes a chart for a seed and a GPS box, and a catalog of tiles.

## 2026-12-21 · rescue_boat · game tests lose the vehicle past about 2 km
- Need: game scenario tests that travel further than about 2 km from the site.
- Seen: `swb test --engine game` focuses the world on the site once (engine.rs). In test 17 the
  boat ran at 14 m/s round island_14 and froze 2105 m from the site: position constant, speed 0,
  throttle 0.99; the game stopped simulating it.
- Workaround: keep game tests within about 1.7 km of the site.
- Fix idea: re-focus on the vehicle's position every few seconds while a test runs.

## 2026-12-21 · rescue_boat · `swb check` does not see parts the game drops
- Need: a warning for parts that touch no block (the game drops them at spawn; KNOWLEDGE.md
  2026-12-21 "loose parts are dropped").
