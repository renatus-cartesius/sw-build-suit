# Port Crane

An all-electric wheeled manipulator for the game's shipping container
(`preset_vehicles_advanced/container.xml`: 11 x 11 x 29 voxels, 2.75 x 2.75 x 7.25 m,
1392 kg). A robotic arm on a slewing turret picks a container up by its roof with four Mag-Alls
and sets it down anywhere within about 6 m of the turret. No engine and no fuel: two large
batteries power the drive motors, the arm and the magnets. It builds without warnings, and
fourteen scenario tests pass in the simulator (`swb test`), including a full pick-and-place of a
container.

| file | |
| --- | --- |
| `src/port_crane.swbl` | vehicle: chassis, axle drives, wheels, cab, turret, arm, spreader, wiring |
| `mc/crane.swmc` | controller chip (6 x 6): ports and tunable properties |
| `lua/crane.lua` | controller logic: drive/arm modes, inverse kinematics, joint trim, slew control |
| `tests/*.toml` | scenario tests (below) |

```sh
swb test examples/port_crane            # run the tests locally (-v: every value, --trace: time series)
swb test --remote examples/port_crane   # push, build and test on the server
swb build --remote examples/port_crane  # game XML in out/; or download the build in the web UI
```

## Controls

The operator's seat is in the cab, front left. Hotkey 1 switches between **drive mode**
(at spawn) and **arm mode**.

| key | drive mode | arm mode |
| --- | --- | --- |
| W / S | forward / reverse (released: brakes) | reach out / in |
| A / D | steer | slew left / right |
| up / down arrows | | spreader up / down |
| left / right arrows | | turn the spreader (±90°) |
| 1 | arm mode (brakes on) | drive mode |
| 2 | magnets on / off | magnets on / off |
| 3 | park the arm | park the arm |

In arm mode the operator moves the **spreader**, not the joints: W/S set its reach (horizontal
distance from the turret axis), the arrows its height, and the chip works out the shoulder,
elbow and wrist angles that put it there, level. The arm starts in its build pose (4 m reach,
magnets 2.4 m above the deck); "park" moves it to 3 m reach, 4 m height, slewed to the front.

**Moving a container**: drive alongside it (it should lie parallel to the crane, its centre
about 4.25 m from the crane's centre line), switch to arm mode, slew towards it (a quarter
turn), lower the spreader onto the roof, magnets on, lift it at least 3.5 m above the deck,
swing it **over the rear** (over the front it hits the cab), lower, magnets off, lift clear.

## Layout

Front is +z, +x is the driver's right; 1 voxel = 0.25 m.

- **Chassis**: a 13 x 35 voxel deck (3.25 x 8.75 m) on four `wheel_advanced_9_sus` wheels
  (radius 1.05 m, 6 m wheelbase, 4 m track), suspension `stiffness_factor = 1` (stiff, so the
  crane does not lean under a load). A large battery under the deck.
- **Drive** (rear wheels): one Medium Electric Motor → two 3:1 modular gearboxes in a row
  (9:1; `gear_ratio_1/2 = 7`, motor side on RPS B, slow side RPS A) → pipe → a T between the
  rear wheels, which take power on their axle ends (as `preset_tractor` drives its motor
  axles); about 20 km/h. The first build had a Large motor per axle at 3:1, which spun the
  wheels at the slightest throttle in game. 540 kg of weight blocks under the deck replace
  the large motors' mass, which kept the wheels down with a container at full reach. The
  front wheels roll free and steer; the
  right-hand wheels are mirrored (`c_t = 2`) and get the opposite steering signal.
- **Turret**: a Large Turret Ring at the middle of the deck, driven at a rotational speed by
  the chip (a ramped P controller on the ring's own Current Rotation, so it turns to a set point
  and continues past a full turn). On it: a second large battery as counterweight behind the
  mast, and the mast.
- **Arm** (each segment its own body):

  | joint | parts | axis | segment |
  | --- | --- | --- | --- |
  | shoulder | 4 velocity pivots, gear ratio 8 | horizontal, 2 m above the deck | boom 3.5 m, built pointing up |
  | elbow | 4 velocity pivots, gear ratio 8 | horizontal | stick 4 m, built pointing forward (side arms from the outer pivots) |
  | wrist | 1 velocity pivot, gear ratio 8 | horizontal | keeps the spreader level |
  | spreader yaw | 1 velocity pivot, gear ratio 5 | vertical | spreader |

  The joints are electric **Velocity Pivots** (`multibody_velocity_pivot_a`). The first build
  used Robotic Pivots (Power): in game the arm folded under its own weight, as they take their
  force from an RPS shaft and had none. Pivots on one axis face each other in pairs, so each
  pair turns at opposite speeds.
- **Spreader**: a 21 x 9 voxel frame of weight blocks (a light spreader on a 1.4 t container
  sways and twists), long side along the container when the arm points sideways, with a
  Mag-All at each corner facing down: 5 x 2 m apart, inside the container's roof.

## Controller

- **Inverse kinematics**: from the spreader's reach `r` and magnet height `h` the script
  solves the two-link arm (shoulder → elbow 3.5 m, elbow → wrist 4 m, elbow up). The target is
  kept inside the arm's reach (1.5–7.2 m out, −1.5 to 7 m above the deck).
- **Joint servos**: a velocity pivot only turns at the speed it is given, so the chip closes
  the loop on each joint's own Current Rotation (turns): speed = "Joint gain" × (target −
  angle) + an integral (a quarter of the gain per second), limited to ±1. At rest the speed
  is 0 only at the target, so the arm holds its pose, and the integral takes up the sag under
  a container.
