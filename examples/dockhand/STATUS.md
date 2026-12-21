# Dockhand validation

Dockhand uses the alternating support pattern from the MU-05 Talos analysis. Its leg servos, compass correction and suspended pilot controls are specific to Dockhand. No Workshop sources are included.

## What to check in Stormworks

- Spawn on a flat apron with open space. Test both A and D from rest and with W held. The controller corrects heading, so sliding sideways can still leave the machine off course.
- Climb from aft to the top landing and try entering the seat with the feet planted. Rung spacing and orientation match the sailboat preset. The game runner has no player traversal test.
- Check both ends of a container during lift, travel and release. The game runner cannot place loose cargo. See the Dockhand entry in TODO.md. Manual trim is available on Left/Right.
- The suspended cab has pitch and roll control only. It follows turns and heave. The shell uses stepped sections, wedge strips and pyramid corners around solid supports. Devices, friction surfaces and parts of the frame retain flat faces.

## Measurements

Game tests use the shared lock and flat pavement at 15984,23.5,-3173. Each measurement describes one run. Small changes to mass and foot contact can change turning and drift. Revision 114 covered 10.35 m in 14 s and 26 m in 40 s. The leg-only 50 km/h goal requires 13.89 m/s. The sprint test keeps this as an unmet target.

The local cargo simulator reports four contacts and about 8 m of loaded travel before release, down from 10.36 m in revision 114. At the end of transport the load center is about 1.62 m high and cargo tilt is about 9°. Check clearance before moving. This fails the target of 1.8 m with less than 3° tilt. The shortened grippers improved clearance over the first long-leg prototype.

The separate pivot cycles produced about 68° left and 50° right in nine seconds on the game engine. Right tilt exceeded 15° near the end. The reverse steering test moved backward 3.54 m and exceeded the 6° tilt limit. The shoulders responded in both directions. Turn rates are sensitive to foot contact. Leave room for sideways movement.

In the 14-second W run, travel was 17.61 m (4.53 km/h average), with 1.17 m maximum lateral offset and 0.46 m left at the end. Chassis tilt peaked at 6.95°. The test missed the initial settling check at t=3 s (0.232 m/s). Walking and stopping assertions passed. The measured RMS pitch dropped from 2.69° on the chassis to 1.62° in the cab and RMS roll from 1.45° to 1.11°. Peak cab pitch still reached 6.78°. Reproduce with tools/measure_walk.py on the game drive CSV.

The Lua controller checks pass. The local simulator passes left turn and trim. Its other six scenarios still miss some targets. Keep the thresholds in place for future tuning.

In the 40-second game run Dockhand walked 45.15 m (4.06 km/h average), returned to within 0.01 turns of the initial heading and ended 2.19 m left. Offset peaked at 3.80 m. Tilt reached 22.49° before recovery, exceeding the 12° limit. The sprint test ended at 5.45 km/h. The machine is still a walking prototype. Use short unloaded runs on level ground.
