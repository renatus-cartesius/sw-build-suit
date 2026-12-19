# Drivetrain facts (pipes, gearboxes, wheels)

What is known, and how sure. The first 4WD car built with the suite (`jeep`) failed in game; the
lessons from it are at the end. The rebuilt jeep uses a modular engine and modular gearboxes.

## Pipes carry power and fluid (sure)

`trans_*` parts (Pipe Straight, Angle, T, Cross, Omni, and the enclosed variants) have no logic
nodes. Their surfaces have `trans_type = 1`; part nodes on surfaces are typed by the part:
`trans_type` 1 = power (engine RPS, gearbox RPS A/B, clutch, wheel, generator), 2 = fluid
(tanks, radiator, exhaust, engine fuel/air/coolant). The same pipe parts carry either; a
network should not join both kinds. Power and fluid travel by touching surfaces, never by
links (the game ignores power/fluid links; a few files still contain them).

The SWBL compiler accepts `wire a.rps -> b.rps` when the two nodes touch or share a pipe
network, and warns otherwise. `swb inspect --pipes` lists every network and its ends.

**Treat an unconnected end as a real fault.** The jeep's gearboxes 3–5 were reported unconnected
and were: in game those gears did nothing.

## Deprecated parts (sure)

Bit `0x20000000` of a definition's `flags` marks parts the game no longer offers in the editor:
`torque_gearbox`, `torque_gearbox_2`, `turbine`, `gate_torque_add`, `gate_torque_multimeter`,
old radars and receivers, the rotors, winches, `water_hose`, `fluid_filter`, and a few more
(`swb catalog search` marks them). The compiler warns when one is used. Build new drivetrains
from the modular engine parts (`modular_engine_*`: crankshaft, cylinders, flywheel, clutch,
gearbox, starter), as the game's current `preset_tractor` and `preset_engines` do. The old
fixed engines (`aircraft_engine` = Medium Engine…) are not flagged but have little torque at low
RPS: the jeep stalled whenever a gear was engaged.

Look at the current presets (`game-data/.../preset_vehicles_advanced/`), not mission vehicles,
for reference layouts: many mission vehicles predate the modular engines.

## Gear ratio indices (likely)

`torque_gearbox_2` and `torque_clutch` store `gear_ratio_1` / `gear_ratio_2` as an index into
the game's list (read from the order the executable builds its two dropdowns):

| index | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ratio | 1:-1 | 1:1 | 6:5 | 3:2 | 9:5 | 2:1 | 5:2 | 3:1 |

Which way a ratio reduces, and which ratio the gear switch selects, is not verified in game.

## Wheels (likely)

- Advanced wheels (`wheel_advanced_*`) take power on the two ends of their axle, **local +x and
  -x**, not on the face their definition gives (-y). Across the game's vehicles, 75 powered
  wheels touch a transfer surface on a local x side and only incidental ones on y
  (`crates/swbl/examples/wheelside.rs`). The pipe networks (`swb inspect --pipes`, the compiler's
  wire check) model them that way.
- So the axle is local x: an unrotated wheel rolls along z. `preset_tractor` mounts both wheels
  of an axle unrotated at x = ±1 and feeds them from a pipe T between them. The first jeep used
  `facing -y up -x`, which turns the axle along the car; the wheels on one side did not appear.
- Their non-solid voxels (flag 2) do not mark the tyre's space: parts of the game's own vehicles
  sit in them. The tyre mesh (`component_wheel_5_m.mesh`) is a disc of radius 0.6 m.
- Still to check in game: where the tyre sits relative to the mount voxel.

## Electric motors (likely)

- `motor_small/medium/large` have one power node at local (0, -1 or -2, 0) facing local -y,
  plus Electric and Throttle. `preset_tractor` mounts `motor_small` `up -y` with its shaft face
  touching a pipe T between two wheels (diesel-electric: a generator feeds the motors).
- `max_motor_speed` is 10 rps for all three; `max_motor_force` 400 / 2000 / 10000. A 3:1 modular
  gearbox (`gear_ratio_1/2 = 7`, motor on RPS B) suits 1 m wheels (`examples/port_crane`).
- In the simulator a motor drives its shaft towards throttle × max speed with a torque of
  `max_motor_force` × `electric_motor_torque_scale` (0.5), scaled by |throttle| (at least 0.25),
  and only 2 % of it at throttle 0 (it coasts). Not calibrated against the game.
- A stopped vehicle needs its brakes: a motor at throttle 0 hardly holds it.

## Coordinates (sure)

The game's frame is left-handed: x east, y up, z north. Seated facing +z, **+x is the driver's
right**. (An earlier note here said left; that guess came from the jeep's missing wheels, whose
real cause was their rotation attribute, below.)

## No rotation is not the identity rotation (sure)

A component written without `r` has the game's default orientation for that part, which is not
always what `r="1,0,0,0,1,0,0,0,1"` gives. The game never writes `r` for upright advanced wheels
(226 of 226 in its files), and in `preset_engines` the left cylinders and lower-left manifolds of
an engine have no `r` while their neighbours have an explicit identity. Wheels written with an
explicit identity `r` did not appear in game; engine blocks turned inside out. SWBL keeps the
difference: `rot default` writes no `r`, and advanced wheels given no orientation get no `r`.
The decompiler writes `rot default` where a game file has no `r`.

## Default wheel orientation (sure)

An advanced wheel saved without `r` is not in the identity orientation: part (x, y, z) maps to
vehicle (-y, -z, x), and a mirrored wheel also flips x. With this, 154 links in the game's files
reach wheel steering and brake nodes (3 with the identity), the user's in-game steering links
land on the Steering node (wheel + (±3, -1, 0)), and the power face comes out on the axle's inner
end on both sides. `Component::effective_rot` applies it for the compiler, the pipe networks and
the simulator.

## Mirrored wheels (sure)

Right-hand wheels are saved with `t="2"` on `<c>` (103 of 107 right-hand upright wheels in the
game's files; no left-hand one): a mirrored wheel. Its steering input works the other way round,
so the two sides need opposite steering signals: in game a plain wheel turns left for +1, a
mirrored one right. In SWBL: `c_t = 2`.

## Microcontrollers (sure)

A microcontroller is at most 6 x 6. The game cuts a larger one down to 6 x 6, and ports beyond it
become inactive (the jeep's 7 x 4 chip lost `start` and `starter`). The compiler rejects larger
chips. Standalone chip files (`data/microprocessors/*.xml`) have the root `<microprocessor>` and
copies of every component after the group (`component_states`, `component_bridge_states`,
`group_states`); the build writes them that way.

## In the simulator

`swb_sim::drivetrain` simulates modular engines, shafts, gearboxes, clutches and advanced wheels
(see its module docs). Its numbers (`DriveParams`: torque per cylinder, friction, inertia,
clutch capacity, tyre grip, suspension) are a model to calibrate against in-game logs; the
gearbox ratio direction follows the convention above.

## Lessons from the jeep

1. Don't explain away checker warnings as "catalog geometry differs from the game": every one
   the jeep had was a real fault (unconnected gearboxes, wheels in the body). `allow overlaps` is
   for copying a game vehicle's known overlaps, not for silencing new ones.
2. Use current parts and a current preset as the reference.
3. Old engines need a fair throttle while cranking (0.08 was not enough to start the Medium
   Engine); give the starter a throttle of its own.
4. Drive it in the simulator with scenario tests before taking it to the game: they found a
   clutch that stalled the engine, a starter that never stopped, and gearing too tall to use.
