# Reverse-engineering notes for server64.exe

Goal: drive the game's own engine (the dedicated server) from the suite: lockstep ticks, simulation
without a connected player, and direct access to vehicle state, so that scenario tests run on the
real game physics.

**Nothing derived from the game is committed.** The repository is public. Disassembly, decompiled
code, dumps and the Ghidra project go to `out/gamehost/` (ignored by git). This file records only
offsets, structure layouts and descriptions of behaviour, needed for interoperability.

All addresses are RVAs (offsets from the image base) in **server v1.15.33** (PE timestamp
`6b21adec`). The agent finds its hook sites by byte pattern, so updates show up as a clear
"pattern not found" in `out/gamehost/work/swb_gamehost.log`, not as a crash.

## Tools

| tool | what it does |
| --- | --- |
| `index.py build` | disassembles all functions listed in `.pdata` (22,748) into `out/gamehost/re/index.pkl` (25 s) |
| `index.py str TEXT` | functions that reference strings containing TEXT |
| `index.py callers RVA\|DLL!name` | direct callers of a function or an import |
| `index.py func RVA` | disassembly of the function containing RVA |
| `index.py disp HEX…` | instructions with these displacements off a register (struct field users) |
| `index.py vtables [TEXT] [SLOT]` | vtables found through MSVC RTTI, with class names |
| `decompile.sh RVA…` | Ghidra decompilation into `out/gamehost/re/decomp/` |

`index.py` needs `capstone` and `pefile`. Ghidra 12.2 needs JDK 25; both live in `~/opt`. The
Ghidra project is created once (the analysis runs out of memory with an 8 GB heap):

```sh
JAVA_HOME=~/opt/jdk-25… GHIDRA_HEADLESS_MAXMEM=24G \
  ~/opt/ghidra_12.2_PUBLIC/support/analyzeHeadless out/gamehost/ghidra server64 \
    -import ~/.local/share/Steam/steamapps/common/Stormworks/server64.exe
```

## Findings

### Binary

Plain MSVC x64 console program, no packer or DRM, relocatable, about 1,690 RTTI class names. Imports
from `steam_api64.dll` only ten functions (SteamAPI_* and SteamInternal_*); the agent replaces that
DLL and forwards them to the original (`steam_api64_real.dll`).

### Main loop (`0x70a520`)

One large function runs the server: Steam callbacks, the world update (a virtual call at slot
`0x30` on the object at game state `+0x5d20`), then pacing:

```
now = ms_timer();                     // 0xd87d0, milliseconds
if (now - deadline < 16) Sleep(deadline - now + 16);
deadline += 16;                       // 16 ms a tick, about 64 ticks/s
```

and once a second the status block (`Tickrate`, `vehicles`, `tiles`). The tick gate redirects the
`ms_timer()` call at `0x70c52a` and flips the `jae` at `0x70c539`.

Unthrottled, an empty world runs at about 600 ticks/s; the cause of that ceiling is not yet known.

### Game state (`r13` in the main loop)

| offset | meaning |
| --- | --- |
| `+0x17dc0` | inactive vehicle count (status line) |
| `+0x1cad8` | active vehicle count (status line) |
| `+0x1e2d0` | ring of 0x270-byte records (`+0x1e2d8` capacity, `+0x1e2dc` head); the status line adds `+0x68` of two consecutive records as the loaded tile count |

### Addon Lua API

Registered from a `{name, function}` table built in `0x4f8260`. Each binding fetches the
`c_script_operators` object (151 virtual methods, vtable `0x9cf468`) and calls one of its methods.

`getVehicleSimulating` (`0x514910`) calls slot 26 (`0x5fe8f0`):

- vehicles are kept in a ring at `[ops+0x10]`: pointer array `+0x30`, capacity `+0x38`,
  head `+0x3c`, count `+0x40`; each vehicle record has its id at `+4`;
- the vehicle record's `+0xe0` points to its runtime (physics) object, null when unloaded;
- simulating means: that object exists, its state `+0x10 == 5`, its body list `+8` is non-null
  with a count `+0x10 > 0`, and its first byte is 0.

### Simulation without a player (solved: focus)

Two server functions decide what is "near a player"; both skip peer 0 (the dedicated server's own
peer, which has no character or network session):

- **Tile streaming** (`0x4e6820`, called from `0x61800a` and `0x702e1f`). Third argument: the peer
  container, with its peer ring at `+0x1c0` (array, then capacity `+8`, head `+0xc`, count
  `+0x10`). For every peer with id `+0x178 != 0`, state `+0x228 == 2` and `+0x190 != 0` it takes
  the position (`+0x40/+0x48/+0x50`, doubles), stores the tile `floor(x/1000 + 0.5)` at
  `+0x270/+0x274`, requests the 5×5 tiles within ±2 (`0x4d60c0` adds a tile) and keeps loaded
  tiles within ±3 of any such peer or of a simulating vehicle flagged at `+0x2a2`. Newly loaded
  tiles are announced to each peer's session (`+0x218`), into the outgoing event queue at
  session `+0x18` (`reveal_tile` events through `0x1afa30`, and two inline pushes).
- **Vehicle and object activation** (`0x533650`, called once, at `0x7031ac` in the server update
  `0x702510`, which also calls the tile streaming), with `0x534160`, `0x536c30` and the distance helper `0x53e220`: the squared
  distance from a point to the nearest peer with id `!= 0` and `+0x190 != 0`, or to a simulating
  vehicle flagged at `+0x46`.

The agent wraps both functions (`focus x y z`) and disguises peer 0 for the duration of each call
only: a temporary id, dummy character and session pointers, the focus position. Measured: 25
tiles load around the focus, vehicles and objects activate, an addon-spawned vehicle falls, lands
in the sea and floats.

### Physics time step

Each tick advances the physics by a fixed 1/60 s, independent of wall-clock pacing: a free fall
gives the same second difference (−0.68 to −0.69 m over 16 ticks, g ≈ 9.81 m/s² with air drag)
in realtime mode at 64 ticks/s and in free mode at 600 ticks/s. Free and lockstep runs are
therefore valid accelerated simulation.

### Addon HTTP

`server.httpGet` keeps one request in flight: a second request in the same tick, or requests
faster than the listener answers (free mode), are dropped. Telemetry for tests must be read
through the agent, not over HTTP.
