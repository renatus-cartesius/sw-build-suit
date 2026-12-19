# Cargo Copter

A diesel-electric heavy-lift multicopter that carries one of the game's shipping containers
(`preset_vehicles_advanced/container.xml`: 11 x 11 x 29 voxels, 2.75 x 2.75 x 7.25 m, 1392 kg)
under its belly. Four Aircraft Propellers on Large Electric Motors lift it, each motor's speed
setting its thrust; each sits on an electric
servo (Velocity Pivot, the angle loop closed by the mixer chip) that tilts it fore and aft, so the copter pushes forward and turns by **thrust
vectoring**. The diesel engine is only a generator: it charges the battery the motors run
from, so the range is set by the fuel tanks, and nothing mechanical links it to the propellers.
On the ground it is a car: four fixed wheels, each driven by its own electric motor, both axles
steering, the propellers off. It drives astride a container, and key 3 lowers four magnets on
swinging arms onto the container's roof. **No gyro**: three chips
stabilise it from a physics sensor. It builds without warnings, and 28 scenario tests pass in the
simulator (`swb test`); nine of them fly with gusty wind, slower motors, more dead time or
more inertia than the model, because the game's numbers differ.

The propellers replaced eight Large Ducted Fans (the build the flight-log sections below were
measured on) for more thrust and a faster response: the fans took about a second to change
thrust through their motors' spin-up. **Every propeller build has flipped nose up in game, the
rear propellers giving far less thrust than the front ones whatever they were commanded; the
cause is not known.** See `STATUS.md` for the state of the work and the next steps.

| file | |
| --- | --- |
| `src/cargo_copter.swbl` | vehicle: frame, skids, propellers on vector servos, wheels, magnet arms, engine and generator, fuel, magnets, wiring |
| `mc/sensor.swmc`, `lua/sensor.lua` | sensor chip (6 x 4): the physics sensor with its dropouts filtered out → tilt, rates, height, vertical and body speeds |
| `mc/flight.swmc`, `lua/flight.lua` | flight chip (6 x 6): the slow loops (height, speed, heading) → lift, tilt targets and the yaw command |
| `mc/mixer.swmc`, `lua/mixer.lua` | mixer chip (6 x 5): the fast tilt loop (PID + lead filter) and the mix → four motor throttles, the common blade pitch, four vector servo speeds (angle loops on their Current Rotation) |
| `mc/gear.swmc`, `lua/gear.lua` | gear chip (5 x 4): ground drive (wheel motors, steering, brakes) and the magnet arms (key 3; angle loops on their Current Rotation) |
| `mc/logger.swmc`, `lua/logger.lua` | logger chip (6 x 3): sends telemetry to `swb telemetry` on the game PC (see below) |
| `mc/generator.swmc`, `lua/generator.lua` | generator chip (4 x 3): starter, speed governor, clutch |
| `tests/*.toml` | scenario tests (below) |

```sh
swb test examples/cargo_copter            # run the tests locally (-v: every value, --trace: time series)
swb test --remote examples/cargo_copter   # push, build and test on the server
swb install cargo_copter                  # on the game's PC: build on the server, copy into the game
```

Two face-up digital displays at the centre of the deck show `REV` (project revision) and `BUILD`
(server build id). The server stamps their constant-number inputs when saving each build; local
simulator builds show zero. Compare them with the `install` output to confirm that the game
loaded the new XML rather than an old vehicle file.

## Controls

The pilot's seat is at the front left of the deck.

| key | |
| --- | --- |
| up / down arrows | climb / descend (4 m/s); released: hold the height |
| W / S | flying: forward / backward (up to 15 m/s), released: stop and hover. On the wheels: drive |
| A / D | flying: sideways (up to 5 m/s, the copter rolls). On the wheels: steer (both axles) |
| left / right arrows | turn left / right; released: hold the heading |
| 1 | diesel generator on / off |
| 2 | magnets on / off |
| 3 | magnet arms down / up |

At spawn the copter stands on its wheels (skids about 0.7 m up) with the propellers off: it drives
like a car on the wheel motors, W/S for throttle, A/D for steering (the rear wheels steer the other
way, for a tight turn); released, the brakes hold it. The up arrow takes off from the wheels.
Holding the down arrow lands it: once it has been told to sink, has touched down and stopped
sinking for 2 s, the propellers stop. At spawn the magnet arms swing up and out; key 3 lowers
them straight down and raises them again, on the ground or in the air.

