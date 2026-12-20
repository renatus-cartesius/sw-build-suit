# Running tests on the game's own engine

`swb test --engine game` runs a project's scenario tests in Stormworks itself: the game's dedicated
server (`server64.exe`) under Wine, ticked in lockstep by an agent DLL. The tests, conditions and
signal names are the same as on the simulator, so one suite checks both engines and the
differences show up as test results instead of manual flights.

```sh
swb test examples/cargo_steady --engine game --site 15959,23.5,-3173
swb test . --engine game --site 15959,23.5,-3173 -f 08_land --csv game_out   # one test, traced
swb test . -f 08_land --csv sim_out                                         # the same on the simulator
```

## Requirements

- Linux with Wine, and Stormworks installed through Steam (`STORMWORKS_DIR` overrides the default
  `~/.local/share/Steam/steamapps/common/Stormworks`).
- MinGW-w64 (`x86_64-w64-mingw32-gcc`) to build the agent DLL (`crates/swb-gamehost/dll`).
- Nothing from the game is copied into the repository: the work folder, the Wine prefix and the
  game's copies live in `out/gamehost/` (ignored by git).

## How a run goes

1. The CLI prepares `out/gamehost/work` (the server's files, the agent as `steam_api64.dll`, the
   harness addon from `crates/swb-gamehost/addon`), starts the server and connects to the agent
   on port 18800 (`--port`). It stops the server at the end. If an agent already answers on the
   port (for example one started with `crates/swb-gamehost/dev-run.sh`), that one is used.
2. For each test the compiled vehicle is written into the server's `data/vehicles`, spawned
   above `--site` (x,y,z in game metres; default: the start tile), and left to settle. Its
   seats, keypads, buttons and logic outputs are mapped to the simulator's control and signal
   names; `vehicle.x/y/z` are relative to the spawn point as in the simulator.
3. Steps run tick by tick: about 5.5 times real time for a 1,000-part vehicle.

`--site 15959,23.5,-3173` is the runway of island 27: flat, hard ground at a known height. Use
it for anything that lands or drives.

## Limits

- `[[object]]` test objects (containers) are not spawned yet: such tests fail with "test objects
  are not supported on the game engine yet".
- Tests with `sim = {...}` parameters fail on the game: those parameters change the simulator only.
- Signals the simulator computes but the game has no output for are missing (for example a
  Mag-All's position, `mag_lf.y`). Propellers also expose `<part>.rps` (shaft speed after the
  blades), `<part>.net_rps` and `<part>.inflow`, read from the game's memory.
- The game's world has weather, waves and tile streaming that the simulator does not; the test
  server's configuration (`crates/swb-gamehost/src/server.rs`) turns off damage and lightning and
  overrides wind, weather and time.

## Comparing the engines

`--csv DIR` writes every tick of the signals a test's conditions name (put a signal in an
`always` condition such as `x > -999` to trace it). Comparing a simulator CSV with a game CSV
of the same test is how the propeller, motor and seat models were fitted (`openspec/specs/
game-facts/spec.md`). How the agent works, and the game internals it relies on, are in
`crates/swb-gamehost/re/README.md`.
