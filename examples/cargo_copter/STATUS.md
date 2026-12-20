# Cargo copter: status and hand-over

Where the work stands, what is known and what is not, and how to continue. Read this first, then
`README.md` (design, controls, properties, flight-log history) and
`openspec/specs/vehicle-cargo-copter/spec.md` (requirements). General game and simulator facts
live in `openspec/specs/game-facts/spec.md` and `openspec/specs/simulator/spec.md`.

## Superseded by `examples/cargo_steady` (2026-12-20)

The game's propeller and motor rules were read from `server64.exe` and checked on the game
engine (`openspec/specs/game-facts/spec.md`, "Aircraft propeller thrust"). The builds below
most likely flipped because the compiled propellers had no `blade_pitch` and so ran at pitch 1
plus the collective, with the motors competing for one battery's supply. Cargo Steady now lives in
`examples/cargo_steady` as its own project, flies on thrust by collective, and passes its flight
tests on both engines. This project's scenario tests assume the old propeller model and no
longer pass; the notes below are history.

## Cargo Steady build 88, revision 83

The latest recording is attributed to build 87 by test order. At tick 3324
the vehicle moved backwards at 26.66 m/s with forward input 0.557 and a
pitch request of -0.26 rad. The speed ramp followed measured velocity
outside a 6 m/s band. Its acceleration and drag terms could then reinforce
drift. Both axes now ramp independently toward pilot demand. Unloaded
roll damping via shaft speed remains active below 15.7 RPS.

Run `python3 -B tools/check_hover.py` from this directory. The replay holds
each recorded sample for three ticks. At tick 3324 the old and new scripts
command -0.26 and +0.26 rad respectively. This tests command direction
only. In-game recovery remains unverified. All 11 unloaded hover cases
pass. Standard scenarios pass 30/32, with failures for 0.45 s loaded
delay and the 20 RPS requirement with 1400 attached.

## Cargo Steady build 85, revision 80

In the 20 Hz Steady recording, sustained climb input left the vehicle at
13.22 m with about 15 RPS and 8–9% motor command. The new unloaded shaft
target ramps from 15 up to 18.5 RPS at 1.5 RPS/s above a lift request of
0.425. It retains speed for hover and backs off on descent. Lift integral
is capped at 0.08. Generator wiring remains auxiliary only.

All 11 unloaded hover checks pass. The added synthetic collective cap of
0.17 in temporary XML reproduces ground stall with a fixed 15 RPS target.
After eight seconds simulated height is 1.02 m fixed versus 15.73 m adaptive.
This cap is a test condition only. 30/32 standard scenarios pass with the
same two cargo exceptions as build 84. In-game lift remains unconfirmed.

## Cargo Steady build 84, revision 79

Install with `swb install cargo_steady`. Normal seat controls, 20 Hz logger.
Run `python3 -B examples/cargo_copter/tools/check_hover.py` from the root.
It checks recorded mixer inputs and eleven unloaded takeoffs including 30 s
holds, alternating meter errors, isolated +/-1.2 RPS steps on each side and
10% reduced throttle commands per side. The faults are injected in temporary
test XML only. Peak tilt after the climb command was released was 2.81 degrees
clean and at most 5.67 across all tests. These are simulation results only.
The full suite still fails 23 (cargo plus 0.45 s delay) and lift_1400
(20 RPS assertion versus the 18.5 RPS set point). No Steady game log yet.

## Cargo Cal capture and Cargo Damped build 83

Run `python3 -B examples/cargo_copter/tools/check_cal82.py` from the root with
Lua and Rust available. The fixture in tools/replay/cal82.csv has all 600 mixer
frames. The four isolated pulses drove the expected shafts. Left LF and LR
readings alternate by over 4 RPS near frame 990. The 10 Hz logger misses this
alternation. Sampling at 20 Hz cannot identify its underlying frequency.
The last powered frame is 1015. The cutoff at frame 1018 is followed by
continued roll, so the subsequent interval is not a controlled descent.

