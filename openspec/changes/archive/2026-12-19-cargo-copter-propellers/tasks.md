# Tasks

- [x] Recover the fan build from the server's revision history (revision 36)
- [x] Review the other session's suite changes (build stamping kept; collective model replaced)
- [x] Propeller model in the simulator (`prop_*` parameters, `<part>.pitch`)
- [x] Wheels on sub-bodies carry the vehicle (port crane threshold adjusted for the arm's weight)
- [x] Vehicle: propellers on vector pivots, folding wheel legs, mirrored right wheels
- [x] Mixer and gear chips, logger columns
- [x] Tests: names, gear steps in container tests, blade-pitch robustness, tests 25-27
- [x] README, manual, OpenSpec
- [x] First game flight (log 7): taxiing on the propellers lifted off and flipped; thrust fitted
      to 70 kN, "Collective scale" added, ground drive on wheel motors, assisted leg folding,
      A/D and left/right arrows swapped
- [x] Second game flight (log 8): only the front propellers lifted, it flipped nose up; the
      Robotic Pivots (Power) and Hinges need an RPS shaft. Vector servos and magnet arms are now
      Velocity Pivots with chip angle loops, the wheels fixed, the legs and folding assist gone
- [ ] Fly again with `swb telemetry`; fit `prop_tau`, `prop_delay`; confirm the hover collective
- [ ] Check in game: all four propellers upright at spawn, vector sign, magnet arm direction,
      propeller torque against the yaw loop
