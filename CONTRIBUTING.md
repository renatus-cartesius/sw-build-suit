# Contributing

Thanks for looking. This is a small project with one hard problem at its centre: the game is
closed, so everything the simulator knows about it is either read from the game's files or fitted
to observations. The most valuable contributions say what the game actually does.

## What helps most

- **Observations from the game.** A flight log (`swb telemetry`), a screenshot of a vehicle that
  behaves differently from its test, a part whose behaviour the simulator gets wrong. Say what you
  did and what you saw; numbers beat adjectives.
- **Examples.** A vehicle that is small, original, and ships with tests and a README that says
  what was driven in the game and what was only simulated.
- **Bug reports** with the SWBL or XML that triggers it.
- **Calibration**: better numbers for tyres, fans, engines, wings and jets, with the log they
  came from.

## Setup

```sh
cargo build --release
cargo test --workspace --release
```

Most tests need the part catalog, which is generated from your own copy of the game and is not
distributed (`swb catalog import "<Stormworks install dir>"`, see [catalog/README.md](catalog/README.md));
without it they skip themselves, so a green run without the catalog proves less. Run the example
projects' tests too: `swb test examples/jeep` (and the others).

## Rules for changes

- **No game files**: never commit anything from the game's install (XML, meshes, textures, the
  catalog, `game-data/`). Examples may copy a *cluster of parts* (an engine, say) from the game's
  presets, with the coordinates, and must say so in a comment.
- **English** in code, comments, docs, tests and commit messages.
- **A vehicle change comes with a test**; a simulator change comes with a test and, when it
  models something new, with a line in the manual saying what is modelled and what is only a
  guess. Keep guesses in `swb_sim::Params` with their units, not in the code.
- **Warnings are errors in spirit**: an example must build without compiler warnings (the one
  exception, a known overlap copied from the game, carries `allow overlaps` and a comment).
- Keep the diff focused; match the style of the code around it.

## Reporting what the simulator gets wrong

The simulator is a model. If a vehicle that passes its tests misbehaves in the game, that is not
a bug in you: open an issue with the vehicle, what the game did, and if you can the telemetry
(`swb telemetry`). It is how the cargo copter's controllers were fixed.
