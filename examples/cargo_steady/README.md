# Cargo Steady

A diesel-electric cargo copter that lifts a shipping container on four Mag-Alls. It is the
cargo copter (`examples/cargo_copter`) rebuilt on the game's real propeller physics, and the
first vehicle in this suite checked on both engines: the simulator and the game's own engine
(`docs/game-engine.md`).

Requirements: `openspec/specs/vehicle-cargo-copter/spec.md`, "Cargo Steady". Game facts it rests
on: `openspec/specs/game-facts/spec.md` ("Aircraft propeller thrust", "Electric motors", "Seat
axes ramp", "Seat hotkey modes", "Height and vertical speed on the ground").

## Install

```sh
swb build src/cargo_copter.swbl -o out            # out/vehicles/Cargo_Steady.xml
swb test .                                        # 30 tests on the simulator
swb test . --engine game --site 15959,23.5,-3173  # the same in the game (Linux, Wine)
swb install cargo_steady                          # on the game PC, from the swb server
```

`examples/cargo_copter/tools/bench.py --variant Steady` generates an older Cargo Steady from
`examples/cargo_copter` and pushes it to the server's `cargo_steady` project: do not run it
against this project.

## Controls

| input | on the wheels | in flight |
| --- | --- | --- |
| up arrow | take off | climb (released: hold height) |
| down arrow | — | descend; held to the ground it lands and stops the propellers |
| W / S | drive forward / back | fly forward / back |
| A / D | steer | fly left / right |
| left / right arrows | — | turn |
| hotkey 1 | generator on/off | generator on/off |
| hotkey 2 | magnets on/off | magnets on/off |
| hotkey 3 | magnet arms up/down | magnet arms up/down |

The seat's axes react at once (`axis_sensitivity` 1; the game's default would ramp them 1% a
tick). The hotkeys are push buttons; the chips latch them.

## How it flies

- **Lift.** Each propeller sits behind a 1:1 gearbox on a Medium Electric Motor that runs at
  throttle 1 in flight, so the shaft holds about 19.8 rps whatever the load. Thrust is set by the
  collective (the blade pitch: `blade_pitch` 0), about 17 kN · pitch² per propeller.
- **Chips.** Sensor (physics sensor → attitude, rates, validity), Flight (pilot input → lift
  share, tilt targets, yaw command; landing), Mixer (tilt PID → per-propeller thrust share →
  collective `√share / (rps / Full rps)^1.5`, and the thrust-vectoring pivots), Gear (magnet
  arms), Generator (diesel generator and its clutch), Dashboard, Logger.
- **Moves.** Pitch and roll come from differential thrust; forward flight and turns from tilting
  the propellers on their Velocity Pivots ("Vector share", "Yaw vector").
- **Landing.** The flight chip remembers the height it stood at. Descending, it sinks no faster
  than 0.3 m/s per metre above that ground (at least "Touchdown speed" 0.7 m/s), and counts as
  landed within 0.6 m of it for 1 s, or, over other ground, when the lift has dropped and the
  vertical speed stays under 0.3 m/s for 2 s.

Main tunables: Mixer "Tilt P/D/I" 0.3/0.2/0.05, "Full rps" 19.8; Flight "Hover lift" 0.5, "Cargo
lift" 0.2, "Lift P/D/I" 0.05/0.01/0.01, "Yaw gain" 0.57. Stiffer lift gains (P 0.15 and up)
oscillate vertically on the simulator.

## Tests and results (2026-12-20)

| engine | result |
| --- | --- |
| simulator | 30 of 30 |
| game | passes 01 on ground, 03 takeoff and hover, 04 forward, 05 reverse, 06 strafe, 08 land, 09 magnets, 18 turn settles, 28 hover reversed, hover (40 s hands off) |

On the game engine:

- **07 yaw** fails: the game turns about 20% slower for the same command (0.124 turns
  for > 0.14). A yaw integral fixed it there but broke seven simulator tests; the gap is in the
  simulator's model (yaw inertia or vectoring force), not the controller.
- **02 generator** fails: the diesel holds 10.3 rps for > 10.5.
- **26 taxi** fails: the copter drifts 4.5 m sideways on its wheels.
- **25 gear** fails: no Mag-All position signal in the game.
- Tests with a container or with `sim` parameters run on the simulator only.

## What to check by hand in the game

Picking up, carrying and setting down a container (tests 10-12, 27), flight in wind, and the
generator keeping the battery charged on a long flight.
