# Dockhand gait tests

Measured on flat ground in the game engine at 15984,23.5,-3173 with the shared game lock. The 14-second forward test passed. Compared with revision 108, travel increased from 3.35 to 8.33 m. Side drift fell from 0.29 to 0.13 m. Peak tilt rose from 4.81 to 8.31 degrees. Allow stopping room since it advanced another 1.21 m after the plant command. Reverse covered 3.04 m but the turn missed its lateral target (0.11 m against 0.20 m). The arm position checks and separate wrist trim scenario passed.

The simulator passes wrist trim. It misses some tilt, stopping and tracking targets in the forward, sustained and reverse scenarios. The local loaded scenario attached at four points and moved the 1392 kg container 7.28 m before release, compared with about 3.3 m previously. Lift pitch dropped from 18.5 to 11.4 degrees. Cargo tilt and clearance still fail the test. The game runner cannot spawn test objects (see TODO.md), so actual loaded walking and pickup need a manual check. Test on a clear apron before approaching stacks.

The 40-second game walk finished upright and stopped at 0.048 m/s. Forward travel was about 22.4 m with 5.5 m of lateral drift, missing the 24 m and 5 m targets. Heading assist cannot recover lateral displacement. Next tune steering response during the support phase, especially in reverse, and verify far-edge cargo clearance.
