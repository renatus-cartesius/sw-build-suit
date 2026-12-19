# Cargo copter: vectored aircraft propellers and folding wheel gear

## Why

The fan build's thrust changed through its motors' spin-up (about 1 s lag, 0.2-0.5 s dead time),
which kept the attitude loop on the edge of stability in game. Aircraft Propellers have more
thrust and change it by collective. Another session had already swapped in propellers driven
from one motor through a transmission network, with the old fan gains: 20 of 25 tests failed.

## What changes

- Restore the last fan build (server revision 36, verified against flight logs 5 and 6), then
  replace its eight lift fans and four yaw fans with four Aircraft Propellers, each on its own
  Medium Electric Motor; the diesel only charges the battery.
- Thrust vectoring: every motor and propeller on a Robotic Pivot (axis along x); common tilt for
  forward push, differential tilt for yaw.
- Folding landing gear: four wheels on Robotic Hinges; taxiing by propeller tilt; settling onto
  a container by folding the legs.
- Mixer rewritten (PID with integral, collectives, servo targets, motor throttle); new gear chip;
  logger columns for collectives and tilts; tests 25-27; robustness tests on blade pitch.
- Simulator: propellers modelled by `prop_thrust_full`, `prop_tau`, `prop_delay` (instead of a
  7× fan); wheels on sub-bodies carry the whole vehicle's weight.

## Impact

- Specs: `vehicle-cargo-copter`, `simulator`, `game-facts` (unmeasured propellers).
- The propellers' thrust and response need a flight log before the gains can be trusted in game.
