# Rescue Boat

A twin-diesel rescue boat for career mode, with a GPS autopilot that routes over a stored water
chart, a radar and sonar lookout, and a closed wheelhouse. Full ahead is 13-14.5 m/s (about 27 kn).
Type a position from the map into two keypads and pick one of the charted routes. Another key
brings it back to where it was launched. The wheelhouse has a chart screen, a telemetry screen,
and bow and stern camera screens; the screens switch on with key 1. The boat
carries two stretchers, seats for three survivors, a rack of rescue equipment, diving and scuba
outfits, a searchlight, boarding ladders, and a swim platform.

- 13.5 m long, 3.75 m wide. Mass 3.9 t dry, 5.3 t with full tanks (2 x 679 L of diesel).
  2819 parts.
- Parts cost about $36,200 in career mode (`tools/cost.py`, from the game's part values; fuel
  extra). The four screens are $10,500 and the two stretchers $5,000 of that.
- Build: `swb build src/rescue_boat.swbl -o out`. Install: `swb install rescue_boat` on the game PC.
- Fill the two large fuel tanks at the workbench. They have no filler port.

## Controls (Captain's seat, in the wheelhouse)

| control | does |
| --- | --- |
| W / S | ahead / astern; how far you push sets the engine speed |
| A / D | turn left / right: rudders, plus up to 60 % difference between the engines |
| key 1 | engines on / off. A tap is enough: both start by themselves and idle with the clutches open. The beacon on the mast turns with them |
| key 2 | plan, confirm the highlighted route, or cancel while underway |
| key 3 | autopilot home: back to where the boat was a second after launch, by a charted route |
| key 4 | searchlight on / off (toggle) |
| key 5 | infrared on the bow camera (toggle) |
| key 6 | switch between routes A and B in preview |

**To sail**, start the engines with 1. Set both keypads and tap 2: the routes are ready within
about a second. When land lies between the boat and the goal there are usually two, one on each
side of it; NEXT shows the second, and 6 switches. Compare the plotted courses, distance, time
(minutes:seconds) and diesel required (litres). Tap 2 again to follow the displayed course. The
estimates update as the boat moves. Tap 2 underway to cancel. Key 3 plans the way home and takes
the first route that fits the fuel.

**Where it works**: anywhere at sea on any seed with the **Sea Chart addon** installed in the save
(`addon/README.md`): the addon plans on the whole world's coastline and the boat follows its
routes, however many legs. Without the addon the boat uses its built-in chart: seed 5103 from GPS
x -25.5 to -9.5 km and y -10.5 to +1.5 km, around Isle of Donkk (`charts/donkk5103.txt`). Both
come from the game's own map geometry. Routes keep at least 50 m from land and the shallowest
water band. A boat moored inside that margin, or a goal by a quay, connects to the nearest
charted water within 400 m by a straight leg.

- **NO WATER PATH** means no charted water connects both ends: the goal is ashore, off the chart,
  more than 400 m from charted water, or in another basin. The railway trestles north and east of
  Donkk count as walls, as in the game's own ocean pathfinding, so the water north-east of Donkk
  is a separate basin.
- **LOW FUEL** means neither candidate fits the reserve. Check both tanks.
- The radar and sonar lookout stop the boat for anything close ahead (another vessel, an
  uncharted wreck). Take the helm to go round it. W/S or A/D also cancels a preview.

- **Keypads "Target X" and "Target Y"** on the console, left: the target's GPS coordinates, as the
  map shows them (X east, Y north). Changing the goal stops automatic propulsion and starts a fresh preview.
- W/S or A/D pushed past 30 % hands control back to you (not within a second of engaging it).
- The autopilot slows down from 120 m out and stops within 25 m. If the boat then drifts more
  than 50 m from the target, it comes back.

## Screens

- **Chart** (3x3, middle): a north-up map centred on the boat, or halfway between the boat and
  the autopilot's goal while it is engaged. It zooms itself to fit the goal (0.5-40 km across).
  It shows the boat as a red arrow along its heading, home as a blue square, the planned route as
  yellow (A) or green (B) lines and waypoint circles, and an unconnected goal as a red circle.
  The bars show the current mode, route estimates and available controls.
- **Telemetry** (2x2, left): speed over ground (knots, from the GPS), heading, each engine's
  RPS (`--` when stopped), temperatures, litres in each tank, battery, the autopilot's distance
  and the searchlight. Readings turn red when an engine is down, a temperature passes 100 °C,
  a tank is below 20 L or the battery is below 20 %.
- **Bow camera** (2x2, right) and **stern camera** (2x2, on top right): the medium camera on the
  roof front looks ahead; the small camera on the roof back looks over the stern and the swim
  platform. Their view axis is the part's local +y; the `up` axis keeps the picture upright.

## Rescue equipment

- Foredeck: two stretchers (medical seats "Patient 1", "Patient 2"), boarding ladders on both
  sides.
- Stern: a swim platform at the waterline with a ladder up the transom.
- Wheelhouse, left rack beside the helm: defibrillator, fire extinguisher, rope and radio signal
  locator.
