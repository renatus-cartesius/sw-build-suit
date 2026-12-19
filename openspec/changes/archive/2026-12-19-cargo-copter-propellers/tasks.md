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
- [ ] Fly again with `swb telemetry`; fit `prop_tau`, `prop_delay`; confirm the hover collective
- [ ] Check in game: vector sign, leg fold direction, propeller torque against the yaw loop
