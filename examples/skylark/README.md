# Skylark

Single-seat high-wing trainer with fixed tricycle gear, 11.25 m span and 677 game mass units. A small diesel drives one nose propeller through a straight shaft. The battery powers starting, avionics, cooling and control surfaces. There is no alternator.

## Flying

Start on a flat runway with room to accelerate. Hold Up to start and advance throttle. Release it to hold power. Ease back with S for a climb. Use Down to reduce throttle. Zero throttle cuts the engine and applies the wheel brakes.

- W/S command nose down/up. Release for cruise trim. Pitch authority increases progressively toward full stick.
- A/D command bank. Release to level the wings.
- Left/right arrows control rudder and nosewheel steering. Steering sensitivity drops with speed. The nosewheel assists with runway heading until you give a pedal command or exceed 42 m/s. Some left drift remains.
- 3 toggles fine throttle. Up and Down adjust the lever by 5 percentage points per second in FINE and 25 in normal mode. Release to hold. THR shows the lever setting. At low settings the engine uses a 40% minimum below 4 RPS for starting, then at least 18% throttle while propeller pitch tracks the lever.
- 1 cuts power and locks the brakes. Press again to unlock before applying power.
- 2 cycles through the main panel, NAV/CTRL and the runway map. The second page shows X/Z coordinates (m), X/Z velocity (m/s), yaw rate and total angular speed (degrees/s), aileron, elevator, rudder and pedal commands (%), brake state and radiator temperature (°C). Values too wide for five characters display as #####.
- 4 saves the runway position and direction while stopped. Align the aircraft with the runway centreline before pressing it.

## Refuelling

Park with key 1. The orange hose locker and diesel anchor are together on the left side below the wing. Take the 20 m hose, connect the fuel station to the anchor and pump diesel from the station. Watch LTR on the main page for the combined contents of the three linked medium tanks. Stop the pump and disconnect and stow the hose before taxiing. The aircraft relies on the station for pumping.

## Runway map

The third page is north-up and automatically zooms to show the aircraft and saved runway. The first valid position below 1 m/s sets the reference. If you spawn in a hangar, use 4 at the threshold before takeoff. The reference lasts until overwritten or the controller restarts.

- The amber circle marks the saved point. The line extends the runway axis in both directions. RW shows both courses in degrees.
- The cyan arrow shows the aircraft and HDG shows its heading. Choose the course that points toward the threshold from your approach side.
- The bottom row shows horizontal distance and XTK in metres. Positive XTK is right of the first displayed course, negative is left. Aim for zero. Sides reverse when flying the reciprocal course.

The map provides lateral guidance only. It does not detect airports, terrain clearance or glide slope.

## Panel

The 96 × 64 monitor ahead of the pilot shows starting, running, off or parked status. The left column shows speed magnitude in km/h, altitude in metres, vertical speed in m/s, heading, pitch and bank in degrees. The right column shows engine RPM, engine temperature in Celsius, diesel litres, battery percentage, throttle percentage and propeller collective percentage. Red readings flag temperature above 90 °C, fuel below 10 L or battery below 20%. Speed comes from the physics sensor and includes vertical motion.

## Build and test from the repository root

```sh
target/release/swb build examples/skylark/src/skylark.swbl -o examples/skylark/out
target/release/swb test examples/skylark -f controls
(cd examples/skylark && lua tools/check_panel.lua && lua tools/check_throttle.lua)
flock /tmp/swb-game-engine.lock target/release/swb test examples/skylark --engine game --site 15984,23.5,-3173 -v
```

The generated vehicles/Skylark.xml includes the controller. See STATUS.md for test coverage.
