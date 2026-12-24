# KNOWLEDGE: findings from vehicle work

Agents append what they learn while building and testing vehicles: facts about the game and its
parts, measurements, experiment results, approaches that failed and why, process pitfalls. The
main agent checks each entry and moves verified facts into `openspec/specs/game-facts/spec.md`
or the `stormworks-build` skill, then marks it "Curated". Read the curated sources first; this
file holds what is newer.

Append only, in English, one entry per finding:

```
## <date> · <project> · <one-line finding>
- Fact: what is true, with numbers.
- Source: test and engine, CSV, flight log or in-game trial.
- Confidence: verified in game | simulator only | hypothesis.
- Use: what to do with it when building a vehicle.
```

## Entries

## 2026-12-20 · cargo_steady · lift stiffness limit
- Fact: Cargo Steady's lift loop oscillates vertically with "Lift P" 0.15 and above (hover
  height swings 3 m, propeller pitch 0.27-0.99) on the simulator; P 0.05, D 0.01, I 0.01 is calm
  (±0.4 m). Reading the vertical speed from the height change instead of the sensor did not help.
- Source: simulator sweeps of test 99 (diag hover) and 27.
- Confidence: simulator only.
- Use: start lift loops soft; the propeller thrust responds with pitch² and shaft speed.

## 2026-12-20 · cargo_steady · first ticks of a chip see the vehicle as airborne
- Fact: on the first tick after spawn the flight chip has not yet seen "landed", so a mixer that
  runs the propellers unless landed spins them at spawn; and the spawn drop changes the height
  the chip remembers as ground.
- Source: simulator, test 01; the fix passes test 01 and 08 on the game engine too.
- Confidence: simulator only (the fix is verified in game).
- Use: run the propellers only when lift is commanded (> 0), and take the ground height during
  the first half second as well as while landed.

## 2026-12-21 · Dockhand · shaping a tapered shell in SWBL
- Fact: `facing` maps local +Z and `up` maps local +Y. Local +X is up cross facing.
  The full faces of 02_wedge are +Z and -Y. Point facing into the core and up away
  from the supporting plate. Flip up to -y for a lower lip. For a longer taper,
  05_wedge_2 occupies its anchor and one cell opposite facing. Reserve both cells.
- Use: step the outline inward one cell per layer, fill the center, then slope the
  four edge strips. Stop each strip before the corner. With up +y, close each corner
  with 03_pyramid (triangular faces +X, -Y, +Z). For corners in (x,z) order
  (-,-), (-,+), (+,-), (+,+), use facing +z, +x, -x, -z respectively.
  Mirror the slope as well as the position. See the Dockhand roof at y=17.
  Keep seams between moving bodies open through the full joint sweep. A slope still
  occupies a cell. Avoid loop variable names x/y/z where axis literals are needed.
- Source: Stormworks ROM definitions for 02_wedge, 03_pyramid and 05_wedge_2,
  catalog surface mapping and examples/dockhand/src/dockhand.swbl.
- Confidence: definition geometry and compiled game spawn. Check seams visually in editor.

## 2026-12-21 · Dockhand · aft ladder
- Fact: the sailboat preset uses consecutive ladder_small blocks facing +y up -z
  on the stern, spaced one voxel apart vertically. Leave the approach at -Z clear.
- Source: imported Stormworks sailboat preset, rear ladder at z=-24.
- Confidence: preset orientation verified. Player traversal on Dockhand needs a manual check.

