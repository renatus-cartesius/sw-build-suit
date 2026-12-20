# Cargo Steady: status

## Done (2026-12-20)

- Flies on the game's propeller model: thrust by collective, motors at throttle 1, seat axis
  sensitivity 1, landing by height above the takeoff point.
- Simulator: 30 of 30 tests. Game engine: 01, 03, 04, 05, 06, 08, 09, 18, 28 and hover pass.
- On the server as project `cargo_steady` (revision 84, build 90).

## Known gaps (TODO.md)

- 07 yaw: the game turns about 20% slower ("game yaws about 20% slower than the simulator").
- 02 generator speed and 26 taxi differ in the game ("diesel generator speed and taxi differ").
- 25 gear: no Mag-All position on the game engine.
- Container tests (10-12, 27) and `sim`-parameter tests run on the simulator only.

## Next

- Fly a container pick-up by hand in the game (tests 10-12, 27 are simulator-only).
- When the simulator's yaw matches the game, retune "Yaw gain" so test 07 passes on both.