- **Level spreader**: the wrist's target is the measured shoulder and elbow angles' sum
  (elbow − shoulder in their own signs), not the computed one, so the spreader stays level
  while the boom and stick lag behind their targets under a load.
- **Slew**: the set point moves at "Slew speed" while A/D is held, at most 0.06 turns ahead of
  the ring (so releasing A/D stops the arm within a few degrees: no overshoot to press
  against); the turret's speed input follows `(set point − rotation) × Slew gain`, up to ±1
  and changing by at most 1 per second (a swinging
  container pushes the chassis).
- **Drive**: throttle = W/S × "Max throttle", ramped up at 0.5 per second (no wheelspin) and
  down at 2 per second; the brakes hold whenever W/S is
  released and always in arm mode.
- **Park**: hotkey 3 moves reach, height, slew and spreader yaw to the park pose; any arm input
  stops it.

Chip properties (the microcontroller's settings in game):

| property | default | |
| --- | --- | --- |
| Max throttle | 1 | motor throttle at full W (about 20 km/h in the simulator) |
| Reach speed | 0.8 | m/s |
| Lift speed | 0.6 | m/s |
| Slew speed | 0.07 | turns/s (the Large Turret Ring's top speed is about 0.08) |
| Park reach | 3 | m |
| Park height | 4 | m, magnets above the deck |
| Slew gain | 15 | turret speed input per turn of error |
| Joint gain | 24 | arm joint speed (pivot input) per turn of angle error; lower it if the arm oscillates, raise it if it sags (0 counts as unset) |

Outputs echoed for instruments and tests: `reach`, `height`, `slew_set`, `arm_mode`, `holding`
(Mag LF connected).

## Tests

| test | |
| --- | --- |
| `01_stands_still` | brakes hold, arm holds its build pose, no creep in 16 s |
| `02_drive`, `03_reverse` | above 25 km/h forward and in reverse; stops when W is released |
| `04_steer_right`, `04b_steer_left` | steering direction |
| `05_arm_mode` | arm mode brakes and moves the arm with W/S; drive mode again leaves the arm |
| `02b_no_wheelspin` | full W from a standstill: the rear wheels roll without slipping |
| `06_slew` | a quarter turn right and back to the set point |
| `07_lift_level` | the spreader goes straight down 1.2 m and up 3 m, level; spreader yaw |
| `08_pick_and_place` | picks a container on the right (all four magnets connect), lifts it, swings it half a turn over the rear, reaches out 0.5 m and sets it down on the left: upright, at rest, released; the crane moves less than 0.7 m |
| `09_park` | hotkey 3 reaches the park pose |
| `10_magnet_toggle` | magnets toggle; with nothing below they hold nothing |
| `11_reach_stability` | a container held out at 6 m reach: all four wheels stay on the ground |
| `12_arm_holds` | arm mode with no input: the arm holds its pose for 10 s (within 0.01 turns) and returns to it after reaching out and back |

The container is a loose 1392 kg box of the game container's size, placed by the test
(`[[object]]`).

## In the simulator

The simulator models the drive (electric motors on shafts, gearbox, wheels, brakes), the joints
(Bullet hinges with velocity motors: speed = input × the part's speed ÷ gear ratio, torque
from its `max_motor_force` × gear ratio), the Mag-Alls (a Mag-All switched on within 0.45 m of
a surface locks to it) and the container as a rigid box. Under a container the velocity
motors fall well short of their speed (Bullet does not converge on a heavy load at the end of
a chain of light bodies); the integral makes up for it, but the boom and stick lag: the
container tilts up to 10° while it is lifted and about 5° once it settles, the reach comes up
short (set a container down 0.5 m further out than it hangs, clear of the wheels), and the
vehicle leans about 1°. The torque and stiffness numbers are not calibrated against the game.

## Check in game

- **Arm holds** (confirmed in game): in arm mode with no input the arm stays in its pose. If
  it oscillates, lower "Joint gain"; if it is sluggish or sags, raise it.
- **Joint strength**: whether the shoulder and elbow (four velocity pivots each, gear ratio 8)
  hold a container at 4–6 m reach. If the boom sags, raise `gear_ratio` (slower, stronger) and
  "Joint gain" with it (the same gain turns a slower pivot slower).
- **Directions**: the first build had every arm axis mirrored in game; the simulator now turns
  joints the game's way (positive speed clockwise looking along the part's up) and the chip's
  signs follow: W reaches out, S in, D slews right, the up arrow lifts. If one axis is still
  mirrored, flip its target in
  `lua/crane.lua` (`s / TAU`, `-e / TAU`, `-Y`, or `T - ad`).
- **Drive**: no wheelspin pulling away at full W; about 20 km/h. If it is too slow, lower
  the gear reduction (one gearbox) and lower "Max throttle"; if the wheels still spin, lower
  "Max throttle".
- **Slew speed**: about 0.07 turns/s (15 s a turn), near the Large Turret Ring's top speed
  (its `max_motor_speed` 0.5, taken as rad/s after the first build turned a turn a minute at
  0.2 input). If the ring turns faster in game, raise "Slew speed".
- **Mag-Alls**: they must touch the container roof (between the corner castings) to attach;
  the "Connected" light of Mag LF is the `holding` output.
- **Steering direction**: as on the jeep, the left wheel gets `-steer`, the mirrored right one
  `steer`.
- **Wheels**: no game vehicle uses `wheel_advanced_9_sus`; check that the wheels sit at the
  axle T's ends and that the suspension is as stiff as intended.
- **Charging**: the batteries have no generator or charging port; charge them at the
  workbench, or add an electric connector if your port has a charging point.
