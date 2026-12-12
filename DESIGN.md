# sw-build-suit design

A self-contained toolchain for Stormworks vehicles and microcontrollers: describe them in
**SWBL**, compile to game XML, simulate (headless and 3D), and test.

The suite never reads the game install at runtime. Game data enters once, through
`swb catalog import`, and becomes the suite's own catalog (`catalog/`). The suite's output is
exported XML (`swb build` → `out/`, `swb export` → the game's vehicle/microprocessor folders).

## Workspace

| crate | role |
| --- | --- |
| `swb-xml` | Lenient, lossless XML DOM. Accepts what the game writes (digit attribute names such as `00="1"`, raw newlines in `script` attributes) and writes it back byte for byte. |
| `swb-catalog` | Part catalog: one entry per built-in part (id, title, category, mass, voxels, surfaces, logic nodes, behaviour class and its parameters). `import` builds it from a definitions folder; everything else only loads `catalog/parts.json`. |
| `swb-vehicle` | Typed vehicle and microcontroller model over `swb-xml`: bodies, components, rotations, properties, logic links, microprocessor graphs. Read/write without loss. |
| `swbl` | The language: lexer, parser, name resolution, checks, compiler to `swb-vehicle`, and decompiler from XML to SWBL. |
| `swb-logic` | Logic runtime: microcontroller graphs (component types in `docs/mc-components.md`), function-block expressions, Lua 5.3 (`mlua`, vendored) with the Stormworks API, deterministic 60 Hz ticks. |
| `swb-physics` | Rigid bodies per vehicle body, joints (hinge, piston, pivots, bearings, connectors), contacts, buoyancy, aero/hydro drag from `game_constants`, part behaviours (engines, fans, props, wheels…). Built on Rapier. |
| `swb-sim` | The world: vehicles + physics + logic + scenario inputs, stepping and recording. One engine for headless and 3D. |
| `swb-test` | Scenario test runner: TOML/SWBL test files, assertions over recorded state, parallel runs, JUnit/JSON reports. |
| `swb-viewer` | 3D simulator: the sim streams state over WebSocket to a three.js page; the page sends controls and interactions (spawn and drop objects, apply forces, pause/step). |
| `swb-cli` | The `swb` binary: `catalog`, `build`, `decompile`, `check`, `sim`, `test`, `view`, `export`. |

## Phases

Status: phase 1 done; phase 2 microcontroller runtime done (vehicle-level logic parts come with
the simulator in phase 3).

1. **Catalog + XML + SWBL** — lossless XML round trip on every preset/benchmark vehicle; catalog of all 759 parts; SWBL parser/compiler/decompiler; `swb build`, `swb decompile`, `swb check`.
2. **Logic runtime** — every gate type and Lua API, golden tests per gate.
3. **Physics** — multi-body with joints, contacts, buoyancy, drag; part behaviours.
4. **Tests** — scenario format and runner, CI-friendly reports.
5. **3D simulator** — viewer, controls, interactions; scenarios runnable with the view on.
6. **Calibration** — telemetry logging scripts and fitters per part class against in-game flights.

## Fidelity

Logic and Lua can be exact. Physics is a model of a closed-source engine: it uses the game's
published constants (`game_constants.xml`) and is calibrated against in-game telemetry.

## File format facts (verified against the game's 413 shipped vehicles)

- `r` lists the rotation matrix column by column; node voxel = `vp + R·node.pos`. All bodies of
  a vehicle share one voxel frame; a multi-body part's child sits at `vp + R·voxel_location_child`.
- Links are pairs of node voxels plus a node type. ~3.6% of links in shipped saves point at no
  node (dangling links, or node positions from older part versions); readers must tolerate them.
- `sc` = surface count of the part (microcontroller: 2·(width+length)), optionally followed by a
  colour per surface. `bc`/`ac` = base/additive colour.
- Attributes can repeat on one element (seat `value`); writers must not dedupe.
- Microcontroller bridges: input = 2k, output = 2k+1 for k = bool 0, number 1, composite 2,
  video 3, audio 4.