## 2026-12-21 · rescue_boat · a boat propeller needs blade_pitch 1, and pushes away from its RPS node
- Fact: a Small Propeller (`propeller`) with `blade_pitch="0"` gives no thrust in game. With
  `blade_pitch = 1`, placed `facing +y up -z` (its RPS node on the forward side, the starter
  boat's layout), a positive shaft speed pushes the boat forward. Two of them on Medium Electric
  Motors at throttle 1 drove a ~2 t block hull to 17 m/s in about 2 s.
- Source: rescue_boat probe on the game engine, site 15959,1,-3700 (open water 500 m south of
  island 27's runway; 15959,1,-3400 and 15959,1,-6000 left the vehicle frozen, so it was not
  simulated there).
- Confidence: verified in game (game engine).
- Use: set `blade_pitch = 1` on boat propellers; use site 15959,1,-3700 for boat tests.

## 2026-12-21 · rescue_boat · solid blocks hardly float in game; the simulator floats them fully
- Fact: on the game engine a solid raft of 1560 blocks (1.56 t) floats, the same raft grown to
  2540 hull blocks carrying 2 t of engines and ballast (4.6 t, ~2770 parts) sinks nose first at a
  steady 4.6 m/s. With every part buoyant alike, a solid part lifts only about 1.4-1.6 kg (full
  Archimedes for a 0.25 m voxel would be 15.6 kg). The simulator gives every part voxel full
  Archimedes buoyancy (`buoyancy_fill = 1`), so it floated the same boat 6 cm deep.
- Source: rescue_boat game-engine runs at sites 15959,1,-6000 and 15959,-3,-6000 (raft probe vs
  boat), 2026-12-21.
- Confidence: verified in game (game engine); the per-part figure is an estimate from two masses.
- Use: build boats with hollow, sealed hulls (the game's boats float on enclosed air); do not
  trust the simulator's draft for solid hulls.

## 2026-12-21 · rescue_boat · game-engine boat sites: water only where the site's tile is simulated
- Fact: at 15959,1,-6000 (open sea 2.8 km south of island 27's runway) a raft floats. Spawns at
  -3400/-3700 (shore of island 27) and 2-3 km north of it put the boat on sand or seabed slopes.
  A vehicle that sinks shows ~77-82 degrees nose-down tilt already at t = 0 of the first step.
- Source: rescue_boat probes on the game engine.
- Confidence: verified in game (game engine).
- Use: `--site 15959,1,-6000` for boat tests; it heads north (+z) towards island 27, ~2.5 km away.

## 2026-12-21 · rescue_boat · correction: sealed hulls do float at about full Archimedes in game
- Fact: corrects the "solid blocks hardly float" entry above. A hollow sealed box 15 x 9 x 50
  voxels floated high, and 1.2 t of ballast added inside hardly changed its height; the 4.6 t
  boats that "sank" had first capsized while spawning (tilt 100+ degrees at t = 0), so they say
  nothing about the lift of a solid part. What stands: a top-heavy boat on a small hull rolls over
  at spawn; a 3.75 m wide, 2.25 m deep sealed hull with two diesels on deck is stable.
- Source: rescue_boat probes, site 15959,1,-6000 (`examples/rescue_boat/tools/sealed.py` counts a
  build's sealed air).
- Confidence: verified in game (game engine) for the float; how solid parts float is still open.
- Use: build boats on hollow sealed hulls; check `vehicle.tilt` at t = 0 of a game run.

## 2026-12-21 · rescue_boat · the Compass Sensor reads -0.25 facing north in game
- Fact: a `compass_sensor` placed with no orientation (facing +z) on a boat facing north reads
  -0.25 in game (the simulator gives 0); heading clockwise from north = -reading - 0.25. The sign
  (left-positive) agrees. GPS Sensor: X east, Y = the game's z (north), as the simulator has it.
- Source: rescue_boat tests 11 and 12 on the game engine (autopilot steered 90 degrees left of its
  target until corrected; with the offset it stops 5 m from a keypad GPS target).
- Confidence: verified in game (game engine).
- Use: subtract 0.25 turn (a chip property) or verify a compass in game before trusting it.

## 2026-12-21 · rescue_boat · a wedge whose triangle side faces the air inside a hull floods it
- Fact: a hull skin of blocks and 02_wedges floods in game where a wedge's triangular side face
  borders an interior (air) voxel; this happens where a V-bottom steps up towards the bow. 18
  such faces flooded a 13.5 m hull to its deck. Water passes between two voxel faces unless one
  is full or both are triangles with the same solid corner. Making those wedges full blocks
  floated the bare hull with the deck 1.3 m above the water and 0 L inside.
- Source: rescue_boat game-engine runs at 15959,4,-6000 with an Altimeter (`altitude`, metres
  above sea level) on deck and a Liquid Meter (`water_measure`, `liquid_level`) on the bottom
  inside the hull; checker `examples/rescue_boat/tools/watertight.py`.
- Confidence: verified in game (game engine); the face rule is inferred from the fix.
- Use: check shaped hulls face by face, not by voxels; an altimeter and a liquid meter inside
  show at once whether a hull floods.

## 2026-12-21 · rescue_boat · a pipe through a hull must be enclosed along its whole run
- Fact: an enclosed pipe (trans_block_straight) in the skin continued by open pipes inside lets
  the sea through the pipe into the hull. Use enclosed pipes from the skin up to a point above
  the waterline (or the part they feed).
- Source: rescue_boat shafts through the bottom; the first version ran enclosed pipes from the
  bottom to the deck and floated.
- Confidence: hypothesis (it was fixed together with the wedge leaks above).
- Use: shafts, air intakes and exhausts through a hull: enclosed pipes for the whole run.

## 2026-12-21 · rescue_boat · a sunk or flooded boat is left asleep by the game-engine harness
- Fact: a boat that floats very low settles and falls asleep: vehicle.y, tilt and altimeters
  stay constant for the whole test, even when spawned 3 m higher. Small Engines whose air filter
  is under water crank (about 4.7 rps on the starter) and run down at any throttle. On the
  runway the same engines ran at once, which is a quick way to tell plumbing faults from
  flooding.
- Source: rescue_boat game-engine runs at 15959,1,-6000, 15959,4,-6000 and 15984,23.5,-3173.
- Confidence: verified in game (game engine).
- Use: a constant vehicle.y at sea means the boat is not floating properly; check for flooding.

## 2026-12-21 · rescue_boat · Small Engine at sea: about 14.8 m/s for a 5 t boat
- Fact: two Small Engines (engine, rps_limit 22, governed to 20 rps) driving two Small
  Propellers (blade_pitch 1) at 1:1 push the 13.5 m, ~5 t rescue boat (two full large tanks,
  679 L each) to 14.8 m/s in about 8 s. A Fluid Tank Large holds 679 L of diesel at spawn.
- Source: rescue_boat test 99_debug on the game engine, site 15959,1,-6000.
- Confidence: verified in game (game engine).
- Use: the old Small Engine is a simple, strong boat drive; the simulator does not model it.

## 2026-12-21 · rescue_boat · a Compass Sensor inside a sealed hull gave no reading
- Fact: a Compass Sensor (default orientation) on the floor of the sealed hull at (3,-2,2),
  powered and wired, read 0 and the game-engine harness found no output signal for it
  (`compass.compass_reading`: no signal). The GPS Sensor next to it worked. Moved onto the
  wheelhouse console it read -0.25 facing north as before.
- Source: rescue_boat tests 05 and 14 on the game engine, 2026-12-21.
- Confidence: verified in game (game engine); why (the enclosed hull, the spot) is unknown.
- Use: mount the compass where the crew can see it, not sealed inside a hull.

## 2026-12-21 · rescue_boat · a Rudder hung upside down (up -y) turns the nose right on positive input
- Fact: two Rudders placed `up -y` (hanging under a swim platform, in the propeller wash) turn
  the boat right for a positive Rotation input; game-facts says a positive input turns the nose
  left for the usual (upright) mounting. With them the 5 t rescue boat turns at about 22 degrees
  per second at 0.6 throttle.
- Source: rescue_boat test 14 on the game engine, compass trace.
- Confidence: verified in game (game engine).
- Use: check a rudder's sign for its mounting; keep the sign a chip property.

## 2026-12-21 · rescue_boat · camera view axis is local +y; `up` aims the view, `facing` sets image up
- Fact: `camera_med` and `camera_small` look along their part's local +y axis, not local +z
  (a camera mounted `facing +z` looked at the sky). In SBML, `up` maps the part's local +y and
  `facing` maps local +z (Rot::from_up_forward). With `up +z facing +y` the camera looks along
  the boat's forward +z with the image upright; `up -z facing +y` looks astern. The bow camera
  also had to move from x = 2 to x = 1 to clear the right laser sensor.
- Source: rescue_boat bow_cam and stern_cam in `src/rescue_boat.swbl`; compiled XML checked.
- Confidence: verified by part definition/mapping and compiled orientation; no test renders a
  camera picture.
- Use: mount cameras with their `up` along the desired view direction and `facing` up.

## 2026-12-21 · rescue_boat · a Laser Distance Sensor's Pivot composite is yaw channel 1, pitch channel 2
- Fact: on a `laser_distance_sensor`, composite channel 1 is yaw and saturates at +/-1 = +/-45
  degrees, channel 2 is pitch (+1 pitches the beam down 45 degrees, -1 up). Positive yaw turns
  the beam left relative to the boat: beam heading = boat heading - p*45 degrees. The sensor has
  an `active` input (wire key 1) and a `distance` output. On the boat, trim compensation
  `trim*8 - heel*8*sin(p*pi/4)` kept the beams level; an extra constant pitch offset was not
  needed.
- Source: rescue_boat laser probes and test 17 on the game engine, site 15959,1,-4300.
- Confidence: verified in game (game engine).
- Use: fan a single beam by ramping channel 1; compensate pitch for trim and heel.

## 2026-12-21 · rescue_boat · monitor power_switch is a bool wired from the key's `on`
- Fact: monitor_3/monitor_2 accept a bool `power_switch`; wiring the Helm chip's `on` output
  (key 1) to all four screens keeps their battery `electric` feed but keeps the displays dark
  until the key turns the boat on.
- Source: rescue_boat `src/rescue_boat.swbl`; `swb check` passes with the wiring.
- Confidence: verified by compiler/check; displays cannot be observed in a game test.
- Use: power screens from the switched key output, not straight from the battery.

## 2026-12-21 · rescue_boat · site 15959,1,-4300 is the game-engine boat site with island 27 in range
- Fact: corrects the earlier `--site 15959,1,-6000` entry. At -6000 the island is ~2.5 km north
  and the boat freezes around ~2.1 km from the fixed site/focus. Site 15959,1,-4300 is open
  water 1.55 km south of island 27, within physics range; the island's real collision is
  observable (grounding/tilt near 15834,-2796 and 15639,-2990). Ocean-floor queries do not
  reveal the collision reliably; the route planner uses laser scans on a 100 m grid.
- Source: rescue_boat tests 05, 12, 17 on the game engine, 2026-12-21.
- Confidence: verified in game (game engine).
- Use: run rescue_boat game tests with `--site 15959,1,-4300`; test 17 exercises the island.

## 2026-12-21 · rescue_boat · GPS Sensor has no terrain/water/land output; use the lasers for obstacles
- Fact: the game's `gps_sensor` definition (`game-data/Stormworks/rom/data/definitions/gps_sensor.xml`)
  outputs only X Coordinate, Y Coordinate and Electric. It cannot report whether a cell is water,
  land or an object. The rescue boat detects obstacles with its three roof `laser_distance_sensor`
  beams instead.
- Source: `gps_sensor.xml` definitions and the rescue_boat game tests, 2026-12-21.
- Confidence: verified from the game definition and in game.
- Use: do not look for terrain output on a GPS sensor; sweep lasers and build an occupancy map.

## 2026-12-21 · rescue_boat · three mounted lasers cover 270 degrees; hits must build a known-free map
- Fact: mounting the lasers `up -x`, `up +z` and `up +x` (all `facing +y`) gives left/forward/right
  beams; sweeping all three pivots yaw +/-45 degrees covers 270 degrees (a 90 degree blind sector
  astern). A horizontal hit marks a blocked 100 m cell; clearing rays mark 3x3-cell swaths free.
  Unknown cells must not be treated as traversable, or A* shortcuts through the interior of a
  partly scanned island. Waypoint reaching must compare true distance (30 m), not a squared-distance
  threshold with `sqrt`, or the boat drops waypoints hundreds of metres early.
- Source: rescue_boat test 17 on the game engine, site 15959,1,-4300; route traces.
- Confidence: verified in game (game engine).
- Use: route only over known-free cells (with a partial route to the nearest frontier while
  exploring), stop clear when the target cell is not free (e.g. on land), and replan on goal
  changes, new map data and route exhaustion.

## 2026-12-21 · rescue_boat · twin Small Engine cruise consumption
- Fact: combined tank readings dropped from 1355.55 L to 1343.87 L between seconds
  15 and 30 under full forward command, at about 13 m/s. This is roughly 60 L/km.
- Source: game test 11_return_home at 15959,1,-4300, telemetry.diesel and vehicle.speed.
- Confidence: verified in game (calm water, this hull and drivetrain).
- Use: Voyage defaults to 65 L/km before turn allowances and fuel reserves.

## 2026-12-21 · delegated rescue_boat · BUG-003: planner waypoint cap discards valid routes
- Fact: `plan()` in `examples/rescue_boat/tools/planner.lua` line 84 uses `return n==0 and r or {}`.
  When the waypoint simplification loop hits the `#r<6` cap, `n` is non-zero even though `r` has
  6 valid waypoints. The function discards them.
- Source: integration test `tools/test_chart.py` confirmed A* finds a 24-intermediate-point path
  from origin (15959,-4300) to goal 1 (16959,-2660), simplifies to 6 waypoints, then discards
  because `n=5`.
- Confidence: verified in simulator (Lua mock with actual chart data).
- Workaround: short routes (<6 simplification steps) work. Long routes requiring >1 intermediate
  waypoint are rejected.
- Fix idea: `return #r > 0 and r or {}` or check goal proximity on the last waypoint.

## 2026-12-21 · rescue_boat · tile map geometry is the game's coastline
- Fact: `rom/data/tiles/<tile>_map_geometry.bin` is a sequence of blocks, each `u16` vertex
  count, that many `3 x f32` vertices (x, 0, z in tile metres, -500..500), `u16` index count and
  `u16` triangle indices. The first 11 blocks are flat map layers: block 0 is land at sea level
  (island_33_tile_22 is 100 % block 0), block 1 and up are higher ground, blocks 7-10 are the
  shallow water bands growing outwards (7 the shallowest). Later blocks are 3-D and of another
  layout. Tile x and z map straight to GPS x and y at the tile centre; no axis flip.
- Source: all 196 sampled trees of `island_33_tile_22_instances.xml` lie inside blocks 0/1 as
  read; a mirrored reading misses up to 60. All 80 nodes of `server.pathfindOcean` paths around
  Isle of Donkk (seed 5103) fall in water of the 100 m chart made from blocks 0 and 7.
- Confidence: verified in game (game data and the game's ocean pathfinding).
- Use: a stored water chart for any area: `examples/rescue_boat/tools/build_chart.py extract`.

## 2026-12-21 · rescue_boat · seed 5103 around Isle of Donkk, and the game's ocean graph
- Fact: on seed 5103 every named tile from x -28 to -10 km and y -12 to +4 km sits on a 1000 m
  centre without rotation (`server.getTileTransform`); Isle of Donkk is island_33 tiles 03-33,
  "Isle Of Donkk" marker in tile 22 at (-20000, -4000). Ocean tiles answer `getTile` with an
  empty name. In addon Lua `getTileTransform` returns a flat 16-number matrix (translation in
  [13], [15]). `server.pathfindOcean` returns nodes on a 1 km grid (x.5 km) and stops at the last
  reachable node when the goal is cut off; it does not cross railway trestles (track tiles draw
  as thin land in map geometry): the water north-east of Donkk is cut off from the south basin.
- Source: tile scan and pathfindOcean between five basins on a seed 5103 dedicated server.
- Confidence: verified in game (game engine).
- Use: treat trestles as walls in charts; `examples/rescue_boat/charts/tiles5103.json`.

## 2026-12-21 · rescue_boat · railway trestle piers
- Fact: `track_straight_phys.phys` and `track_bridge_straight_phys.phys` reach the sea floor
  (y -55) only at piers about 6 m wide every 40 m; the deck is at about y 17.
- Source: vertices of the two physics meshes (header `phys`, u16, u16, u16 count, 3 x f32).
- Confidence: read from game data; passing under one is not tested.
- Use: a small boat could pass between piers; the planner still treats trestles as walls.

## 2026-12-21 · rescue_boat · addon to vehicle data exchange (v1.15.33)
- Fact: addon Lua has no `pcall` and no `server.getVehicleIDs`; each addon runs in its own Lua
  state (the swb harness cannot see another addon's globals). `server.getVehicleDial(vid, name)`
  returns `{value=, value2=}` exactly as the dial's input. `server.setVehicleKeypad(vid, name, v)`
  sets a keypad's output. Two keypads set in the same addon tick do not change on the same
  vehicle tick: a microcontroller reading index and value from two keypads pairs them wrongly.
  One keypad alternating a marker (-1e7 - index) and the number works.
- Source: rescue_boat Link chip and Sea Chart addon, game test 18 and probes on a seed 5103
  server (`server.getVehicleComponents` lists dials and keypads by name).
- Confidence: verified in game (game engine).
- Use: `examples/rescue_boat/tools/sea_chart_link.lua`, `lua/link.lua`.

## 2026-12-21 · rescue_boat · loose parts are dropped when the vehicle spawns
- Fact: two keypads and three dials placed under the floor where no block touched them were
  missing from the spawned vehicle (`getVehicleComponents` did not list them; the voxel count
  was 10 lower). On the console, against blocks, the same parts load. `swb check` passes both.
- Source: rescue_boat, seed 5103 server, swb_test.xml spawned with spawnVehicleSavefile.
- Confidence: verified in game (game engine); which contact a part needs is not pinned down.
- Use: mount parts against a block; check them with `getVehicleComponents` after spawning.
