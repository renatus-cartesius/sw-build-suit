# Jeep

Four-wheel-drive car on a modular 1x1 engine: five gears plus reverse, a 2:1 final drive,
automatic clutch, starter, idle governor and rev limiter. No deprecated parts; builds without
warnings; nine scenario tests pass in the simulator (`swb test`).

| file | |
| --- | --- |
| `src/jeep.swbl` | vehicle: body, cabin, engine, gearboxes, shaft, wheels, wiring |
| `mc/drivetrain.swmc` | controller microcontroller (6 x 5): ports and tunable properties |
| `mc/dashboard.swmc`, `lua/dashboard.lua` | instrument display chip (4 x 2) |
| `lua/drivetrain.lua` | controller logic (under the game's 4096-character limit) |
| `tests/*.toml` | scenario tests: start, idle, rev limit, gears, brakes, reverse, steering, lights, smooth clutch, instruments, coasting without the pedal |

```sh
swb test examples/jeep            # run the tests locally (-v: every value, --trace: time series)
swb test --remote examples/jeep   # push, build and test on the server
swb build --remote examples/jeep  # game XML in out/; or download the build archive in the web UI
```

## Driving

| key | |
| --- | --- |
| W / S | throttle / brake (in reverse: S drives, W brakes) |
| A / D | steer |
| 1 / 2 | shift up / down (R, N, 1–5) |
| 3 | starter: a tap is enough, it cranks until the engine runs (at most 5 s) |
| 4 | handbrake (on at spawn) |
| 5 | lights |

**Fuel**: the Fluid Port named "Fuel" on the right flank, just behind the front wheel, is the
filler: connect a fuel station's hose there (or fill at the workbench). It joins both tanks —
the engine's medium tank and a large tank under the cargo bed (about 4× its volume) — and the
engine's fuel manifold in one pipe network. Fill the cooling loop with water at the
workbench.

**Tools**: equipment racks in the cargo bed hold a fire extinguisher, first aid kit,
flashlight, rope and welding torch; they are powered from the battery, so electric tools charge.

## Controller

- **Starter**: a press (or a hotkey that latches on) starts cranking with "Crank throttle";
  the starter stops as soon as the engine runs. The engine is off until started.
- **Idle governor**: a PI controller holds "Idle RPS" with the pedal released.
- **Rev limiter**: throttle is cut from "Max RPS" − 2.5.
- **Clutch**: a PID on engine speed while pulling away: it holds the engine near "Launch RPS"
  (up to 1.6 × that with the pedal floored; the throttle is held back so the engine does not
  race), and the P term lets go at once when the engine sags. Once the road speed (linear speed
  sensor) turns the gearbox at engine speed it ramps fully closed at "Clutch rate" per second.
  It opens while braking, shifting (1/3 s), in neutral, with the pedal released at low speed
  (gearbox slower than "Launch RPS": the jeep does not drive on by itself), and at once below
  90 % of idle. Released at speed it stays closed (engine braking) until the speed drops.
  Tune with "Clutch P/I/D" if it grabs or slips too long in game.
- **Throttle** opens over 0.5 s at most; the idle governor only integrates while the engine runs
  (no overshoot after starting).
- **Steering**: two signals: `steer_l = -steer` for the left wheel and `steer_r = steer` for the
  mirrored right wheel (in game a plain wheel turns left for +1, a mirrored one right).
- **Display**: a 2x3 monitor above the dashboard, at eye level, drawn by the "Jeep Dash" chip:
  gear (R/N/1–5) and speed large, bars for engine RPS (amber near the limit, red at it) and
  clutch, fuel in litres from both tanks. Its "Max RPS" property scales the RPS bar.

Chip properties (the microcontroller's settings in game):

| property | default | |
| --- | --- | --- |
| Idle RPS | 5 | idle speed the governor holds |
| Max RPS | 18 | rev limit |
| Launch RPS | 8 | engine speed the slipping clutch holds when pulling away |
| Clutch rate | 0.6 | how fast the clutch closes once the wheels keep up, per second |
| Clutch P / I / D | 0.005 / 0.02 / 0 | clutch PID gains while pulling away |
| Crank throttle | 0.2 | throttle while the starter turns |
| Fuel ratio | 0.5 | fuel throttle = air throttle × ratio (`preset_engines` uses 0.5) |
| Wheel radius | 0.58 | m, for the clutch's road-speed estimate |

## Drivetrain

- **Engine**: the game's own 1x1 modular engine from `preset_engines` (five crankshaft blocks,
  20 cylinders, manifolds, flywheel, engine clutch, two starters, coolant pump and electric
  radiator, fuel tank with relief valve, exhaust without the catalytic converter), copied part for
  part and moved as one piece.
  An alternator sits on the drive belt in place of the third starter, as in `preset_tractor`.
- **Gearboxes**: five `modular_engine_gearbox_1x1` in a row behind the engine clutch. Switch on
  selects the second ratio:

  | box | off | on |
  | --- | --- | --- |
  | A | 3:2 | 1:1 |
  | B | 2:1 | 1:1 |
  | C | 2:1 | 1:1 |
  | R | 1:1 | 1:-1 |
  | final | 2:1 | 2:1 |

  | gear | A B C R | overall |
  | --- | --- | --- |
  | 1 | on off off off | 8 |
  | 2 | off off on off | 6 |
  | 3 | on off on off | 4 |
  | 4 | off on on off | 3 |
  | 5 | on on on off | 2 |
  | R | on off off on | 8 reversed |

- **Shaft and axles**: from the final drive down to y = -4, a T-piece splits it forward and
  back; a T-piece on each axle feeds both wheels on their axle ends. Four-wheel drive is
  permanent. `swb inspect --pipes` shows the path: engine clutch → gearboxes → 33 pipes → all
  four wheels.
- **Wheels**: written without a rotation (`r`), as the game saves upright wheels; the
  right-hand ones (+x) are mirrored (`c_t = 2`, the game's `t="2"`), and a mirrored wheel's
  steering works the other way round, hence two steering signals. `wheel_size = 2` as in the
  in-game fix; suspension `stiffness_factor = 0.3` (the game's default is 0.17); the front ones
  steer.
- **Engine blocks without a rotation**: the copied engine's left cylinders, lower-left
  manifolds and the exhaust elbow have no `r` in `preset_engines` (`rot default` in the source);
  an explicit identity rotation turns them inside out in game.

## In the simulator

The tests drive the jeep in swb's simulator: modular engine, shafts, gearboxes, clutch, wheels
with suspension and tyre friction. Its engine and tyre numbers are a model (see
`swb_sim::DriveParams`), not yet calibrated against the game: in the simulator the jeep reaches
about 24 km/h in 1st and about 50 km/h in 4th–5th, held back by Bullet's linear damping (the
game's `vehicle_linear_damping`).

## Check in game

- Gear order: if 1st turns out to be the fastest gear, the boxes reduce the other way round:
  swap `gear_ratio_1` and `gear_ratio_2` on A, B and C and change the gear table in the script.
- Steering direction: if A/D steer the wrong way, swap the signs in `output.setNumber(5, -steer)` and `output.setNumber(8, steer)`.
- The linear speed sensor measures along its local y (forward here); the script uses its
  absolute value, so its sign does not matter.
- Tune idle, bite and rev limit with the chip's properties rather than editing the script.
