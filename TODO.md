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
