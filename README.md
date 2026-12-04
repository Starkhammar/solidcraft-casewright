# Casewright for SolidCraft

A plugin for the SolidCraft CAD app that makes 3D-printable cases for electronics boards.

**State: early development.** Version 0.1.0 is not released. It makes a closed two-part case round a board with four mounting holes. Openings for connectors, board presets and editing a case are still to come. The screw sizes are starting values that have not yet been checked against a standard.

## What works now

**Create Case** makes a case in two parts, built assembled in a component of their own:

- the **base**: the floor, a standoff under each of the board's four mounting holes, and a low rim that ends level with the board's top surface, with a lip on it. A hole goes through floor and standoff under each mounting hole, countersunk underneath: the screws go in from below.
- the **cover**: the four walls and the top, with a groove for the base's lip, and a screw column over each mounting hole, from the ceiling down to 0.2 mm above the board. Each column has a pilot hole for the screw and is fused to the cover: by a block that fills the corner when both walls are within 10 mm of the hole, otherwise by a web to the nearest wall.

| Field | Default | Range |
|---|---|---|
| Board length, Board width | 85, 56 mm | 10 to 400 mm |
| Board thickness | 1.6 mm | 0.4 to 5 mm |
| Hole spacing along the length, across the width | 58, 49 mm | 8 to 390 mm |
| First hole from the corner, along and across | 3.5, 3.5 mm | 1 to 200 mm |
| Board screw | M2.5 | M2, M2.5, M3 |
| Standoff height | 5 mm | 1 to 50 mm |
| Room above the board | 16 mm | 5 to 300 mm |
| Clearance round the board | 1 mm | 0.2 to 10 mm |
| Wall | 2 mm | 1.7 to 10 mm |
| Floor, Top | 2 mm | 0.8 to 10 mm |
| Outside corner radius | 3 mm | 0, or 0.1 to 50 mm, and no more than the outline and the screw columns leave room for |
| Joint gap | 0.2 mm | 0.1 to 0.5 mm |
| Position X, Position Y | 0, 0 mm | -10000 to 10000 mm |

The outside is the board, the clearance and the walls: 91 x 62 x 26.6 mm with the defaults. The case stands with its outside corner at Position X, Y and its underside on z = 0, the board's length along X. The bodies are named `c1 Base` and `c1 Cover` (then `c2 ...`), in a component named like `c1 Case 91 x 62 x 26.6`; each has the face it is printed on marked (the base's underside, the cover's top). If another case already stands at the place asked for, the new one is moved along X to the first free place, 10 mm clear, and the reply says so.

Every length is rounded to 0.01 mm. A value the plugin cannot build well is refused before anything is built, with a message that names the field, the value, what is wrong and the range that would do:

```
Wall 1.79 mm is too small for the joint (a lip and a groove wall of 0.8 mm each beside the 0.2 mm gap): use 1.8 to 10 mm.
Floor 1.29 mm is too small for the countersink of an M3 screw: use 1.3 to 10 mm.
Outside corner radius 8.41 mm is too large for the screw columns in the corners: use 0, or 0.1 to 8.4 mm.
```

## Build and test

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `python3` (for `fit-check`) and `solidcraft-cli` 0.54.1.

```
just build      # compile and make casewright/casewright.wasm
just check      # what SolidCraft's Install would refuse
just test       # clippy, the native tests and the plugin's cases on SolidCraft (headless)
just fit-check  # base against cover in built cases: no overlap, the joint's play
just release    # casewright.zip for Install plugin..., free of the builder's paths
```

See [docs/development.md](docs/development.md) for how the tests run, the rules and the builds they come from.

## Licence

MIT, see [LICENSE](LICENSE).