**Carrying a container**: switch the generator on. Drive over it on the wheels, lined up with it
(the wheels and skids pass either side of it), or land astride it, and press 3: the arms lower the
four Mag-Alls onto its roof. Switch the magnets on and take off; "Cargo lift" adds the container's weight to the lift at once. To set it down, land and
switch the magnets off.

## Layout

Front is +z, +x is the pilot's right; 1 voxel = 0.25 m. Mass about 4.1 t empty (without fuel),
5.5 t with a container.

- **Frame**: a deck 4.25 m above the skids' soles: a centre plate, side beams and cross beams.
  Two skids 5 m apart on struts leave a 4.5 m gap for a 2.75 m wide container.
- **Lift**: four Aircraft Propellers (thrust up) at x = ±4.25 m, z = ±3.25 m. Each sits on its own
  Large Electric Motor (placed `up -y`, so its RPS node is on top and touches the propeller's
  power node). All blades hold one pitch ("Blade pitch"); each propeller's thrust is set by its
  motor's throttle, thrust growing with the motor speed squared. A Large motor has five times a
  Medium one's torque and is 300 kg heavier.
- **Thrust vectoring**: each motor and propeller sit on an electric Velocity Pivot (gear ratio 4)
  facing outwards from a mount on the deck, so the pivot axis runs along x and the propeller tilts fore and aft.
  The thrust line passes through the pivot axis: tilting makes no moment about it. A common tilt
  pushes the copter forward, opposite tilts left and right turn it (there are no yaw fans).
- **Wheels**: four 5x5 suspension wheels, fixed, each on a bracket outside a skid's end strut,
  with a Small Electric Motor on the wheel's inner axle end. They hold the skids about 0.7 m off
  the ground. The right wheels are mirrored (`c_t = 2`).
- **Why no robotic joints**: the first propeller build put the propellers on Robotic Pivots
  (Power) and the wheels on Robotic Hinges. Those joints take their force from an RPS shaft (the
  port crane found this); on electricity alone they hang limp. In game the hinges never moved and
  the vector pivots flopped: only the front propellers lifted and the copter flipped nose up
  (eighth flight log). Every joint is now an electric Velocity Pivot whose angle loop is closed in
  a chip on its Current Rotation output, as the port crane does.
- **Power**: the jeep's modular 1x1 diesel engine (the game's `preset_engines` engine:
  20 cylinders, starters, cooling loop, air and fuel). It only drives a Large Generator through
  the engine clutch. Generator and alternator charge a large battery, which feeds every motor,
  servo, arm, the magnets and the sensor.
- **Fuel**: a large tank and a medium one on one fuel line. There is no fluid port (an open
  port leaks fuel): fill them at the workbench.
- **Cargo**: four Mag-Alls, 2 m apart across and 6 m apart along the deck, inside a container's
  roof. Each hangs 0.5 m under a Velocity Pivot (axis along z) on the deck's underside. Down (angle
  0, as built) its face sits on the roof of a container under the copter standing on its wheels;
  up ("Arm up", a quarter turn, the left arms one way and the right the other, both outwards) the
  magnets clear the roof by about 0.6 m.

## Controllers

**Sensor chip** (`lua/sensor.lua`): it uses the physics sensor's direct local-tilt channels 15
(nose-up positive) and 16 (right-side-up positive), converted from turns to radians, and the
compass on channel 17. Unlike a conversion from the Euler angles on channels 4–6, these do not
jump when the game chooses another valid Euler branch near a gimbal lock. The chip dead-reckons
tilt from the last tilt rates if the direct angles disagree with their prediction, and takes height
from the body velocities projected onto the sensor's exact up axis, pulled towards the reported
height while that reads sensibly (above 1 m). Its `valid` output drops while it is dead-reckoning.
The Euler angles are still used to reject takeoff while inverted, because both direct tilt outputs
can read zero when the vehicle is upside down.

**Flight chip** (`lua/flight.lua`), from the sensor chip:

- **Tilt rates** are the per-tick change of the direct tilt channels 15/16 (a jump, as in a
  dropout, keeps the last rate). The game's rate channels 10 and 12 turn with the heading (tenth
  flight log) and are not used. The yaw rate is channel 11 (turns/s, ×2π).