- Wheelhouse, right wall forward of the seats: two first aid kits, flare gun and flare; right side
  aft: binoculars, night vision binoculars, flashlight, strobe light, radio, two oxygen masks, a
  diving outfit and a scuba outfit. Three padded seats on the left.
- Roof: the radar, the searchlight (key 4), and the rotating beacon on a short mast. The sonar
  sits under the forward hull.

## Design

- **Hull** (`tools/hull.py`): a hard-chine planing hull of blocks and wedges. It has a flat
  bottom 2.75 m wide, chamfered chines, vertical sides, a bow that narrows in plan and rises
  (forefoot and sheer), and a transom. It is a hollow skin sealed round about 3300 voxels of
  air. In game a boat floats on the air sealed inside it.
  - `tools/watertight.py` checks the skin face by face, as the game does. A wedge whose open
    triangle side faces the air inside floods the hull; the generator fills such wedges.
  - Every pipe that crosses the skin is enclosed along its whole run, from the skin to what it
    feeds.
  - 1 t of weight blocks on the bottom amidships keep the centre of mass low.
  - `tools/hydro.py` estimates draft, trim and roll stability. Loaded: 0.2 m draft, level trim,
    metacentric height about 2 m.
- **Engines** (`tools/engines.py`): two Small Engines inside the hull aft, as in the game's
  starter boat. Each stands upside down with its ports on top.
  - Cooling: a radiator loop copied from `examples/skylark`.
  - Air and exhaust: pipes straight up through the deck to an air filter and an exhaust stack
    on deck.
  - Fuel: a line forward to a large tank (679 L).
  - Behind each engine: a Small Generator on a T (it charges the battery), a Clutch, and a
    Gearbox 1x1 (switch off 1:1 ahead, on 1:-1 astern). The shaft goes down through the bottom
    and aft under the hull to a Small Propeller (`blade_pitch = 1`) at x = ±0.75 m.
- **Rudders**: two Rudders hang under the swim platform in the propeller wash. They are mounted
  upside down, so a positive input turns the boat right.
