# SWBL language (`crates/swbl`)

Full reference: `.claude/skills/stormworks-build/reference.md`; manual: `docs/manual.md` (SWBL).

## Requirements

### Requirement: Vehicles and microcontrollers as text
SWBL SHALL describe vehicles (`vehicle "Name" { ... }`: parts `name = part_id at (x, y, z)
[facing ±a] [up ±a] [rot default] [paint #rgb] { props }`, `fill <part> from (...) to (...)`,
`for` loops over numbers and tuples, `wire a.node -> b.node`, `on <joint> { ... }` for parts on a
joint's moving body, `import "x.swmc" as alias` and `microcontroller alias at (...)`) and
microcontrollers (`.swmc`: ports, `property number "Name" = v`, function blocks, `script = lua file
"..." { input a -> n }`, `script.out[i]`, `script.bool[i]`).

#### Scenario: Building a project
- **WHEN** `swb build src/x.swbl -o out` runs
- **THEN** `out/vehicles/*.xml` and `out/microprocessors/*.xml` load in the game

### Requirement: Compile-time checks
The compiler SHALL report as errors (with source lines) overlapping voxels, unknown parts, nodes
and properties of the wrong type, wires of the wrong type or direction, microcontrollers larger
than 6 x 6 and Lua scripts over 4096 characters; it SHALL warn about deprecated parts, unknown
properties written unchecked, and power/fluid parts that neither touch nor share a pipe network.
A vehicle is delivered with zero warnings.

#### Scenario: A part property the catalog does not know
- **WHEN** `custom_name` is set on a part whose catalog entry lists no such property
- **THEN** a warning is reported (the cargo copter names propellers by their part ids instead)

### Requirement: Round trip
Every vehicle the game ships SHALL decompile to SWBL and compile back to the same parts,
properties, bodies and links (`crates/swbl/tests/roundtrip.rs`); `rot default` marks parts the
game saves without a rotation attribute.

#### Scenario: Decompiling a preset
- **WHEN** `swb decompile preset_engines.xml -o engines.swbl` runs
- **THEN** compiling the result yields the same XML content

### Requirement: Lofted shapes
`loft along x|y|z [part p] [paint #c] [hollow n] [skip from a to b] { at pos shape(...) ... }`
SHALL build solids from cross-sections (`ellipse(w, h, offset)`, `rect`, `superellipse(w, h,
offset, n)`; half sizes in voxels), interpolating between stations, optionally as an n-voxel shell
with cut-outs.

#### Scenario: Bizjet fuselage
- **WHEN** `examples/bizjet` compiles
- **THEN** its fuselage is a hollow loft with door and windows skipped (tests in `crates/swbl/tests/lang.rs`)

### Requirement: Editor defaults
The compiler SHALL write what the game's editor writes when the source leaves it out:
`blade_pitch = 0` on parts whose `force_emitter_default_pitch` is not 0 (aircraft propellers,
main rotors; the game would load pitch 1) and `hotkey_0`-`hotkey_5 = 1` on seats (push buttons;
the game would load toggles). `allow game_defaults` turns this off; the decompiler writes it for
vehicles that lack these attributes, so they round-trip exactly.

#### Scenario: Propeller in a new vehicle
- **WHEN** a source places an `aircraft_propeller` without `blade_pitch`
- **THEN** its XML has `blade_pitch="0"` and the collective alone sets the pitch

#### Scenario: Game vehicle round trip
- **WHEN** a game vehicle whose seats lack hotkey modes is decompiled and compiled
- **THEN** the XML has no hotkey attributes the source did not have (`crates/swbl/tests/roundtrip.rs`)

### Requirement: Editable controller graphs
SWBL SHALL accept a low-level `graph` declaration in a standalone source or aliased import. It SHALL preserve port IDs, labels, descriptions, positions, bridge and block types, settings, scripts, editor coordinates, and indexed pin connections, including forward references and cycles. It SHALL reject duplicate component IDs and references to absent components.

#### Scenario: Controller with feedback
- **WHEN** a graph with a feedback loop and a non-default output index is emitted, compiled and imported
- **THEN** the compiled controller retains the same connections and component data (see `editor_graph_roundtrip` and `editor_graph_diagnostics`)