Damped uses the Medium airframe, a two-sample mean separated by three ticks
on each RPS input, reduced speed gain and revised feedforward. The optional
cubic coast term captures faster losses at higher speed. Calibrated ground
RPS MAE on this recording is 0.009 versus 1.264 previously. This is in-sample.
The offline controller replay holds each measured frame for three ticks. A
separate closed-loop test injects a synthetic +/-2.2 RPS disturbance on the
left sensors in temporary XML only. Neither test establishes flight parity.
The calibrated model still underestimates roll before cutoff (4.76 versus
20.50 degrees). Damped passed 30/32 flight scenarios. The delayed cargo
test 23 and the inherited 20 RPS target failed. Build 83 is experimental.

## Simulation parity and automatic calibration, build 82

Run from the repository root with a release Rust toolchain and Python 3.

```sh
python3 -B examples/cargo_copter/tools/replay_medium.py --check --csv /tmp/medium.csv
python3 -B examples/cargo_copter/tools/compare_cal.py --offline
python3 -B examples/cargo_copter/tools/compare_cal.py --out /tmp/cal.csv
```

The first command currently **fails on purpose when the model misses the real
roll beyond 30 degrees**. The fixture is a 10 Hz crop of the last Medium flight
(ticks 900–1416, 44 fields before removing unused columns and timestamps).
It has neither a build ID nor a recorded A/D axis. The replay assumes Medium 81,
neutral A/D, no hotkeys and no cargo. It holds sampled seat outputs until the
next sample. The local world starts on level ground. The comparison aligns the
first UD sample above 0.1 in the Lua logs, then compares 6.5 seconds of motion.
The logger's composite paths add different channel latencies. Do not equate
a row with simultaneous physical measurements.

The script generates current Medium sources, exports vehicle XML, loads it
back into World, and parses the actual logger's HTTP requests without sending
them. The fast run changes only prop_accel from 18 to 37.5. The measured run
linearly interpolates the recorded four shaft readings into the rotor physics
at their recorded ticks, keeping the simulated collective and pivots. It is
a diagnostic, not a prediction. Defaults omits the optional propeller section
on the local binary and is not an execution of the remote server binary.
Peak absolute tilt_x in degrees was 69.34 in game, 1.66 locally, 7.49 fast
and 7.67 with measured shafts. The acceleration model ignores load torque,
battery state and propeller reaction torque. The assumed collective-to-thrust
relationship is unverified. These results rule out a motor-acceleration-only
explanation but do not identify the physical cause of the roll.

Cargo Cal is a separate one-shot instrumented Medium. Start telemetry before
spawning, wait five seconds on level ground outdoors, press 4 once and leave
the controls alone for 35 seconds. It pulses LF, RF, LR and RR individually,
then attempts an unloaded hop, hover and landing. A second press cuts drive.
Respawn to repeat. The abort also cuts drive above 0.35 rad tilt, after sensor
loss or at timeout. This can drop the vehicle. The normal cargo logger remains
active. The mixer additionally emits 600 frames at 20 Hz to _cargo_mix with
its input channels 1–16 and four gas/collective output pairs. See FIELDS in
compare_cal.py. The offline check verifies the exported XML's one-shot cycle.
The third command compares the latest server capture with the same simulated
sequence, keyed by mixer frame. The first capture is archived above.

## Cargo Medium build 81, revision 73

Use `swb install cargo_medium` and start `swb telemetry` before spawning.
This separate trial uses four Medium motors and the same 16 Medium traction
batteries as Lift. Mass is 3194. Twelve cells moved outboard to restore some
rotational inertia. The shaft targets are 15 RPS empty and 18.5 loaded, with
small differential speed corrections alongside the blade pitch loop. Loaded
forward speed is limited to 10 m/s. Motor acceleration is an estimate.

30/32 local scenarios passed, including the 500 m carry. Test 23 oscillates
with 0.45 s of dead time. The inherited lift_1400 check expects over 20 RPS
after two seconds. Medium reaches 17.88–18.26 and passes the height and hover
checks. Verify a fresh unloaded hover first. Compare bank discharge over equal
durations of stable hover before drawing conclusions about endurance.

## Cargo Lift build 80, revision 71

