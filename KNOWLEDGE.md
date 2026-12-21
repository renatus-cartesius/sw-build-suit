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
