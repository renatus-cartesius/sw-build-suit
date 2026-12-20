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

### Game tick clock (`0x6e9190`)

A main loop iteration is not a game tick. The world update calls `0x6e9190`, which runs the
server update `0x702510` (one game tick: logic, addons, physics) only when the wall clock has
moved on, at most once per iteration:

```
now = ms_timer(); dt = 1000 / max(1, tickrate)      // tickrate at +0xce4c0: 60, dt = 16 ms
last = max(last, now - 2*dt)                         // last at +0xce568
if (now - last > dt) { server_update(); last += dt } // 0x6e93f3: cmp; jbe <no tick>
```

So without the pacing `Sleep` the loop spins but the game still ticks by the clock (17 to 42
ticks/s under Wine's coarse timer). In free and lockstep modes the agent replaces that `jbe`
(found by pattern) with a 6-byte nop, from the gate on the main thread, so every iteration is one
game tick and `step N` runs exactly N game ticks. Measured: 345 game ticks/s in an empty world,
about 335 with one 557-part vehicle (5.5× real time).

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

Each game tick advances the physics by a fixed 1/60 s, independent of the wall clock: a dropped
vehicle's height, sampled every tick, is identical to four decimals in realtime and lockstep runs
(second difference −0.047 m per 4 ticks, the game's gravity). Lockstep runs are deterministic and
valid accelerated simulation.

### Lua bridge

Lua 5.3 is linked in. Its API functions are found through the base library's static
`{name, function}` table: `luaB_pcall` leads to `lua_pcallk` (`0x9dde0`), `luaB_load` to
`lua_load` (`0x9dff0`), `lua_tolstring` (`0x9d110`) and the string reader (`0x9fea0`).
`lua_State`: top `+0x10`, current CallInfo `+0x20` (its function slot at `+0`).

Chunks must run inside an addon callback: outside one, `spawnVehicleSavefile` returns a vehicle
that never activates and `spawnAddonVehicle` crashes the server (the "current script" context is
unset). The agent detours the `getAddonIndex` binding (`0x50a680`; its first 18 bytes are
position-independent) and runs a pending request when the harness addon calls it from `onTick`.
The stack may move while a chunk runs, so the stack top is restored relative to `ci->func`.

Bindings read the operators object from their closure's first upvalue
(`index2addr(L, -1001001)`, a light or full userdata whose `+8` is the object).

### Vehicles, components and logic slots

```
vehicle id ─ ops+0x10 table ring (+0x30) ─ record (+4 id)
record +0xe0 → runtime, +8 → V
V +0x0      ring of bodies (8-byte pointers)
V +0x318…   typed rings of 16-byte entries {?, component}: seats +0x318, dials +0x360,
            tanks +0x378, batteries +0x390 (getVehicleComponents reads these)
body +0x398 ring of all components (blocks included); +0x3b0 functional components only
component   +0x18/+0x1c/+0x20 voxel position (as in the vehicle file), +0x28 body,
            +0xb8 ring of its logic slots
```

Logic slots are `c_vehicle_logic_slot_{input,output}_{bool,f32,composite,video,audio}` (0x38
bytes for f32/bool): value at `+0x18` (a float, or a byte for on/off); outputs keep the inputs
they feed in a ring at `+0x20`, and virtual slot 5 pushes the value into them (input slot
virtual `+0x58`/`+0x50` stores it). A component's virtual slot 118 fills its `+0xb8` ring, grouped
by kind; within a kind the order is the part definition's node order (a microcontroller adds its
nodes in its own order). So the k-th number output of a definition is the component's k-th
`output_f32` slot. Power, fluid and torque connections are not in this ring.

Dials keep their own copy of the shown value (`+0x148`), so `getVehicleDial` does not read the
logic network.

### Seats

`setVehicleSeat` stores the axis targets (`axis_input`, `+0x1568`, four floats); the seat update
(`0x2aeb40`) moves each output value (`+0x1548`) toward its target every tick:
`value += (target − value) · s²`, with `s` the per-axis sensitivity (`+0x1530`, the vehicle
file's `<axis_sensitivity x y z w>`). Without that element the sensitivity is 0.1, so an axis
moves 1% of the remaining way per tick: 45% after one second, 86% after three. The same update
serves a player's key input. Axes 1-4 are `axis_d`, `axis_w`, `axis_right` and `axis_up` of
`setVehicleSeat`.

Seat hotkeys 1-6 have a mode each, the seat element's `hotkey_0` … `hotkey_5` attributes:
`"1"` is a push button (on while held), absent or `"0"` toggles on every press. The game's own
seats save `hotkey_N="1"`; a vehicle file without them gets toggles. `swbl` writes `"1"` for all
six unless the source sets them, and the simulator honours both modes.

### Components by class

`comps <vehicle id>` prints each component as `;x y z class@address kind@slot…`: the class is the
component's RTTI name without `c_vehicle_component_` (for example `force_emitter`, `electric`),
the address its object. The game engine (`src/engine.rs`) uses it to watch internal fields that
have no logic output, such as a propeller's shaft speed.

### Propellers (`force_emitter`, tick `0x2a72f0`)

Aircraft propellers, helicopter rotors and ducted fans are `force_emitter` components on a power
(torque) network. Per tick, with `N` the network's shaft speed (rps), `p` the blade pitch,
`blades` the attribute `blade_count` (default 4) and the definition's `force_emitter_*` values:

```
p   = clamp(blade_pitch + collective, -1, 1)
      // blade_pitch: the integer attribute; absent → force_emitter_default_pitch
      // (1 for aircraft_propeller and main rotors, 0 for tail_rotor)
I   = 0.125 · blades · max_force / 1000          // 35 for 4 blades of 70 000
S0  = 0.9999 · N
v   = (wind − point velocity) · axis · sign(p)   // axial inflow, m/s
C   = (2 · S0 · rotation_speed · π · length · p · 0.75 + p · v) · blade_efficiency · blades · 0.32
x   = clamp(0.5 · C / I, −10, 10)
e   = (1 − 1 / (x² + 1)) · S0                    // speed the blades take from the network
thrust = e · I · 1500 · efficiency · sign(p)     // newtons along the axis
```

The propeller returns `S0 − e` to the network: the blades act as drag on the shaft, and thrust
follows the speed they absorb. For the aircraft propeller (rotation_speed 3, length 1.25,
blade_efficiency 0.02) a live read gave `e` = 0.08185 at p 0.5 and N 19.89, as the formula
predicts. The blades are a separate hinge body spinning on the shaft, so there is no steady
reaction torque on the frame. Watched fields: `+0x150` the shaft speed after the blades,
`+0x1e8` the network speed the tick started from, `+0x26c` the inflow.

A vehicle file that omits `blade_pitch` therefore flies its aircraft propellers at pitch 1 plus
the collective, always at full thrust. `swbl` writes `blade_pitch="0"` for every part whose
default pitch is not 0, unless the source sets it.

### Electric motors (class `electric`, update `0x367210`, case 0)

```
d = clamp((±20 − S) · |throttle|, ±2 · |throttle|)   // towards 20 rps in the throttle's direction;
                                                      // 0 if it would drive against the throttle
S = 0.995 · (S + f · d)
```

`f` is the electric supply factor (`0x256d10`): the share of the motors' demand the battery
network can deliver, about 0.758 in a normal state (the simulator's `motor_supply`). Motors on
one starved battery share it, which costs every one of them speed at once. The motor's inertia
on the shaft is its definition's `force_emitter_max_force`: Small 2, Medium 60, Large 250.
Fields: `+0x1e8` inertia, `+0x1ec` speed handed out, `+0x1f0` speed received, `+0x2a0` throttle,
`+0x2a4` speed.

### Shaft networks

Each power network sums its members' inertia and settles one speed per tick from their impulses.
A gearbox splits two networks; each side's total includes the other side's members reflected
through the ratio (Cargo Steady: motor side 95.2, propeller side 93.95). Torque moves through a
gearbox on alternate ticks, so the mean transfer rate is halved: the simulator doubles the
lumped inertia of a geared pair. Torque meters and gearboxes add no inertia. A torque meter's
`Torque` output did not change with load in our reading (the slot mapping may be wrong).

At full throttle a motor holds its shaft near 19.8 rps whatever the load (measured with Medium
motors through 1:1 gearboxes in Cargo Steady and on the prop rig), so a propeller's
thrust is set by the collective: about 17 kN · p² per aircraft propeller at 1:1.

### Addon HTTP

`server.httpGet` keeps one request in flight: a second request in the same tick, or requests
faster than the listener answers (free mode), are dropped. Telemetry for tests must be read
through the agent, not over HTTP.