- **Takeoff guard**: it will not take off tilted more than 0.5 rad (lying upside down after a
  crash, or a bad sensor): the fans stay off. Respawn it. If the sensor stays invalid for 5 s
  in flight, it ignores the pilot and descends gently.
- **Height**: the arrows set a climb speed (ramped up at 2 m/s²). Released, the copter holds
  the height where it will stop. That is the current height plus the speed × "Stop lead",
  because the fans take about a second to change thrust. A PID on the climb speed sets the
  lift: "Hover lift" + "Cargo lift" when carrying, P, a D on the vertical acceleration, and a
  slow I that finds the real hover lift.
- **Speed**: W/S and A/D set body speed set points, ramped at "Accel" and kept
  within 6 m/s of the actual speed. Tilt targets are the feedforward of that acceleration and
  of air drag ("Drag tilt" × speed²), plus a PI on the speed error, limited to "Max tilt".
  Nose down goes forward, right side down goes right.
- **Tilt targets** only: the flight chip works out the target tilts (speed loop, below) and
  the mixer chip closes the fast tilt loop on them, one chip hop from the sensor chip: each hop
  is a tick, and with the fans' lag the loop has little to spare (a loop running through three
  chips was measurably less stable than one through two).
- **Heading**: the left/right arrows set a turn rate; released, it holds the heading it will have coasted to
  (current + 1.2 s of turn rate). The yaw command is ("Yaw gain" × rate error). Compass heading
  is left-positive but the game's yaw-rate channel is right-positive, so "Yaw sign" and "Yaw rate
  sign" convert them independently.

