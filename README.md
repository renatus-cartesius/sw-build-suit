# sw-build-suit

**Write [Stormworks: Build and Rescue](https://stormworks.com) vehicles as code, and test them
before you ever load the game.**

A vehicle in the game is a few thousand voxels, a web of links and a handful of Lua
microcontrollers. Building one by hand means hours in the editor, and finding out whether it
drives, hovers or floats means a trip into the game for every change. This suite moves that work
to a text file, a compiler and a physics simulator:

- **A language for vehicles.** SWBL describes parts, wires and microcontrollers with loops,
  imports and named parts, and compiles to the game's own XML. Every vehicle the game ships
  decompiles to SWBL and compiles back unchanged. The compiler catches overlapping parts,
  mis-typed wires, unconnected pipes and shafts, and oversized chips with the source line, long
  before the game would show you a mystery.
- **A simulator on the engine the game uses.** Bullet physics, the game's logic gates, the real
  microcontroller Lua API, wheels with suspension, engines, joints, magnets, fans, wings and jets.
  Run it headless, or watch it in a 3D web UI.
- **Scenario tests for vehicles.** "Hotkey 3 starts the engine and it idles near 5 rps." "Full
  throttle reaches 25 km/h without wheelspin." "It picks up a container, swings it over the
  rear and sets it down." Tests are TOML, run in parallel in seconds, and catch regressions the
  way unit tests do.
- **Tests on the game's own engine.** `swb test --engine game` runs the same scenarios in the
  game's dedicated server under Wine, ticked in lockstep, so the simulator's guesses can be
  checked against the real thing ([docs/game-engine.md](docs/game-engine.md); Linux only).
- **One command into the game.** `swb install my-vehicle` builds on a server and drops the
  vehicle and its microcontrollers into the game's saved vehicles, ready at the workbench.

It was made to be driven by people and by AI assistants alike: the repository ships a
[Claude Code skill](.claude/skills/stormworks-build/SKILL.md) with the lessons this project
learned the hard way (what the game does that the simulator does not).

![The web UI: Cargo Steady carrying a container with its test report, Port Crane swinging a container over its deck, Skylark's control surfaces plotted live](docs/images/webui-collage.png)

*The 3D web UI on the simulator: a vehicle per session, its buttons and levers, live signals with
plots, and the project's test report.*

## A taste

```swbl
vehicle "quad" {
    fill block from (-11, 0, 0) to (11, 0, 0)
    bat   = battery_large at (0, 3, 0)
    brain = microcontroller brain_chip at (-2, 1, -7)

    for (i, dir) in [(1, +x), (2, +z), (3, -x), (4, -z)] {
        fan[i]   = fan_large    at dir * 18 + (0, 1, 0) facing -dir
        motor[i] = motor_medium at dir * 13 + (0, 1, 0) up -dir facing +y
        wire motor[i].rps -> fan[i].rps          // power connects by touching: checked
        wire bat.electric -> motor[i].electric
    }
    for i in 1..4 { wire brain.m[i] -> motor[i].throttle }
}
```

```toml
# tests/02_drive.toml
name = "Full W from a standstill pulls away without wheelspin"

[[step]]
set = { "operator.axis_2" = 1 }
run = 6
expect = ["vehicle.kmh > 15", "abs(wheel_advanced_9_sus_3.rps) < 0.8"]
always = ["vehicle.tilt < 5"]
```

```console
$ swb test examples/cargo_steady
ok   At spawn: on its wheels, propellers off, generator off  (tests/01_on_ground.toml, 7.0 s simulated)
ok   Hotkey 1 starts the diesel generator; it holds its speed; hotkey 1 stops it  (tests/02_generator.toml, 28.0 s simulated)
ok   Up arrow takes off; released, it holds its height, level and in place  (tests/03_takeoff_hover.toml, 16.0 s simulated)
...
30 passed, 0 failed
```

## Examples

Each example is a complete project (vehicle, microcontrollers, Lua, tests, README with what to
check in the game). All but the bizjet have been flown, driven or walked in the game and
corrected from what happened there; the lessons are in their READMEs.

| example | what it shows |
| --- | --- |
| [`examples/cargo_steady`](examples/cargo_steady) | a diesel-electric cargo copter that lifts a shipping container on four magnets: four Aircraft Propellers on electric motors, thrust vectoring, its own PID chips (no gyro), robust to wind, slow motors and sensor dropouts; checked on the simulator and on the game's own engine; 30 tests |
| [`examples/port_crane`](examples/port_crane) | an all-electric wheeled crane whose robotic arm, with inverse kinematics, moves the game's shipping container with magnets; 14 tests including a full pick-and-place |
| [`examples/jeep`](examples/jeep) | a four-wheel-drive car with the game's modular diesel engine, a five-speed gearbox, an automatic clutch controller and an instrument display; 12 tests |
| [`examples/skylark`](examples/skylark) | a single-seat trainer aircraft with a diesel on one propeller, a three-page cockpit display with a runway map, and refuelling from a station; its flight tests run on the game's engine |
| [`examples/dockhand`](examples/dockhand) | **experimental**: a walking biped power loader with magnet grippers; walks in the game, carrying a container is still being tuned |
| [`examples/bizjet`](examples/bizjet) | **experimental**: an eight-seat jet with a fly-by-wire flight computer; the simulator's aerodynamics for it are new and uncalibrated; 9 tests |
| [`examples/cargo_copter`](examples/cargo_copter) | the first cargo copter, tuned from real flight logs; superseded by Cargo Steady and kept for its history |
| [`examples/quad.swbl`](examples/quad.swbl), [`pivot_arm.swbl`](examples/pivot_arm.swbl) | small starters |

**Known gaps.** The simulator now ramps seat axes the way the game does, and some older tests
miss their thresholds since: the jeep passes 10 of 12, the port crane 4 of 14, the original cargo
copter 4 of 28. They are listed as known gaps in `crates/swb-server/tests/` and in
[TODO.md](TODO.md); Cargo Steady and the bizjet pass all of theirs.

## Quick start

You need Rust (1.85+) and a C++ compiler (Bullet is built from source), and your own copy of the
game: the suite never reads it at runtime, but its part catalog is generated once from your game
files, which are not redistributed here.

```sh
cargo build --release                                   # target/release/swb
swb catalog import "<Stormworks install dir>"           # 759 parts and the game's constants
swb catalog learn "<Stormworks install dir>/rom/data" vehicles   # editor properties

swb test examples/jeep                    # run a project's scenario tests
swb test examples/cargo_steady --engine game --site 15959,23.5,-3173   # the same tests in the game itself (docs/game-engine.md)
swb build examples/quad.swbl -o out       # SWBL -> game XML (out/vehicles, out/microprocessors)
swb serve                                 # the simulator and project server, http://127.0.0.1:8770/
```

Day-to-day infrastructure (building, the Docker server, tests on both engines, project sync) is
in the [Taskfile](Taskfile.yml): run `task` to list it (docs/manual.md, "Docker").

To put a vehicle into the game, run the server (`docker compose up -d --build`, or `swb serve`),
point the CLI at it, and on the PC that runs the game:

```powershell
.\swb.exe install port_crane    # -> %APPDATA%\Stormworks\data\vehicles and \microprocessors
```

The server image cross-builds `swb.exe` for Windows and offers it for download, so the game PC
needs nothing else. The full manual (every command, SWBL, the simulator, tests, the API, Docker)
is in [docs/manual.md](docs/manual.md); an index of the other documents is in
[docs/README.md](docs/README.md).

## How far to trust it

The simulator is a **model**, not the game. Logic, Lua and the microcontroller runtime follow the
game's files closely; physics uses the game's constants on the same engine, but the numbers for
tyres, fans, engines, wings and jets are fitted, not known. In practice that means:

- it is good at the things that fail *structurally*: a wire to the wrong node, a gearbox that is
  not connected, an arm that sags under its own weight, a controller that oscillates, a vehicle
  that tips over, a signal sign that is the wrong way round;
- it is not an oracle for exact speeds, ranges, fuel use or engine power. Each example's README
  lists what the simulator does not prove and what to check in the game, and the suite includes
  telemetry tools (`swb telemetry`) to fit its numbers to real flights;
- the aircraft support is the newest and least proven part.

## Not affiliated

This is an independent project. It is not made by, endorsed by or associated with Geometa or
Stormworks: Build and Rescue. "Stormworks" is the property of its owner. The repository contains
no game files, art or the part catalog; you generate the catalog from your own installation. The
example vehicles are original builds except where a README says a cluster (the modular engine,
the jet engine module) is copied part for part from the game's own presets, which is the way the
game's editor itself shares them.

## Contributing and license

Bug reports, ideas, calibration data from your own flights and new examples are welcome:
[CONTRIBUTING.md](CONTRIBUTING.md). Security notes (the server has no login; run it on a trusted
network): [SECURITY.md](SECURITY.md). The code is MIT licensed ([LICENSE](LICENSE)); vendored and
third-party components are listed in [THIRD_PARTY.md](THIRD_PARTY.md).
