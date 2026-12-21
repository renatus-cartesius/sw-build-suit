# Rescue Boat: status

## Done (2026-12-21)

Second version, after the user's review of the first: a more organic boat shape, two small
engines instead of the modular ones, better speed and handling, a closed cockpit with screens
and cameras, chips hidden in the hull, and rescue tools.

- Hull from `tools/hull.py`: a hard-chine planing hull of blocks and wedges with a narrowing,
  rising bow, a flat bottom and chamfered chines. Checked watertight by `tools/watertight.py`.
  1 t of keel ballast.
- Two Small Engines in a sealed engine room aft (`tools/engines.py`). Air and exhaust come up
  through the deck in enclosed pipes. Each engine has a 679 L tank, a generator, a clutch, and
  a reverse gearbox to a Small Propeller. Two rudders hang under a swim platform.
- Speed 13-14.5 m/s, up from 9-10 m/s. Steers with rudders plus differential thrust: about
  10°/s pulling away, and a tight circle at full ahead (test 15) without heeling over 15°.
- Closed wheelhouse: windows, a sliding door aft, a chamfered roof. Inside: the captain's seat,
  a chart screen (`Chart` chip), a telemetry screen (`Telemetry` chip), and bow and stern camera
  screens. Cameras, searchlight and beacon are on the roof.
- All chips, the GPS, the tilt sensors and the battery are inside the hull, under the floor.
- Rescue gear: 2 stretchers, 3 seats, 15 equipment slots, diving and scuba outfits, side
  ladders, and a swim platform with a ladder. See README.md.
- Game engine (site 15959,1,-6000): all 12 tests pass (14 rerun alone after its threshold was
  set to a direction check, see the test file).
- Simulator: 01 and 16 pass. The rest fail because the simulator does not model the Small
  Engine (docs/manual.md), and 05 also because of the compass.
- On the server as project `rescue_boat`.

## Known gaps

- TODO.md "simulator: no Small Engine": the simulator does not model old fixed engines
  (docs/manual.md). Every driving test is for the game engine.
- TODO.md "simulator Compass Sensor a quarter turn off the game": test 05 also fails for this.
- TODO.md "boat propellers ..." entries still apply to the simulator.
- The compass is on the wheelhouse console, not in the hull. Inside the hull it gave no
  reading in game (KNOWLEDGE.md 2026-12-21).

## What went wrong on the way (details in KNOWLEDGE.md, 2026-12-21)

- **Wedge leaks**: the first wedge hull flooded to the deck in game. Where the bottom stepped
  up towards the bow, wedges' open triangle sides faced the air inside. The engines then
  breathed water through their deck filters and only cranked. `tools/watertight.py` now finds
  such faces and the generator fills them. An Altimeter on deck and a Liquid Meter inside the
  hull showed the flooding; a constant `vehicle.y` at sea is the symptom.
- **Leaky pipes**: an enclosed pipe in the skin continued by open pipes lets water in. Shafts,
  air and exhaust are enclosed along their whole run.
- **Roll**: a deep 45° V floated on a narrow keel strip with the centre of mass high above it,
  and it lolled over. The bottom is now flat and wide; `tools/hydro.py` estimates its
  stability.
- **Turn reversal**: swinging the helm across rolled it up to 31°. Three fixes brought that
  down to 18°:
  - the governor no longer revs an engine behind an open clutch;
  - rudder travel is limited;
  - the rudders swing at a limited rate.
- **Rudder sign**: rudders hung upside down turn right on a positive input.
- **Ahead after astern**: with the clutch closing into a propeller the water still turned
  astern, both engines stalled (test 04). The clutch now backs off while the engine sags.

## Open issues (from the user's in-game review, 2026-12-21)

1. **Screens powered with the key.** The monitors' power should follow the key that switches
   the boat on (key 1, the Helm chip's `on` output, as the beacon does), so the displays come on
   only after the player turns the key. Today they are powered from the battery all the time.
2. **Cameras look up.** `bow_cam` (camera_med, `facing +z`) and `stern_cam` (camera_small,
   `facing -z`) on the roof show the sky, not ahead and astern. Find the camera's view axis in
   its definition (or the starter boat) and fix the orientation; add a test or a hand check.
3. **Left telemetry screen partly hidden.** The equipment blocks on the left wall of the
   cockpit (the rack at x = -3, z 2..4) cover part of `telemetry_screen` at (-2, 3, 5). Move
   the rack aft or the screen inboard.
4. **Autopilot and return home should avoid obstacles.** Today both steer straight at the
   goal and run onto any island or vessel in the way. Needs an obstacle sensor (radar, laser
   distance sensors, or the map's land data) and avoidance in the navigator.
5. **Route planning to typed coordinates.** The player enters the target coordinates, and the
   autopilot builds the most efficient route there around obstacles (waypoints, shown on the
   chart screen), then follows it. Builds on issue 4.

## Next

- Hand checks in the game: README.md "Check by hand".
- Measure fuel use and range on a long autopilot run (add `fluid_tank_large_1.tank_content` to
  a test).
- Optional: a filler port for the tanks (an open port leaks; needs a valve) and a hose locker.
- If the 18° heel in a helm reversal is too much: smaller rudders (`rudder_surface`) mounted
  shallower, or a lower "Rudder limit".
