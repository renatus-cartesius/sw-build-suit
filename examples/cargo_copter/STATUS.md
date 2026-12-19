# Cargo copter: status and hand-over

Where the work stands, what is known and what is not, and how to continue. Read this first, then
`README.md` (design, controls, properties, flight-log history) and
`openspec/specs/vehicle-cargo-copter/spec.md` (requirements). General game and simulator facts
live in `openspec/specs/game-facts/spec.md` and `openspec/specs/simulator/spec.md`.

## Current build (commit c51bcb1 and later)

- Four Aircraft Propellers on **Large Electric Motors**, each motor on an electric Velocity Pivot
  (gear ratio 4, axis along x) for thrust vectoring; blades at a fixed pitch ("Blade pitch"
  0.23); each propeller's thrust set by its motor's throttle (`mixer.t_lf` … `t_rr`).
- Diesel engine drives only a Large Generator; battery feeds everything.
- Four fixed wheels with Small Electric Motors (ground drive, propellers off); four Mag-Alls on
  Velocity Pivot arms lowered by key 3.
- Chips: sensor (`cond`), flight (`fly`), mixer (`mix`), gear, generator, logger.
- Simulator: 28/28 scenario tests pass locally and on the server; `cargo test --release` passes.

## The open problem: the copter flips nose up in game

Every propeller build has flipped nose up (a back flip from the pilot's seat) on takeoff: the
seventh, eighth, tenth, eleventh, twelfth flight logs and the thirteenth (session 20 of
`_cargo`, the Large-motor build). The pilot also reports, in every build, that **the front
propellers spin right after the vehicle loads, with every throttle and collective at 0, and
spin faster than the rear ones in flight**.

What the logs prove:

- The controller's response is right: as the nose rises (`tilt_z` > 0) it cuts the front
  propellers and drives the rear ones harder.
- The nose rises anyway, faster and faster (`tilt_z` doubling about every 0.3 s), with the front
  throttles at the 0.12 floor and the rear ones at 1.0 (session 20). The body velocities confirm
  the +z end really rises (dv_z/dt ≈ −g·sin θ − ω_x·v_y fits nose up, not nose down), and the roll
  loop works, so the sensor's frame matches the vehicle's.
- In session 20 all four throttles at 0.68 barely lifted the 4.1 t copter, where the simulator
  hovers it at 0.56: about half the expected thrust.

So the rear propellers give far less thrust than the front ones **whatever they are commanded**,
and the front ones may be turning with no command at all. The geometry, wiring and logic links are
symmetric front to rear (checked in the XML), the centre of mass is within 0.03 m of the middle,
and the joints are not the cause (the rigid build 0c190cb, now reverted, did the same).

What is **not** proven, and was believed for one commit: that a Medium motor bogs down so that
more collective gives less thrust. That reading of the twelfth log fitted its numbers, and the
simulator's propeller model (`prop_*` params, test `medium_motor_bogs_down_with_the_collective`)
was fitted to it, but session 20 shows the same flip on Large motors with throttle control, so
the asymmetry, not the collective, is the likely cause of all of it. The model may still be
right about motor torque; its constants are not trustworthy.

### Next steps, in order

1. **Find the asymmetry in game.** Ideas, none checked yet:
   - A bench test: on the ground, run one motor at a time (a test hotkey or the chip's
     properties) and watch which propeller turns. If the wrong one turns, a link resolves to
     the wrong part in game.
   - Open the vehicle in the editor's logic view and check every motor's Throttle and Electric
     link and every propeller's Collective link land where the source says.
   - Log each propeller's speed: a Torque Meter (`torque_meter`, one power node, RPS and Torque
     outputs) on each shaft. The motor and propeller have no RPS output of their own. Where it
     can join a two-part motor–propeller network has not been worked out.
   - Check what drives the front propellers at spawn: they are not on any engine's network in
     the XML (`swb inspect --pipes`).
2. Only then recalibrate the simulator's propeller model (`prop_thrust_k`, `prop_torque_k`,
   `prop_base_pitch`, `prop_drag`, `motor_tau`) from a log where all four propellers work.
3. Simplify the project (the user asked for it): move the flight-log history out of the README
   into `FLIGHT_LOGS.md`, drop properties that no longer matter ("Vector trim", duplicate sign
   properties), merge the paired robustness tests, consider merging the sensor and mixer chips.