- **Chips** (all inside the hull under the wheelhouse floor; only the compass sits on the
  console, see STATUS.md):
  - `Engine L` / `Engine R` (`lua/engine.lua`): start (crank up to 5 s, 2 s pause, retry),
    then a PI governor on engine speed. The speed setpoint rises with the demand only as far
    as the clutch has closed: an engine revved up behind an open clutch kicks the propeller
    when it bites. The clutch closes gradually while there is demand. It backs off while the
    engine sags below 60 % of its setpoint, for example when the propeller is still turning the
    other way after a reversal. It opens at once without demand, near a stall, or to change
    direction. The reverse gear changes only with the clutch open.
  - `Helm` (`lua/helm.lua`): engines on/off. It mixes throttle and steering (captain or
    autopilot) into two engine demands and the rudder angle, with a slew limit on the rudders.
    - **Trim guard**: bow rising past "Trim limit" cuts ahead power.
    - **Heel guard**: heeling past "Heel limit" eases helm, rudders and power.
  - `Navigator` (`lua/navigator.lua`): the autopilot on GPS and compass. A PI loop on the
    heading error with yaw damping. It steers to the planner's active waypoint while its
    distance and arrival outputs stay on the final goal. The throttle eases with distance and
    with heading error. It also outputs heading, home and goal for the screens.
  - `Planner` (`lua/planner.lua`): route planning over the stored chart. The chart is a
    100 m grid of 160 x 120 cells, run-length coded into the script. A* (8 directions, no
    corner cutting) runs 400 cells a tick, so a plan takes at most about 75 ticks. Waypoints
    come from the cell path: each leg runs as far as it stays in charted water (sampled every
    25 m), and a turn drops out when its neighbours see each other. Route B passes the land on
    the other side: a wall from the shore through route A's turn furthest from the straight
    line, out to the chart's edge, closes A's side for a second search. B is dropped when it is
    more than twice as long as A. Each route ends exactly at the goal; a reached waypoint drops
    off the chosen route. To Voyage each route goes as its waypoint count, its length from the
    boat and its next five waypoints.

    The chart comes from the game: `charts/tiles5103.json` lists the named tiles around Donkk
    (read on a seed 5103 server), and `python3 tools/build_chart.py extract` rasterises their
    `*_map_geometry.bin` (land and the shallowest water band) into `charts/donkk5103.txt`.
    Edit `tools/chart_planner.lua.tmpl`, then run `python3 tools/build_chart.py pack` to write the
    chip, and `lua tools/test_chart_planner.lua` to check it from this directory (named cases,
    1000 random pairs against the chart's own basins and the 50 m land raster).
  - `Link` (`lua/link.lua`): the Sea Chart addon's routes when it answers, else the built-in
    planner's. Its request goes out on the console dials "SC goal x", "SC goal y" and
    "SC request"; the addon streams the answer into the keypad "SC value" (a marker with the
    index, then the number: two keypads do not change on the same tick). The answer counts when
    it carries this goal. With no sign of the addon within a second, the built-in routes pass.
    The addon: `addon/README.md`, `tools/sea_chart.lua`, `tools/sea_chart_link.lua`;
    `lua tools/test_sea_link.lua` checks the two together.
  - `Lookout` and `Radar Decoder` (`lua/lookout.lua`, `lua/radar_decoder.lua`): the radar's
    closest target ahead and the sonar's range give a hazard level to the helm: proportional
    from 150 m, a hard stop inside 65 m (radar) or 40 m (sonar). `lua tools/test_lookout.lua`
    and `lua tools/test_safety.lua` check them.
  - `Voyage` (`lua/voyage.lua`): filters routes against both tanks. Each engine
    needs its own half of the estimate plus 25% margin and 10 L reserve.
    Preview assumes 12 m/s, five seconds per intermediate turn and six seconds
    for starting and stopping. Underway ETA uses smoothed GPS speed above 2 m/s.
    Fuel uses path length plus equivalent distance for turns and starting.
    Adjust the consumption property for your load and sea conditions.

    Keep watch. The chart knows the coast, not other vessels, buoys or wrecks; the lookout
    covers those ahead only.

  - `Chart` and `Telemetry` (`lua/chart.lua`, `lua/telemetry.lua`): the two screens.

### Chip properties (tunable in the game)

| chip | property | default | |
| --- | --- | --- | --- |
| Engine L/R | Idle RPS | 4 | |
| | Max RPS | 20 | engine speed at full demand; sets top speed |
| | Crank throttle | 0.4 | |
| | Clutch rate | 0.5 | per second |
| | Fan on temp | 80 | radiator fan |
| Helm | Steer share | 0.6 | engine difference at full helm |
| | Trim limit | 4 | degrees bow up |
| | Heel limit | 8 | degrees |
| | Rudder sign | 1 | -1 if D turns left |
| | Rudder limit | 0.6 | of full travel |
| | Rudder rate | 0.6 | full travel per second |
| Voyage | Litres per km | 65 | estimated combined diesel consumption |
| Navigator | Arrive radius | 25 | m |
| | Slow distance | 120 | m |
| | Min throttle | 0.3 | |
| | Heading gain | 6 | steer per turn of error |
| | Heading integral | 0.5 | |
| | Yaw damping | 3 | |
| | Compass offset | 0.25 | turns; the game's Compass Sensor reads -0.25 facing north |

## Tests and results

Game-engine runs use `--site 15959,1,-4300`. That is open sea 1.55 km south of island 27, within
the game's physics range of the island, and the boat heads north from there. Tests 05, 12 and 17
type the game's GPS coordinates of that site into the keypads, so they only work there.

```sh
swb test .                                                        # simulator
flock /tmp/swb-game-engine.lock swb test . --engine game --site 15959,1,-4300
```

| test | simulator | game engine |
| --- | --- | --- |
| 01 floats level | pass | pass |
| 02 key 1 starts / idles / stops both engines | fail (no Small Engine) | pass |
| 03 W: clutches close, engines run up | fail (no Small Engine) | pass |
| 04 S: reverse gear, then back to ahead | fail (no Small Engine) | pass |
| 05 steering and handover | fail (no Small Engine, compass) | pass |
| 10 full ahead > 6 m/s, level | fail (no Small Engine) | pass (12.5-14.5 m/s after 25 s) |
| 11 key 3: home, stops within 30 m | fail (no Small Engine) | pass |
| 12 keypad target 250 m away, stops within 30 m | fail (no Small Engine) | pass |
| 13 S drives it astern | fail (no Small Engine) | pass |
| 14 D turns right, A left | fail (no Small Engine) | pass (about 10°/s pulling away, heel up to 18°) |
| 15 full ahead + full helm, no roll-over | fail (no Small Engine) | pass |
| 16 rudders follow the helm, reverse astern | pass | pass |
| 17 built-in chart: basin refused, two routes round island_14, there by B and home | fail (no Small Engine) | pass |
| 18 Sea Chart addon: routes from the addon round island_14, there and home | fail (no addon) | pass (with the addon) |

The game engine decides. The simulator does not model the old Small Engine, and its Compass
Sensor is a quarter turn off the game's. See STATUS.md and TODO.md.

## Check by hand in the game

- Fill the tanks at the workbench, then start with key 1.
- The screens: they must be dark until key 1, then the chart's zoom, route and markers, the
  telemetry readings, both camera pictures and the bow camera's infrared on key 5. No test can
  see a screen.
- The searchlight (key 4), the beacon, the ladders and the swim platform (climbing aboard from
  the water), the stretchers, the seats and every equipment slot. None of these are tested.
- Range: test 11 used about 12 L in 15 s at 13 m/s combined. Check consumption under load.
- In waves: the tests ran in the test server's calm weather.
- Swinging the helm from hard over to hard over heels it up to 18° before it settles. If that is
  uncomfortable, lower "Rudder limit" or "Rudder rate".
