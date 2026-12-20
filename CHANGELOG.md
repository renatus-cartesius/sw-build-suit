# Changelog

## 0.1.0 (first public release)

- Game engine: `swb test --engine game [--site x,y,z] [--port]` runs scenario tests in the game's
  dedicated server under Wine, ticked in lockstep (about 5.5× real time) by an agent DLL that
  replaces `steam_api64.dll` and a harness addon (`crates/swb-gamehost`, `docs/game-engine.md`).
- Simulator: Aircraft Propellers and electric motors follow the game's rules read from
  `server64.exe` (blade pitch + collective, thrust from the blades' share of the shaft speed,
  motors towards 20 rps scaled by `motor_supply`, gearbox alternation); new propeller signals
  `rps`, `net_rps`, `inflow`, `thrust`. Seat axes ramp by `axis_sensitivity` and hotkeys honour
  push/toggle mode, as in the game.
- SWBL: writes the editor's defaults (`blade_pitch = 0` on propellers and main rotors, push-button
  seat hotkeys); `allow game_defaults` turns this off, and the decompiler writes it where needed.
- `swb test --csv DIR`: every tick of the traced signals per test; traces are otherwise sampled
  every 0.1 s.
- `examples/cargo_steady`: the cargo copter on thrust by collective, passing its flight tests on
  both engines; `examples/cargo_copter` is superseded. The jeep's and port crane's Rust tests list
  their seat-ramp near misses as known gaps.

- Cargo copter: four Aircraft Propellers on electric motors (the diesel only charges the battery)
  with thrust vectoring on Robotic Pivots, folding wheel legs on Robotic Hinges (taxiing,
  settling astride a container), a new mixer (PID, collectives, servo targets) and gear chip;
  27 scenario tests.
- Simulator: propellers with a Collective input modelled by `prop_thrust_full`, `prop_tau`,
  `prop_delay` and a `<part>.pitch` signal; wheels on sub-bodies carry the whole vehicle's
  weight; physics sensor channels 15-17 (direct local tilts and compass) and the game's Euler
  angles and body rates.
- Server: builds stamp "SWB Revision"/"SWB Build" constants with the revision and build id
  before the build becomes visible.
- `openspec/`: the project's specification, including the facts verified in the game.

- SWBL, a language for vehicles and microcontrollers, with a compiler to the game's XML and a
  decompiler back (every vehicle the game ships round-trips).
- A simulator on Bullet physics: the game's logic and Lua API, wheels with suspension, modular
  engines, gearboxes, electric motors, joints, magnets, fans, and (new, uncalibrated) wings,
  control surfaces and jet engines; wind, sensor dropouts and an hour-of-game-time limit.
- `loft`: solids from cross-sections (fuselages, hulls) with hollow shells and cut-outs, and a
  web UI that frames the whole vehicle.
- Scenario tests in TOML (`swb test`), with per-test simulator parameters.
- A project server with history, builds, a 3D web UI, an HTTP/WebSocket API, a Docker image that
  also cross-builds and serves `swb.exe`, `swb install` into the game and `swb telemetry` for
  flight logs.
- Examples: Cargo Steady, port crane, jeep, Skylark (a trainer aircraft), Dockhand (a walking
  loader, experimental), bizjet (experimental) and the first cargo copter.
- A Claude Code skill with what the project learned about building vehicles for the game.
