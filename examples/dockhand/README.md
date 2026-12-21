# Dockhand biped

A single-pilot industrial power loader with an upright torso, open roll cage, backpack battery and rear access ladder. Each leg has powered hip, knee and ankle joints above a tapered 5 × 11 sole. Two shoulder drives swing the arms, with paired magnets on each powered wrist.

## Pilot guide

- Board from behind. W/S walks forward or backward. A/D steers by changing relative stride. Release the controls or hold 2 to plant both boots.
- Approach the **long side** of a standard Stormworks container on level ground. The 7.25 m length runs across the pilot's view. The preset is 2.75 m high and deep and weighs 1392 kg.
- Raise both arms with Up. Align both yellow grippers across the roof using external view. Stop and lower with Down until the pads touch. With W/S neutral and forward speed below 0.35 m/s in magnitude, tap 1. The right lamp shows magnet power. The left confirms four contacts. A partial grip inhibits walking.
- Raise slowly. The wrists counter-rotate with shoulder travel. Use short Left/Right arrow inputs to adjust pitch. Trim holds after release. Watch both lower edges of the load. Lower it again if an edge drags.
- Set down before tapping 1 to release. The speed interlock does not detect ground contact. Lift the arms clear before backing away.

## Walking and balance

At full forward input each leg completes a cycle every 60 ticks (1 second) after a gradual start. The timed forward gait uses paired leg groups inspired by the MU-05 Talos controller. Each side spends 54% of a cycle supporting and 46% swinging. That gives two short intervals of shared support. The supporting knee straightens slightly near the ends of the step to reduce vertical bobbing. The opposite knee flexes for foot clearance. Each ankle counters the combined hip and knee angle to keep its sole level. Reverse retains a shorter stride and a 112-tick cycle for positioning.

Hold W to walk straight. Once you release A/D the controller remembers the new compass heading and adjusts the relative stride lengths for drift above about 1.4 degrees. A filtered estimate of yaw rate damps course corrections. Steering input takes priority. The compass controls heading only, so allow room for sideways drift. After a second in neutral the controller eases joint drive to reduce rocking. Release W before the destination and use 2 to plant the boots.

With all four magnets connected, the forward cycle lengthens to 80 ticks, the leg servos soften, step commands are scaled to 70% and the shoulder lift limit drops from 0.065 to 0.040 turns to carry the container lower. Check the far edge of the load before stepping. This reduces pitch at the expense of ground clearance.

Release W/S and hold A or D for a pivot turn. This uses opposite strides with separate left and right timing, more knee lift and a mirrored first step. Leave space around the grippers. Hold 2 to stop stepping.

## Cockpit and shell

Two opposed overhead pivots drive pitch. A third drives roll. Separate cab and chassis tilt sensors feed the damping loop even while the boots are planted. Heading follows the chassis and vertical motion reaches the seat. The rear ladder has 23 contiguous rungs up to a fixed landing. Board with both feet planted.

For the tapered panels, see the SWBL canopy at y=17 and the shoulder corners at y=10. Leave an inset core and point the wedge high edges toward it. End each edge strip one cell before a pyramid. The four corners need four orientations. See the Dockhand entry in the repository KNOWLEDGE.md for the rotation table.

## Prototype limits

Loaded walking is experimental. See STATUS.md for measured tilt and travel. Tune stride and knee lift in lua/gait.lua and arm limits in lua/loader.lua. There are no editor tunables. Run task test:project P=dockhand from the repository root. Foot friction and loaded motion differ between the simulator and game. Check ladder access, actual roof capture and loaded balance on a clear apron.

Run `lua tools/check_walk.lua` inside examples/dockhand to check compass wraparound, manual steering priority, partial grip inhibition, shorter loaded steps, planting, alternating knee flexion and level ankle targets.

Use `python3 tools/measure_walk.py out/finalgame/drive.csv` with the CSV from a game drive run to compare chassis and cab angles. The sprint test records the outstanding 50 km/h target.
