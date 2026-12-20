# SWBL quick reference

## Vehicle (`.swbl`)

```swbl
import "../mc/drivetrain.swmc" as drivetrain   // paths relative to this file

vehicle "Jeep" {
    paint default = #4B5320
    allow overlaps                      // only for copied game layouts
    allow game_defaults                 // decompiled: no editor defaults (blade_pitch 0, push hotkeys)

    fill block from (-4, -1, -14) to (4, -1, 1)          // a box of parts
    fill trans_straight from (0, -4, -9) to (0, -4, -4) facing +x paint #454545
    for x in -3..3 { window_2x1 at (x, 4, 1) }            // ranges and lists: [1, 2], [(1, +x)]
    let w = 4

    // A solid from cross-sections: a fuselage, a hull, a nacelle. Each `at` is a station along
    // the axis; shapes `ellipse(w, h, offset)`, `rect(w, h, offset)` or `superellipse(w, h,
    // offset, n)` (w and h are half sizes to the outermost voxel centre, offset moves the section
    // along the second axis); the numbers interpolate between stations. `hollow 1` leaves a
    // one-voxel skin; `skip` cuts doors and windows.
    loft along z hollow 1 paint #F2F2F5 {
        at -30 ellipse(1, 1, 2)
        at -10 superellipse(6, 5, 0, 3)
        at 20  ellipse(2, 2, -1)
        skip from (4, 0, -6) to (7, 2, -4)
    }

    seat = seat_racing at (-2, 0, -2) { custom_name = "Driver"  hotkey_0_label = "Shift up" }
    wheel_fl = wheel_advanced_5_sus at (w, -4, 8) paint #454545 { wheel_size = 2 }
    box_a = modular_engine_gearbox_1x1 at (0, -2, 2) facing +y { gear_ratio_1 = 3  gear_ratio_2 = 1 }
    ctl = microcontroller drivetrain at (-3, 0, -13)

    wire seat.axis_2 -> ctl.drive                 // logic: out -> in, types checked
    wire bat.electric_store -> box_a.electric     // electric links
    link number (-3, 2, 4) (7, -5, 8)             // raw link by voxel (decompiler output)

    p = multibody_compact_pivot_robotic_a at (0, 1, 0)
    on p { fill block from (0, 3, 0) to (8, 3, 0) }   // parts on a moving half
    body { block at (10, 0, 0) }                       // a separate body
}
```

- `at (x, y, z)` voxels; `facing ±x|y|z` = part's local +z, `up ±x|y|z` = local +y (default
  +y, or +z when facing ±y); `rot "r00,…"` for raw matrices; `rot default` = no `r` at all
  (the game's default orientation, not always the identity; advanced wheels get it by default).
- `c_<attr> = …` sets an attribute of `<c>` (e.g. `c_t = 2` mirrors a right-hand wheel).
- `{ key = value }` sets editor properties (names from `swb catalog show`).
- Node names: the part's labels in snake case (`Clutch Pressure` → `clutch_pressure`); a chip's
  ports by their names. Wrong names list the valid ones.
- Short part names: `block`, `wedge`… ; otherwise catalog ids.

## Microcontroller (`.swmc`)

```swbl
microcontroller "Jeep Drivetrain" (6 x 5) {          // at most 6 x 6
    in number steer at (0, 0)                        // (x, z) on the chip, unique
    in bool   up    at (3, 0)
    out number air  at (0, 3)
    for i in 1..4 { out number m[i] at (i, 4) }      // indexed ports

    property number "Idle RPS" = 5                   // tunable in game
    property bool "Auto" = true { on = "Yes"  off = "No" }

    script = lua file "../lua/drivetrain.lua" {      // one script per chip
        input steer -> 1                             // number channel 1
        input up -> 1                                // bool channel 1
        input phys                                   // a composite as the base signal
    }

    air = script.out[1]                              // number channel out
    lights = script.bool[7]                          // bool channel out
    m[1] = clamp(script.out[2] * 0.14, 0, 1)         // expressions become function blocks
}
```

- Expressions: `+ - * / % ^`, comparisons, `&& ||`, functions of the game's function block
  (`clamp`, `abs`, `sin`, `atan`, `min`, `max`…); at most 8 signals per expression; numbers only.
- Outputs cannot be read back; echo a value on a spare output if tests need it.

## Lua (game API subset)

```lua
function onTick()
    local x = input.getNumber(1)        -- composite channels 1..32
    local b = input.getBool(1)
    local p = property.getNumber("Idle RPS")
    output.setNumber(1, x)
    output.setBool(1, b)
end
function onDraw() screen.drawText(1, 1, "hi") end
```

Globals persist between ticks; 60 ticks per second; 4096 characters at most.

## Commands

| command | |
| --- | --- |
| `swb check file.swbl` | compile, report errors and warnings |
| `swb build file.swbl -o out` | game XML: `out/vehicles/`, `out/microprocessors/` |
| `swb inspect --pipes x.xml` | parts, wiring, power/fluid networks |
| `swb inspect --wires x.xml` | logic links |
| `swb decompile x.xml -o y.swbl` | game XML to SWBL |
| `swb catalog search q` / `show id` | parts, nodes, properties, deprecated marks |
| `swb sim file -s 10 -c name=v --signals a,b --csv out.csv` | headless run |
| `swb test [dir] [-f name] [-v] [--trace] [--remote]` | scenario tests |
| `swb init/push/pull/watch`, `swb build --remote`, `swb export`, `swb run` | server projects |

Server: `SWB_SERVER=http://<host>:8770`. Web UI: Project panel → Build, Run, Test.