**Mixer chip** (`lua/mixer.lua`): PID on the tilt error ("Tilt P" 0.12, "Tilt D" 0.3, "Tilt
I" 0.05: the integral holds an off-centre load, such as a container hung askew, and the
propellers' torque), with the P and D part through a lead filter (1 + 0.3 s·s) / (1 + 0.1 s·s)
("Lead", "Lead filter") against the motors' lag. A share of the forward tilt target ("Vector
share" 0.5) is made by tilting the propellers instead of the frame: the frame aims for the rest,
the propellers tilt by share × target. The yaw command tilts the left propellers forward and the
right ones back ("Yaw vector" rad per unit, all tilts within "Max vector" 0.4 rad). Each
propeller's thrust command is lift + pitch × its side along the copter (±1) + roll × its side
across (±0.8), in units of 24 kN, with a floor of 0.02 so every motor answers the tilt loop; its
motor's throttle is √("Throttle scale" × command), since thrust grows with the motor speed
squared. The blades hold "Blade pitch" in flight and 0 on the ground. "Vector sign" flips the servos if they tilt the wrong way in game;
"Vector trim" (thrust units per rad of common tilt) can cancel the pitch moment of the tilted
push, whose line runs above the centre of mass (0 in the simulator: the integral does it). The
servo angles become Velocity Pivot speeds: "Vector gain" × (target − Current Rotation, wrapped
to ±0.5 turn), within ±1; landed, the target is 0.

**Gear chip** (`lua/gear.lua`): landed it drives: the wheel motors get W/S × "Drive throttle", the
front wheels A/D × "Steer" and the rear ones the opposite, and the brakes hold it when W/S are
released. Key 3 toggles the magnet arms (up at spawn): target 0 down, ±"Arm up" up, opposite
signs left and right; each arm's pivot speed is "Arm gain" × (target − Current Rotation), within
±1. Its `lowered` output echoes the state for tests.

Chip properties (the microcontrollers' settings in game):

| property | default | |
| --- | --- | --- |
| Hover lift | 0.42 | lift (thrust units: 1 ≈ 24 kN per propeller) that holds the empty copter; the I term adds up to 0.3 |
| Cargo lift | 0.14 | added while the magnets hold something (a 1392 kg container) |
| Climb speed | 4 | m/s |
| Max speed / Side speed | 15 / 5 | m/s |
| Accel | 1.5 | m/s² of the speed set points |
| Max tilt | 0.26 | rad (15°) |
| Turn rate | 0.4 | rad/s |
| Stop lead | 1.5 | s: how far ahead the height hold aims when the arrows are released |
| Height gain | 0.2 | climb speed (m/s) per metre of height error |
| Lift P / D / I | 0.05 / 0.04 / 0.002 | climb speed loop (the motors lag more than the blade pitch did) |
| Speed gain / Speed I | 0.015 / 0.003 | tilt (rad) per m/s of speed error |
| Drag tilt | 0.001 | tilt (rad) per (m/s)² of speed |
| Tilt P / Tilt D / Tilt I | 0.12 / 0.3 / 0.05 | (mixer chip) thrust units per rad of tilt error / per rad/s of tilt rate / per rad·s of accumulated error |
| Heading gain | 0.3 | turn rate (rad/s) per rad of heading error, when the left/right arrows are released |
| Yaw gain | 0.7 | yaw command per rad/s of turn rate error |
| Lead / Lead filter | 0.3 / 0.1 | (mixer chip) s: the motor lag compensation on roll and pitch |
| Vector share | 0.5 | (mixer chip) share of the forward tilt target made by tilting the propellers (0-0.9) |
| Yaw vector / Max vector | 0.5 / 0.4 | (mixer chip) propeller tilt (rad) per unit of yaw command / limit of every tilt |
| Vector sign | 1 | (mixer chip) −1 if the propellers tilt backwards for W in game |
| Vector trim | 0 | (mixer chip) collective per rad of common tilt against its pitch moment |
| Vector gain | 10 | (mixer chip) vector pivot speed per turn of angle error; lower it if the propellers shake, raise it if they lag |
| Blade pitch | 0.23 | (mixer chip) the propellers' collective in flight |
| Throttle scale | 0.73 | (mixer chip) throttle² per unit of thrust command; if it settles in a hover with `lift` well away from "Hover lift", multiply this by Hover lift / lift |
| Arm up / Arm gain | 0.25 / 12 | (gear chip) magnet arms' raised angle (turns; flip the sign if they swing inwards) / pivot speed per turn of angle error |
| Drive throttle / Steer | 1 / 0.5 | (gear chip) wheel motors' throttle at full W (−1 if W drives backwards) / steering at full A/D |
| Yaw sign | −1 | converts the compass's left-positive heading to the controller's right-positive heading |
| Yaw rate sign | 1 | the game's yaw-rate channel is already right-positive; do not share "Yaw sign" |
| Generator RPS | 12 | engine speed the governor holds (generator chip) |
| Crank throttle / Fuel ratio / Clutch rate | 0.2 / 0.5 / 0.3 | generator chip |
| Auto start charge | 0.5 | generator chip: battery level (0-1) that starts it |

Flight chip outputs echoed for instruments and tests: `vspeed`, `heading` (turns), `lift`,
`landed`, `carrying`.

## Tests

| test | |
| --- | --- |
| `01_on_ground` | at spawn: on the wheels, propellers, motors and generator off |
| `02_generator` | hotkey 1 starts the engine (the starter stops by itself); it holds 12 RPS with the clutch closed, also while flying; hotkey 1 stops it |
| `03_takeoff_hover` | takes off; released, it holds its height, level and in place |
| `04_forward`, `05_reverse` | W/S fly forward and back; released, it stops |
| `06_strafe` | A/D fly right and back left |
| `07_yaw` | the right arrow turns it right and holds the new heading; W then flies east |
| `08_land` | lands with the down arrow; the propellers stop |
| `09_magnets` | hotkey 2 toggles the magnets |
| `10_carry_container` | spawned over a container, arms lowered: picks it up (all four magnets), flies it 40 m or more, lands, releases it, flies away |
| `11_heavy_hover` | with a container: 20 s steady hover, level |
| `12_long_haul` | with the generator running: carries a container about 500 m at cruise speed at a steady height |
| `13_gusty_wind`, `14_gusty_wind_container` | gusty 12 m/s cross wind (to 19 m/s) |
| `15_slow_fans`, `16_slow_fans_container` | the motors answering 2× / 2.4× as slowly as the model (`motor_tau`) |
| `17_worst_case` | 1.5× inertia, gusty wind and a container |
| `18_turn_settles`, `19_turn_settles_slow` | after a turn with the right arrow the heading settles within 0.03 turns and stays; the first build swung ±25° about it forever |
| `20_sensor_dropout` | the sensor drops out for 12 s every 30 s (height 0, roll and pitch ±π): it hovers on, level |
| `21_generator_auto` | a battery at 0.3 starts the generator by itself, which then holds its speed |
| `22_dead_time`, `23_dead_time_container` | the motors' dead time raised to 0.25 s, and 0.45 s with a container: no growing swing |
| `24_hover_turned` | hover at 75° while the Euler output jumps through its ±π branch: direct tilt stays valid |
| `25_gear` | the magnet arms rise at spawn (left and right outwards), key 3 lowers them straight down and raises them again |
| `26_taxi` | on the wheels W drives it forward on the wheel motors with the propellers off, the brakes stop it, W and D turn it right |
| `28_hover_reversed` | turned half a turn it hovers and flies as at the start heading (the tenth log's flip: the old rate reading fails it) |
| `27_straddle_container` | parked on the wheels astride a container (magnets clear of its roof), key 3 lowers the magnets onto it; it lifts the container, sets it down, lets go and drives away |

The robustness tests (13–17, 19, 22, 23) change the simulator's parameters (`sim = { ... }` in the test).

**What the first two (fan) builds taught.** They were tuned against the simulator's default fans
(spin-up 0.5 s, no dead time): they climbed fine in game, then swung harder and harder until
they flipped. The game's flight log (below) showed why. Fitted to it, the fans respond with a
lag of about 1 s plus a dead time of about 0.2 s, and the frame turns about 1.5 times faster per
unit of command than the simulator's compound inertia gave. Thrust follows √throttle as
modelled. The old gains oscillate with a period of 4 s and growing amplitude on those numbers,
as in game. `swb.toml` holds the fitted values that still apply to the propeller build: the
motors' spin-up and dead time (`fan_tau_*`, `fan_delay`: the propellers' shaft speed) and
`inertia_scale`. The propeller and motor model is fitted to the twelfth flight log (below).

## Flight log

The game's flights differ from the simulator's (the first two builds climbed and then swung
over in game; the simulator cannot reproduce it). The logger chip records what the real fans
and sensor do. On the game PC, next to `swb.exe`:

```powershell
.\swb.exe telemetry     # listens on port 8765, forwards every row to the server it was built for
```

(The game's `async.httpGet` reaches only localhost, so something has to listen on the game PC;
a copter script cannot name the server's address.) The server keeps the logs under
`GET /api/telemetry` (list) and `GET /api/telemetry/log_cargo` (the CSV); on the Docker server
they are in the database volume, `/data/db/telemetry`. `swb telemetry --local` keeps them on
the PC only (`telemetry\flight_log_cargo.csv`). `swb serve` on the game PC works too: it
answers `/log_cargo?d=...` itself.

Take off, hover 20 s and touch the controls a little. The columns are the raw sensor's angles, speeds and rates, the battery charge, whether the conditioned sensor is valid,
the flight chip's commands, the four motor throttles (`t_lf` … `t_rr`), the left and right propeller tilt targets and
the four vector pivots' measured angles (`r_lf` … `r_rr`, turns), every 0.1 s: enough to see which axis swings first, at
what period, and whether the sensor's signs are as assumed. Take the logger chip out (and its
wires) for a final build.

## In the simulator

The simulator models each propeller's shaft speed w as a state: its motor drives it towards
throttle × 10 rps (after the dead time `fan_delay` and a lag `motor_tau`) with a torque limited
to the motor's max_motor_force (2000 Medium, 10 000 Large), the blades' drag torque
`prop_torque_k` × (`prop_drag` + a²) × w² holds it back, and the thrust is `prop_thrust_k` × a ×
w², a = `prop_base_pitch` + the blade pitch. The constants were fitted to one reading of the
twelfth flight log (a Medium motor: about 12 kN at collective 0.01, 8 kN at 0.25; simulator test
`medium_motor_bogs_down_with_the_collective`; a Large motor 33 kN at 0.23) that the thirteenth
log called into question: placeholders until a log with working propellers fits them. It models the vector servos and magnet arms as Bullet hinge motors driven at the
Velocity Pivots' speed with their rated force, the wheels and their motors, the rigid frame with Bullet's compound inertia scaled
to match, air drag, wind, the Mag-Alls, and the engine (starter, governor, clutch). It does not
model **electricity** (the battery never runs down), fuel use, the motors' power draw, the
propellers' drag torque on the motors, or the **propellers' reaction torque** on the frame (in
game all four spin the same way: the yaw loop and its vectoring must hold that torque).

## What the second flight log showed

Six flights, four of them on the new build: two took off while lying upside down after the
previous crash (the sensor read ±π, so the copter "stood" at 180° and the controller tried to
right it with full fans), and in the rest the sensor dropped out in flight (height 0, angles at
±π), after 18 s in one flight and 5 s into another. In the flight that went wrong, the angles
jumped from 0.17 to 2.9 rad within 0.2 s while the rate channels stayed at zero, and the
derivative of that jump (a command of 37) did the rest. The dropouts got more frequent from
flight to flight (8% of rows, then 40–60%), which fits a battery running down with the
generator never switched on: each respawn keeps the spent battery. Not proven: the battery
charge was not in the log; it is now.

## What the third flight log showed

The takeoff and the hover were clean (tilt under 0.04 rad, the battery at 0.94 of full, the
sensor valid): the sensor and power fixes held. Then a forward command stepped the tilt target by
0.16 rad (the speed loop's acceleration feedforward) and the attitude swung 0.2, 0.4, 0.6 rad
with a period of about 4 s until it flipped. Fitting the log again gave the same gain (6-8
rad/s² per unit command) and lag (1 s) but a **dead time of about 0.5 s**, not 0.2 s. A
closed-loop pole analysis (a Padé model of the dead time, plant gain 5-10, lag 0.8-1.2 s) put the
old gains' delay margin at 0.55-0.75 s: in the game they were on the edge, and a step pushed them
over. Changes:

- "Tilt P" 0.08 → 0.05, "Tilt D" 0.2 → 0.15, "Lead" 0.8 → 0.9: delay margin 0.7 s over the whole
  plant range (1.0 s for the nominal plant), settling in about 3 s;
- the tilt targets move at most 0.2 rad/s (the feedforward step is gone);
- the mixer raises all fan shares together when the lowest would fall below 0.06 (a fan at its
  floor stops answering the tilt loop; the log showed fans at 0.003);
- tests 22 and 23 fly with a dead time of 0.5 and 0.65 s. The old gains lose control at 0.65 s in
  the simulator, as in the game.

## What the fourth flight log showed

The takeoff at heading 1.35 rad diverged within 3 s with tilt targets near zero. The game's physics
sensor does not report the body's pitch and roll: channel 4 is a tilt about the **world** x axis,
channel 5 the heading (positive to the left), channel 6 a roll about the sensor's own forward
axis. Regressing the rate channels (10-12, turns/s, always about the body axes) on the angle
derivatives gave `wB = dB - sin(heading) dA` and `wA = cos(heading) dA` at 0.999 correlation, so
the body's roll is `B - A sin(heading)` and its pitch `A cos(heading)`. The old controller used the
raw angles: fine at heading 0, but at 1.35 rad it read a quarter of the pitch rate and a roll
mixed with pitch, so the loop was far off its design margins. The sensor chip converted those
angles, and the simulator reported the same Euler model and body rates. "Yaw sign" became -1
(the game's heading turns left). This was only a small-angle approximation, as the next log showed.

## What the fifth flight log showed

The vehicle reached heading 1.48 rad (85°) while still on the ground. The Euler angles then sat at
`A = B = ±π` with zero angular rates, a valid alternative Euler branch rather than a 180° tilt.
Just after takeoff the old linear conversion changed its reported roll from 0 to -6.25 rad when B
wrapped from +π to -π. It therefore rejected the good sensor and dead-reckoned while the real
roll and pitch grew. The simulator had always chosen the simple Euler branch near zero, so the old
test 24 never exercised this jump and passed.

The controller now uses the game's direct local-tilt and compass channels 15–17. Test 24 injects
the Euler branch jump at 75°: the old sensor code loses height (3.99 m instead of the required
6 m), while the direct channels hover normally. The logger records `tilt_z`, `tilt_x` and `compass`
alongside the Euler angles so the next game flight can verify the channels and their signs directly.

## What the sixth flight log showed

The direct tilt channels fixed the false dropouts: `valid` stayed 1 and the copter climbed normally.
A new yaw divergence then appeared. While the compass increased (a left turn), channel 11 was
negative: compass heading is left-positive but yaw rate is right-positive. The controller had
multiplied both by "Yaw sign", so it interpreted a left spin as rightward and commanded still more
left yaw. The command and left yaw rate grew together until the copter rolled over.

"Yaw rate sign" is now a separate property (default 1), and the simulator's yaw-rate channel has
the game's sign. With that corrected model, the old controller spins away and fails test 07; the
independent signs pass it. This is another game-versus-simulator fix, not a fan-gain change.

## Check in game

- **Power first**: switch the generator on (key 1) before taking off, or let the low-battery
  start do it, and read the log's `charge` and `valid` columns: if the sensor still drops out
  with a full battery, the cause is something else.
- **Driving**: on the wheels W must drive forward and D steer right. If W drives backwards, set
  "Drive throttle" to −1; if one side's wheels fight the other, a mirrored wheel turns the other
  way in game: say so, its motor needs the opposite throttle. If it is too slow, the Small
  Electric Motors are weak for 3 t: Medium ones fit in their place.
- **Vector servos at spawn**: all four propellers must stand straight up and spin (key 1 is not
  needed for that, only the battery). If one leans or wobbles, its Velocity Pivot's loop is
  wrong: if it runs away to its stop, the pivot turns the other way in game; say so.
- **Magnet arms**: at spawn they must swing up and outwards. If they swing inwards, set "Arm up"
  to −0.25 (gear chip). Key 3 must bring them straight down; over a container the magnets
  should touch its roof (the `mag_*` connected lights).
- **Hover lift**: take off gently. If it leaps up or is slow to lift, set "Throttle scale" (mixer
  chip) to 0.73 × "Hover lift" / the `lift` it settles at. The four propellers must spin at the
  same speed in a level hover; if the front or rear ones spin visibly faster and it pitches, say so.
- **Electricity**: four Large motors draw far more than the Medium ones; watch `charge` in the
  log with the generator on. If it falls in a hover, the generator cannot keep up.
- **Vectoring sign**: in a hover press W: the propellers must tilt forward and it must fly
  forward. If it pitches up and goes backwards, set "Vector sign" to −1 (mixer chip).
- **Stability**: hover at 10–20 m. If it swings, lower "Tilt P" (0.12 → 0.09) first, then "Lead"
  (0.3 → 0.15). Fly the logger (`swb telemetry`) so the real blade-pitch response can be
  fitted and the simulator calibrated.
- **Yaw**: if it turns by itself when hovering, the propellers' torque exceeds the yaw loop:
  raise "Yaw vector" (0.5 → 0.8). If it turns the wrong way for the left/right arrows, check "Yaw sign".
- **Blade pitch**: 0.23 is the simulator's choice (Large motors hold their speed there). If a
  propeller visibly slows at full throttle, lower it (0.15) and raise "Throttle scale" by the
  same factor.
- **Power**: hover with a container and watch the battery charge with the generator running.
  If it falls, the generator cannot keep up: raise "Generator RPS", or fit a bigger engine
  (`preset_engines`' 3x3).
- **Magnets**: lowered, their faces are at a container's roof height when the wheels are on
  level ground.
- **Fuel**: fill the tanks at the workbench (the copter is built empty).

## What the seventh flight log showed

The first propeller build of this design taxied on its propellers: W on the ground set every
collective to 0.15 with the attitude loop off (landed). At 0.15 the copter lifted off by itself,
accelerating at about 1.2 m/s² while the motors were still spinning up, pitched nose up to about
90° with nothing holding it, and flipped backwards. So the game's propellers hover this copter
below a collective of about 0.13 (the other session's build, on a shared motor, hovered at
0.08), about three times the simulator's thrust then (24 kN at full collective; now 70 kN, the
part's rated force). The gains were scaled with "Collective scale", taxiing on the propellers was
dropped for wheel motors, and the propellers now only run on the ground while the legs move, below
the hover collective.

## What the eighth flight log showed

Already at spawn the front propellers spun and the rear ones did not; in flight mode every
collective was the same (0.063), yet the copter rose from 12.8 to 17.5 m and pitched nose up to
about 86°: only the front propellers gave thrust. The cause was the joints, not the controller.
Robotic Pivots (Power) and Robotic Hinges take their force from an RPS shaft; on electricity
alone they are limp (the port crane's README had recorded this). The vector pivots flopped, so the
propeller assemblies hung at whatever angle gravity and the blades put them, and the leg hinges
never moved on key 3. The vector servos and the magnet arms are now electric Velocity Pivots, each
with its angle loop closed in a chip on its Current Rotation, and the wheels are fixed.

## What the ninth flight log showed

The copter drove on its wheels at up to 20 m/s and turned; the propellers swung back and forth on
their Velocity Pivots while it drove, with their target at 0 (the log had only the targets, not
the pivots' angles). In the simulator they stand still on the ground: its hinge motor is an ideal
velocity constraint. A position loop on a velocity joint oscillates when the joint answers faster
than the simulator assumes or the game adds ticks of delay, so the loops are gentler now: gear
ratio 4 instead of 2 (twice the force, half the speed) and "Vector gain" 10 instead of 20, a loop
gain a quarter of the previous one, about the port crane's, which holds in game; the arm loops
likewise ("Arm gain" 12). Errors wrap to ±0.5 turn in case Current Rotation wraps. The logger now
records the four pivots' angles. In the simulator the propellers also swung after a turn: the
yaw rate loop (through the vectoring) was lightly damped, a 4 s yaw pendulum. "Yaw gain" 1 → 0.7
damps it (the yaw command left after the turn: 0.17 → 0.07).

## What the tenth flight log showed

The vector servos held exactly 0 on the ground while it drove (the logged `r_*` angles): the
gentler loops work. Then it took off parked facing about 165° and pitched nose up 85° within 2 s
while the mixer raised the front collectives and cut the rear ones to the floor: it was pushing
the nose further up. The tilt rate channels gave it away. In the previous session (facing about
north) the nose-up tilt rate was −ch10; in this one +ch10. A fit over both, r = 0.985: nose-up
tilt rate = −(cos h·ch10 + sin h·ch12), h the compass. The game's channels 10 and 12 turn with
the heading; the controller had read them as body rates, so facing backwards its tilt damping
pushed instead of damping (and earlier flips at other headings had the same cause in part). The
simulator had body rates, so no test could see it. The roll channel fits no single rotation as
cleanly (r ≈ 0.66; some headings the other sign), so the sensor chip no longer uses channels 10
and 12: it differentiates the direct tilt channels, the very angles it controls. The simulator
now turns channels 10 and 12 with the heading (pitch as fitted, roll by the orthogonal rotation),
and test 28 hovers and flies facing backwards; with the old sensor chip it flips. The bizjet's
chip got the same change.

Why the rear propellers looked still: the mixer had cut their collectives to the 0.01 floor while
the nose rose. Why the front ones turned before the up arrow is not in the log (the propellers'
speed is not logged): the motors' throttle and every collective were 0 until then.

## What the eleventh and twelfth flight logs showed

Both builds, with the propellers on their vector pivots and then (briefly) fixed to the frame,
flipped nose up on takeoff, and in both the front propellers spun faster than the rear ones. The
twelfth log made it plain: the mixer cut the front collectives to the 0.01 floor and raised the
rear ones to 0.2-0.3, and the nose rose faster and faster. Fitting the accelerations (mass 2982 kg,
arm 3.25 m) gives about 12 kN per propeller at collective 0.01, 10.5 kN at 0.11 and 8 kN at 0.25:
read at face value, on a Medium Electric Motor more collective gave *less* thrust: the motor
(2000 torque) bogging down against the blades' drag, which would also explain why the rear ones,
at the higher collective, turned slowly. On that reading every correction the tilt loop made
pushed the wrong way, the joints were not the cause, and the build went back to its vector
pivots.

The simulator could not show it: it set the shaft speed from the throttle alone, whatever the
load, and the thrust grew with the collective. It now integrates the shaft speed against the
motor's torque limit and the blades' drag (see "In the simulator"), fitted to this log; with the
old controller the copter there climbs away and tips over. The copter now runs Large Electric
Motors (five times the torque) at a fixed blade pitch and sets each propeller's thrust by its
motor's throttle, a monotonic control whatever the blades do. The tilt and height loops were
retuned for the motors' lag. Why the front propellers turned right after spawn, with every
throttle and collective at 0, is still not known.

## What the thirteenth flight log showed

The Large-motor build with thrust by throttle (session 20 of `_cargo`) flipped nose up the same
way. At throttle 0.68 on all four it barely left the ground (the simulator hovers it at 0.56).
As the nose rose the mixer cut the front throttles to the 0.12 floor and ran the rear ones at
1.0, and the nose went on rising, doubling about every 0.3 s. The body velocities confirm the
+z end rose. So the rear propellers give far less thrust than the front ones whatever they are
commanded, and the bog-down reading of the twelfth log does not explain it: the cause is still
open. `STATUS.md` lists what to check in game next.
