# Rescue Boat

A twin-diesel rescue boat for career mode, with a GPS autopilot and a closed wheelhouse. Full
ahead is 13-14.5 m/s (about 27 kn). Type a position from the map into two keypads and the autopilot
takes the boat there and stops. Another key brings it back to where it was launched. The
wheelhouse has a chart screen, a telemetry screen, and bow and stern camera screens. The boat
carries two stretchers, seats for three survivors, a rack of rescue equipment, diving and scuba
outfits, a searchlight, boarding ladders, and a swim platform.

- 13.5 m long, 3.75 m wide. Mass 3.9 t dry, 5.3 t with full tanks (2 x 679 L of diesel).
  2813 parts.
- Parts cost about $35,600 in career mode (`tools/cost.py`, from the game's part values; fuel
  extra). The four screens are $10,500 and the two stretchers $5,000 of that.
- Build: `swb build src/rescue_boat.swbl -o out`. Install: `swb install rescue_boat` on the game PC.
- Fill the two large fuel tanks at the workbench. They have no filler port.

## Controls (Captain's seat, in the wheelhouse)

| control | does |
| --- | --- |
| W / S | ahead / astern; how far you push sets the engine speed |
| A / D | turn left / right: rudders, plus up to 60 % difference between the engines |
| key 1 | engines on / off. A tap is enough: both start by themselves and idle with the clutches open. The beacon on the mast turns with them |
| key 2 | autopilot on / off, heading for the position on the keypads |
| key 3 | autopilot home: back to where the boat was a second after launch |
| key 4 | searchlight on / off (toggle) |
| key 5 | infrared on the bow camera (toggle) |

- **Keypads "Target X" and "Target Y"** on the console, left: the target's GPS coordinates, as the
  map shows them (X east, Y north). The autopilot follows changes under way.
- W/S or A/D pushed past 30 % hands control back to you (not within a second of engaging it).
- The autopilot slows down from 120 m out and stops within 25 m. If the boat then drifts more
  than 50 m from the target, it comes back.

## Screens

- **Chart** (3x3, middle): a north-up map centred on the boat, or halfway between the boat and
  the autopilot's goal while it is engaged. It zooms itself to fit the goal (0.5-40 km across).
  It shows the boat as a red arrow along its heading, home as a blue square, and the goal as a
  yellow circle with a line to it. The top bar shows MANUAL, GOTO or HOME with the distance, or
  HOLD once it has arrived. The bottom bar shows the heading and the zoom.
- **Telemetry** (2x2, left): speed over ground (knots, from the GPS), heading, each engine's
  RPS (`--` when stopped), temperatures, litres in each tank, battery, the autopilot's distance
  and the searchlight. Readings turn red when an engine is down, a temperature passes 100 °C,
  a tank is below 20 L or the battery is below 20 %.
- **Bow camera** (2x2, right) and **stern camera** (2x2, on top right): the medium camera on the
  roof front looks ahead; the small camera on the roof back looks over the stern and the swim
  platform.

## Rescue equipment

- Foredeck: two stretchers (medical seats "Patient 1", "Patient 2"), boarding ladders on both
  sides.
- Stern: a swim platform at the waterline with a ladder up the transom.
- Wheelhouse, left rack beside the helm: defibrillator, fire extinguisher, rope, radio signal
  locator, two first aid kits, flare gun and flare.
- Wheelhouse, right side aft: binoculars, night vision binoculars, flashlight, strobe light,
  radio, two oxygen masks, a diving outfit and a scuba outfit. Three padded seats on the left.
- Roof: searchlight (key 4), rotating beacon on a short mast.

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
    heading error with yaw damping. The throttle eases with distance and with heading error.
    It also outputs heading, home and goal for the screens.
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
| Navigator | Arrive radius | 25 | m |
| | Slow distance | 120 | m |
| | Min throttle | 0.3 | |
| | Heading gain | 6 | steer per turn of error |
| | Heading integral | 0.5 | |
| | Yaw damping | 3 | |
| | Compass offset | 0.25 | turns; the game's Compass Sensor reads -0.25 facing north |

## Tests and results

Game-engine runs use `--site 15959,1,-6000`. That is open sea 2.8 km south of island 27, and the
boat heads north from there. Tests 05 and 12 type the game's GPS coordinates of that site into
the keypads, so they only work there.

```sh
swb test .                                                        # simulator
flock /tmp/swb-game-engine.lock swb test . --engine game --site 15959,1,-6000
```

| test | simulator | game engine |
| --- | --- | --- |
| 01 floats level | pass | pass |
| 02 key 1 starts / idles / stops both engines | fail (no Small Engine) | pass |
| 03 W: clutches close, engines run up | fail (no Small Engine) | pass |
| 04 S: reverse gear, then back to ahead | fail (no Small Engine) | pass |
| 05 autopilot steers towards keypad target, hands back | fail (compass) | pass |
| 10 full ahead > 6 m/s, level | fail (no Small Engine) | pass (12.5-14.5 m/s after 25 s) |
| 11 key 3: home, stops within 30 m | fail (no Small Engine) | pass (9 m off) |
| 12 keypad target 250 m away, stops within 30 m | fail (no Small Engine) | pass (8 m off) |
| 13 S drives it astern | fail (no Small Engine) | pass |
| 14 D turns right, A left | fail (no Small Engine) | pass (about 10°/s pulling away, heel up to 18°) |
| 15 full ahead + full helm, no roll-over | fail (no Small Engine) | pass |
| 16 rudders follow the helm, reverse astern | pass | pass |

The game engine decides. The simulator does not model the old Small Engine, and its Compass
Sensor is a quarter turn off the game's. See STATUS.md and TODO.md.

## Check by hand in the game

- Fill the tanks at the workbench, then start with key 1.
- The screens: the chart's zoom and markers, the telemetry readings, both camera pictures and
  the bow camera's infrared on key 5. No test can see a screen.
- The searchlight (key 4), the beacon, the ladders and the swim platform (climbing aboard from
  the water), the stretchers, the seats and every equipment slot. None of these are tested.
- Range: fuel use at speed has not been measured (idle uses about 0.005 L/s per engine).
- In waves: the tests ran in the test server's calm weather.
- Swinging the helm from hard over to hard over heels it up to 18° before it settles. If that is
  uncomfortable, lower "Rudder limit" or "Rudder rate".