## Spawn

The vehicle loads at the height it has in the editor (about 10 m up here) and drops onto its
wheels at about 13 m/s. A copter loaded on the ground flipped the same way, so the drop is not the
cause. The game's own `bird1.xml` has `editor_placement_offset y="-5.5"`; ours has none.

## Reference: the workshop cargo helicopter

The user's `debug/cargo_copter_workshop.xml` (not in git) is a working tandem helicopter: two
`rotor_coaxial_light` rotors on the frame driven by two modular engines through clutches, the
game's `gyro` stabilising the seat axes, yaw by opposite lateral cyclic on the two rotors, cargo
on `connector_electric`. Mass 545. The simulator models neither rotors with cyclic nor the gyro.
It is the fallback design if the propeller copter cannot be made to work.

## Telemetry

```sh
python3 -I tools/telemetry.py list          # sessions in the server's _cargo log
python3 -I tools/telemetry.py show 20 10    # session 20, every 10th row, named columns
python3 -I tools/telemetry.py csv 20 > s20.csv
```

The server's CSV has **no header row** and no session marks: column 1 is the server's receive
time, then the logger's `COLS` (lua/logger.lua) of the build that flew; a session ends where the
tick drops. Layouts by field count are in `tools/telemetry.py`. In the current build the
`c_lf` … `c_rr` columns hold the motor throttles (`t_*`), `vec_l`/`vec_r` the vector tilt
targets (rad) and `r_*` the vector pivots' measured angles (turns). `tilt_z`/`tilt_x`/`compass`
are in turns; rates `wroll`/`wyaw`/`wpitch` are the raw channels 10–12 (turns/s, 10 and 12 turn
with the heading). The `y` column reads 0 for stretches while the sensor is otherwise valid.

Sessions worth knowing (index in `list` as of 2026-12-19):
19 = rigid build flip, 20 = Large-motor build flip.

## Working notes

- `cargo run --release -p swb-sim --example drive -- <xml> <every> <sig,…> <t:control=value>…`
  from the repo root prints tick-level traces. It uses the simulator's default parameters, not
  the project's `swb.toml [sim]`. Part signals use custom names (`vector_lf.current_rotation`,
  not `vec_lf`); propellers expose `.rps`, `.pitch`, `.spool`.
- Scenario conditions are `signal op number` or `abs(signal) op number`; no arithmetic between
  signals. To see a signal in `--trace`, put it in an `always`/`expect` condition.
- `tools/sweep.sh` sweeps chip properties over chosen tests (failure counts per setting). Gains
  found this way: Tilt P/D/Lead 0.12/0.3/0.3, Lift P/D 0.05/0.04, Height gain 0.2 (Large motors,
  `motor_tau` 0.5, `fan_delay` 0.2). The dead-time margin is about 0.25 s empty, 0.45 s with a
  container; test 17 fails with `motor_tau` 0.8 on top of 1.5× inertia, wind and a container.
- `lua/flight.lua` is at 4081 of 4096 characters: any addition needs a cut elsewhere.
- After changing the simulator, rebuild the server (`docker compose up -d --build` in the repo
  root) before `swb test --remote`; remote tests use the server's simulator.
- Thresholds loosened for the Large-motor build (heavier, slower on wheels): 11 (lift < 0.7),
  12, 22 (0.25 s), 26 (z > 4, speed > 0.9, heading > 0.025), 27 (descent 18 s, z > 4.5).

## Build history (game outcome)

| commit | build | in game |
| --- | --- | --- |
| d7b7e6d | propellers on Robotic Pivots, folding legs | pivots limp, flipped nose up |
| a22a5c8 | wheel-motor ground drive | taxi on propellers lifted off and flipped (seventh log) |
| 3314574 | Velocity Pivot servos, fixed wheels, magnet arms | flipped nose up (eighth log) |
| d6de5c5 | gentler servo loops | drove fine; propellers swung (ninth log) |
| 9c0f72d | tilt rates from channels 15/16 | flipped nose up facing 165° (tenth log) |
| 0c190cb | rigid propellers + yaw fans (reverted in 2601391) | flipped nose up |
| c51bcb1 | Large motors, thrust by throttle | flipped nose up (session 20) |
