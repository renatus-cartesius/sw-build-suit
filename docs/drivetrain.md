# Drivetrain facts (pipes, gearboxes, wheels)

Found while building a 4WD car; see `swb inspect --pipes` and `crates/swbl/examples/pipestat.rs`.

## Pipes carry power and fluid

`trans_*` parts (Pipe Straight, Angle, T, Cross, Omni, and the enclosed variants) have no logic
nodes. Their surfaces have `trans_type = 1`; part nodes on surfaces are typed by the part:
`trans_type` 1 = power (engine RPS, gearbox RPS A/B, clutch, wheel, generator), 2 = fluid
(tanks, radiator, exhaust, engine fuel/air/coolant). The same pipe parts carry either; a
network should not join both kinds. Power and fluid travel by touching surfaces, never by
links (the game ignores power/fluid links; a few files still contain them).

The SWBL compiler accepts `wire a.rps -> b.rps` when the two nodes touch or share a pipe
network, and warns otherwise.

## Gear ratio indices

`torque_gearbox_2` and `torque_clutch` store `gear_ratio_1` / `gear_ratio_2` as an index into
the game's list (read from the order the executable builds its two dropdowns):

| index | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ratio | 1:-1 | 1:1 | 6:5 | 3:2 | 9:5 | 2:1 | 5:2 | 3:1 |

A new gearbox has 7 / 1 (3:1 and 1:1); the tutorial tractor uses 9:5 / 1:-1 for reverse.

## Where the catalog geometry is not the game's

Across the game's own vehicles, pipe-to-pipe joints follow the catalog surfaces (column-major
rotation; row-major is far worse). Some part nodes do not:

- Advanced wheels take power on the sides of their hub: in the tutorial tractor both wheels of
  an axle have the same rotation and are fed from a pipe between them, so one of them is fed
  on the side opposite to its catalog face.
- Gearboxes chained in the tractor sit 3 voxels apart with an empty voxel between them, and
  gearbox A shares a voxel with the engine's output; their real footprint differs from the
  editor voxels in the definition.

So `swb inspect --pipes` reports such ends as unconnected even in working vehicles. Safe way to
build a drivetrain: reuse the relative placement of a working game vehicle and change it only
by translation and by adding straight pipes (as `jeep` does with the tractor's layout).
