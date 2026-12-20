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
- **One command into the game.** `swb install my-vehicle` builds on a server and drops the
  vehicle and its microcontrollers into the game's saved vehicles, ready at the workbench.

It was made to be driven by people and by AI assistants alike: the repository ships a
[Claude Code skill](.claude/skills/stormworks-build/SKILL.md) with the lessons this project
learned the hard way (what the game does that the simulator does not).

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
$ swb test examples/port_crane
ok   Stands still with the brakes on and holds the arm in its build pose  (tests/01_stands_still.toml, 16.0 s simulated)
ok   Full W from a standstill pulls away without wheelspin (the throttle ramps up)  (tests/02b_no_wheelspin.toml, 7.0 s simulated)
...
14 passed, 0 failed
```

## Examples

Each example is a complete project (vehicle, microcontrollers, Lua, tests, README with what to
check in game). The first three have been driven in the game and corrected from what happened
there; the lessons are in their READMEs.

| example | what it shows |
| --- | --- |
| [`examples/jeep`](examples/jeep) | a four-wheel-drive car with the game's modular diesel engine, a five-speed gearbox, an automatic clutch controller and an instrument display; 12 tests |
| [`examples/port_crane`](examples/port_crane) | an all-electric wheeled crane whose robotic arm, with inverse kinematics, moves the game's shipping container with magnets; 14 tests including a full pick-and-place |
| [`examples/cargo_copter`](examples/cargo_copter) | a diesel-electric eight-fan heavy-lift multicopter that carries a container, stabilised by its own PID chips (no gyro), robust to wind, slow fans and sensor dropouts, tuned from a real flight log; 21 tests (superseded by Cargo Steady) |
| [`examples/cargo_steady`](examples/cargo_steady) | the cargo copter on the game's real propeller physics (thrust by collective), checked on the simulator and on the game's own engine; 30 tests |
| [`examples/bizjet`](examples/bizjet) | **experimental**: an eight-seat jet with a fly-by-wire flight computer; the simulator's aerodynamics for it are new and uncalibrated; 9 tests |
| [`examples/quad.swbl`](examples/quad.swbl), [`pivot_arm.swbl`](examples/pivot_arm.swbl) | small starters |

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
