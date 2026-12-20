# Skylark flight checks

Use the island 27 runway at 15984,23.5,-3173 and the game command in README.md. Keep the departure path clear. Other test positions produced sudden changes in tilt and speed.

The suite simulator and the server simulator do not model propulsion from this fixed small diesel. The cold controls test runs on both. Taxi, climb and cruise tests require Stormworks and remain in the suite to preserve coverage.

The Lua tests exercise panel layout, page switching, partial power, fine adjustment and the cutout. The dedicated server cannot show the pilot view. Confirm sight lines in the cockpit. Landing and full-tank endurance remain untested.

All four game scenarios passed with three tanks. Total fuel was about 467 L before takeoff and 454 L after the 36 s flight. At 18 s, pitch was 15.1° and the map reported 503 m from the reference and 57 m left of its northbound course. The game host reported 59 m west of spawn. The two signals have different update times.

Pipe inspection confirmed the anchor, tank links, vent and diesel feed. Manual hose handling, filling from an external pump, sustained transfer through all three tanks and the map's in-cockpit appearance remain unverified. The Lua harness checks the reciprocal headings, cross-track sign, page cycling and airborne mark lockout.
