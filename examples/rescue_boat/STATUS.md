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
  screens. The screens switch on with key 1. Cameras, radar, searchlight and beacon are on the
  roof; the sonar is under the forward hull.
- All chips, the GPS, the tilt sensors and the battery are inside the hull, under the floor.
- Rescue gear: 2 stretchers, 3 seats, 15 equipment slots, diving and scuba outfits, side
  ladders, and a swim platform with a ladder. See README.md.
- Autopilot on a stored chart (third version, after the user's review: the laser survey could
  not see behind islands, so the boat often had no route and did nothing). `Planner` routes over
  `charts/donkk5103.txt`, a 100 m water chart of seed 5103 around Isle of Donkk made from the
  game's own map geometry (`tools/build_chart.py`). Key 2 plans: up to two routes, one each side
  of the land in the way, each with distance, time and diesel; key 6 switches, key 2 again goes.
  Goals ashore, off the chart or in another basin get NO WATER PATH; Voyage drops a route the
  fuel cannot cover. Radar and sonar (`Lookout`) stop the boat for anything close ahead.
- `lua tools/test_chart_planner.lua`: named cases and 1000 random pairs, checked against the
  chart's basins and the 50 m land raster (2511 checks pass).
- Sea Chart addon (`addon/`): plans on the whole world's coastline, any seed, routes of any
  length; the `Link` chip takes its routes and falls back to the built-in chart without it.
  Game test 18 passes with the addon installed (`tools/game5103.py`, `sea_chart=True`).
  `lua tools/test_sea_link.lua` checks addon and chip together on a mock of seed 5103.
- Voyage gets each route as count, length and the next five waypoints, so long routes work;
  the built-in planner no longer refuses routes of more than six legs.
- Game engine on seed 5103 through `tools/game5103.py` (an isolated server; TODO.md):
  05, 11, 12 at -17500,1,-7000; 17, 18 at -16900,1,-7000. All pass.
- Simulator: 01 and 16 pass. The other scenarios fail. The simulator lacks the Small
  Engine (docs/manual.md), and its spawn point is not on the chart. Use the game engine.
- On the server as project `rescue_boat`.

## Known gaps

- Scenario controls omit the seat trigger (TODO.md). Key 2 confirms the preview instead.
- Without the addon the chart covers seed 5103 near Isle of Donkk only (x -25.5..-9.5 km,
  y -10.5..+1.5 km).
- The chart knows land and the shallowest water band, not depths; routes keep 50 m off them.
- Game tests stay within about 1.7 km of the site: the game host does not follow the vehicle
  (TODO.md). Long addon routes are checked on the host only (`tools/test_sea_link.lua`).
- The addon must be enabled when a save is created.
- The lookout is checked outside the game only; whether the radar sees piers or wrecks is open.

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

## Fixed from the second in-game review (2026-12-21)

1. **Screens powered with the key.** All four monitors now take their power from the Helm chip's
   `on` output (key 1), like the beacon. Their video and battery feeds are unchanged.
2. **Cameras looked up.** A camera's view axis is its local +y. `bow_cam` is mounted `up +z
   facing +y` and `stern_cam` `up -z facing +y`, so the pictures look ahead and astern upright.
   Also moved the bow camera to x = 1 to clear a laser sensor. Hand check only; no test reads a
   camera picture.
3. **Telemetry screen unobstructed.** The first aid kits, flare gun and flare moved from the
   left wall to the right wall forward of the seats; the left rack keeps the other four items and
   `swb check` reports no overlap at the telemetry screen.
4. **Obstacle avoidance.** Four roof lasers scan a full circle in about nine seconds.
   The planner excludes detected obstacles and rejects incomplete paths. It can repair
   blocked legs while sailing. Laser coverage cannot establish water depth.
5. **Route selection.** The chart shows one eligible route at a time with up to six
   waypoints, distance, remaining time and fuel. Key 6 switches alternatives. Key 2
   confirms the selection. Home prefers a previously completed stop when possible.

## Next

- Hand checks in the game: README.md "Check by hand".
- Measure fuel use and range on a long autopilot run (add `fluid_tank_large_1.tank_content` to
  a test).
- Optional: a filler port for the tanks (an open port leaks; needs a valve) and a hose locker.
- If the 18° heel in a helm reversal is too much: smaller rudders (`rudder_surface`) mounted
  shallower, or a lower "Rudder limit".