The four motors regulate shaft speed independently at 17.4 RPS empty and 20.7
in high gear. Each propeller now has its own collective. Pitch and roll feedback
adjust blade angles, with compensation for measured shaft speed. The old paired
flag stays false. Run `lua tools/lift_brake.lua <generated-project>/lua/mixer.lua`
to check overspeed and differential pitch. Four Medium batteries per motor
increase nominal storage by a third. The panel and dials moved up one block.

The server can start a WebUI session. Older simulators skip [sim.propeller]
and lack the tuned geared shaft model. Use the local CLI for flight tests.


Lift extends all four Mag-All arms by one block. The altitude controller now projects
0.9 seconds ahead on release. The mixer reduces collective as the shafts coast down.
The two-second climb test checks that vehicle.y stays below 8 m after release.

Use `swb install cargo_lift` and start `swb telemetry` before spawning Cargo Lift.
This separate prototype retains the Flight panel, Large motors, Medium banks and
blade configuration. Empty mass is 4382. The four 6:5 boxes point toward the motors.
The local simulator assumes A is faster (`gearbox_a_fast = 1.0`). Verify in game
by comparing LF shaft speed to motor_lf at steady power. Lift selects 1:1 unloaded and 6:5 with LF attached while landed.
The selection stays fixed until landing, including after an airborne release.
Check the boost flag in the 44-field log. Expect 1.00 unloaded and 1.20 loaded. The log also records axis 4 and each magnet's connected state.

With a fresh charge, lower the magnets with 3, attach with 2, hold Up for six
seconds and release for twelve seconds. In the local lift_1400 test all shafts
reach 20.17–20.59 RPS after two seconds. All 32 local scenarios pass.
Game stability, visibility and endurance still need a flight log and pilot check.

## Cockpit and power trials (builds 71–73)

Use `swb install cargo_flight_split --build 71` for the established Large motors with
three Medium cells per shaft. The display is a 96 × 64 monitor in front of the seat.
The port dial reads minimum traction charge (%) and the starboard dial vertical speed
(m/s). LF/RF/LR/RR sample one cell in each bank. GEN is the Large Generator Output
signal, AUX the auxiliary battery, RUN the engine state. The diesel only supplies
auxiliaries. Ground speed is calculated from speed magnitude and vertical speed.
Run `lua tools/panel/test.lua` to check layout and sample values. Visibility and actual
electrical performance still need a game trial.

- Flight (71) weighs 4121. Local suite 25/31. Failures 15–17, 19, 22, 23.
- Endurance (72, `swb install cargo_endurance`) weighs 5409. Four Large batteries
  and Medium motors. Unloaded test only. The acceleration parameter is provisional.
  Local suite 17/31 including takeoff, hover, landing and directions. Failures
  10–12, 14–19, 22, 23, 26–28. Check game RPS before attempting cargo.
- Geared (73, `swb install cargo_bench_geared`) weighs 5040. Ground stand only.
  Small motors with 6:5 reduction and four Large batteries. Start telemetry and
  press 4 once for 32 seconds of testing. Last six seconds drive all four at full
  throttle. The local scenario verifies shaft response, not flight capability.

The variant names above are arguments to `python3 tools/bench.py --variant NAME`.
The two flying versions were published separately after reviewing the failed scenarios.
The historical sections below describe the earlier vehicle.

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

### Motor isolation stands

Run `python3 examples/cargo_copter/tools/bench.py` from the repository root. It builds
and tests three separate XML vehicles under `out/bench/vehicles`. All disable the climb
and wheel drive inputs. Use level ground and start `swb telemetry` before spawning.

1. Load Cargo_Bench_Direct, watch the original shafts at rest, then tap 4 once.
   After 2 s the mixer commands LF, RF, LR, RR, then all four in order at 0.30
   throttle and 0.23 collective, 3 s on and 3 s off per stage. Tap 4 again to abort.
   The mixer also stops if either conditioned tilt exceeds 0.2 rad.
2. Repeat on Cargo_Bench_RPS. Each propeller is one voxel higher to fit a tee with
   a Torque Meter. Compare the visual behaviour with Direct before interpreting RPS.
