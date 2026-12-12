# Microcontroller component types

The game saves each microcontroller component as `<c type="N">`. No public source documents the
numbers, so this table was **inferred from the 491 microcontrollers in the game's own files**:
structure (attributes, inputs, outputs), the signal kinds flowing in and out (propagated from
known sources), and context (labels of properties and ports around each component).
Tools: `crates/swb-vehicle/examples/mcinfer.rs`, `mcctx.rs`.

Confidence: **sure** = confirmed by a saved file whose behaviour is known (bird1) or by
unambiguous structure; **likely** = structure and context agree; **guess** = little evidence;
**unknown** = never seen in the game's files. One in-game microcontroller holding one of each
editor component would settle every row.

| type | component | inputs → outputs | data | confidence |
| --- | --- | --- | --- | --- |
| 0 | NOT | bool → bool | | likely |
| 1 | AND | bool, bool → bool | | likely |
| 2 | OR | bool, bool → bool | | likely |
| 3 | XOR | bool, bool → bool | | likely |
| 4 | NAND | bool, bool → bool | | likely |
| 5 | NOR | bool, bool → bool | | guess (unseen) |
| 6 | Add | number, number → number | | likely (`Fuel 1 + Fuel 2`) |
| 7 | Subtract | number, number → number | | guess (unseen) |
| 8 | Multiply | number, number → number | | likely (`× multiplier` props) |
| 9 | Divide | number, number → number | | guess (unseen) |
| 10 | Function (3 inputs) | x, y, z → number | `e` | sure |
| 11 | Clamp | number → number | `min`, `max` | sure |
| 12 | Threshold | number → bool | `min`, `max` | likely |
| 14 | Numerical Inverter | number → number | | likely |
| 15 | Constant Number | → number | `n` | sure |
| 16 | Constant On | → bool | | sure |
| 17 | Greater Than | a, b → bool | | likely (`fuel > 1`) |
| 18 | Less Than | a, b → bool | | likely (`rps < 2`) |
| 19 | Property Slider | → number | `name`, `min`, `max`, `int`, `v` | sure |
| 20 | Property Dropdown | → number | `name`, `i`, `v`, `items` | sure |
| 22 | Numerical Switchbox | on, off, switch → number | | sure |
| 23 | PID Controller | setpoint, variable, active → number | `kp`, `ki`, `kd` | sure (formula: guess) |
| 24 | SR Latch | set, reset → Q, not Q | | likely |
| 26 | Capacitor | bool → bool | `ct`, `dt` (s) | likely |
| 27 | Blinker | bool → bool | `on`, `off` (s) | likely |
| 28 | Push to Toggle | bool → bool | | likely |
| 29 | Composite Read On/Off | composite → bool | `i` (channel − 1) | sure |
| 31 | Composite Read Number | composite → number | `i` (channel − 1) | sure |
| 33 | Property Toggle | → bool | `n`, `on`, `off`, `v` | sure |
| 34 | Property Number | → number | `n`, `v` | sure |
| 35 | ? (number → number) | number → number | | unknown (treated as Abs) |
| 36 | Function (8 inputs) | x…d → number | `e` | sure |
| 37 | Up/Down Counter | up, down, reset → number | `i`, `min`, `max`, `r`, `m` | likely |
| 40 | Composite Write Number | base, n1…nN → composite | `count`, `offset` | sure |
| 41 | Composite Write On/Off | base, b1…bN → composite | `count`, `offset` | sure |
| 42 | Equal | a, b → bool | `e` (epsilon) | likely |
| 43 | Numerical Tooltip | number, error → | `l` | likely |
| 44 | On/Off Tooltip | bool → | `l`, `on`, `off` | likely |
| 45 | Function (1 input) | x → number | `e` | sure |
| 46 | Boolean Function (4 inputs) | x, y, z, w → bool | `e` | sure |
| 47 | Boolean Function (8 inputs) | x…d → bool | `e` | sure |
| 48 | Pulse | bool → bool | `m` (mode) | likely |
| 49 | Timer (TON or TOF) | enable, duration → bool | `u` (units) | guess |
| 50 | Timer (TOF or TON) | enable, duration → bool | `u` | guess |
| 51 | Timer (RTO/RTF) | enable, duration, reset → bool | `u` | guess |
| 56 | Lua Script | composite, video → composite, video | `script` | sure |
| 57 | Video Switchbox | video, video, switch → video | | likely |
| 58 | Property Text | → (read by Lua) | `n`, `v` | sure |
| 59 | Audio Switchbox | audio, audio, switch → audio | | likely |
| 13, 21, 25, 30, 32, 38, 39, 52–55 | — | | | unknown |

Bridge components (the inside ends of ports): input = 2k, output = 2k+1 for k = bool 0, number 1,
composite 2, video 3, audio 4. Sure.

## Timing (to verify in game)

The runtime assumes every component reads its inputs' values from the previous tick (one tick
of delay per component), which makes feedback loops well defined. A probe vehicle that measures
the delay through a chain of gates will confirm or correct this.