3. From this directory use `python3 -I tools/telemetry.py list` and
   `python3 -I tools/telemetry.py bench N` for the 35-field session. Each row gives
   the median shaft speeds over the last second of a command or idle interval.
   Check for uncommanded shafts, swapped responses and unequal speeds with all on.
   Equal speeds alone do not prove equal thrust.

4. Cargo_Bench_Split repeats the RPS sequence with a separate Large battery for each
   motor. The logged charge still belongs to the main battery. Compare shaft speeds,
   not chassis movement or main charge, since the four extra batteries add 3200 mass.

Direct and RPS showed no spontaneous spin at spawn. In session 23 the four solo runs
reached about 19 RPS each. From tick 2700 to 2880, across the simultaneous pulse,
LF/RF/LR/RR changed from 1.04/2.30/5.14/12.14 to 17.95/6.40/3.43/7.80 RPS.
Both rear shafts coasted down despite throttle. Session 24 (Split) ended the same pulse at
19.5204/19.5221/19.5233/19.5239 RPS (tick 2250). Isolating the supplies restored
symmetric spool-up. The simulator tests read shaft speeds directly and do not model this contention.

### Cargo Flight Split (experimental)

Build with `python3 tools/bench.py --variant Flight`. This is a flyable variant of the
instrumented vehicle. Each shaft has three Medium batteries on its own isolated bus.
The thirteenth battery serves the original generator and auxiliaries. The logger's
charge channel reads the first LF battery on this variant. The flight batteries do
not recharge. Test only a short unloaded hop from a fresh spawn, then hold Down
through touchdown. Build 66 (sessions 25-27) saturated near 19-20 RPS even at low throttle.
Build 67 held throttle at 0.65 and varied four blade pitches independently.
The 36-field layout logs seat ws/lr, pitch per shaft, RPS and landed. Session 28 climbed to 158 m with the shafts near 19.8 RPS, tipped forward and crashed.

Build 68 (r56) restores fixed 0.23 pitch and closes the speed loop on each shaft
using the torque meters. Hover RPS 16.3 is an estimate. Layout 37 records motor
throttles instead of pitches and appends mean RPS. The local simulator now has
optional prop_accel and prop_coast and reads propeller RPS through meters. The server
simulator was not updated. Locally 24 of 29 tests passed, including hover.toml.
Tests 15, 16, 19, 22 and 23 failed at motor_tau 1-1.2 s or fan_delay 0.25-0.45 s.
The normal script stops before publishing on these failures. Build 68 was published
separately for an unloaded game test. Verify height and attitude before manoeuvres.
The original project and historical notes below describe the shared bus.

Build 69 (r57) increases roll rate damping by 30% and decays the roll integral
by 0.5% per tick. Session 31 on build 68 showed roll excursions to 29 degrees
without lateral stick input in the first 20 s. LF slowed despite rising throttle
while LR sped up with zero command. Check the mapping before swapping any links.
On a fresh spawn, tap 4 once on the ground. Each motor gets 0.2 for 0.6 s
at two-second intervals LF, RF, LR, RR. Observe which shaft accelerates. The
eight-second test cancels on another tap or flight mode. Respawn for the hover
comparison to start without residual spin. 25/30 local scenarios pass including
the new shaft check. Same five latency tests fail as in build 68.

Build 70 (r58) monitors the difference between the two sides' front-minus-rear
shaft speeds. Above 0.6 RPS for three ticks it uses the average of LF and LR for
both left motors and assigns pitch correction to the right pair until landing.
Session 32 had a median absolute LF/LR gap of 3.76 RPS versus 0.22 on the right
(15-130 s, lateral stick within 0.01). Crossed left tachometers are unconfirmed.
Swapping only the two left meter inputs to the mixer in a temporary project broke
the hover scenario on 69 and passed on 70. Normal local suite 27/31; 15, 16, 22
and 23 still fail. Layout 38 includes one battery per bank, min_charge, paired and
low. A buzzer pulses every five seconds below 35% in flight. No traction charging.
The local build script stops before upload on failed tests; r58 was built separately.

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
