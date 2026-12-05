# Casewright for SolidCraft

A plugin for the SolidCraft CAD app that makes 3D-printable cases for electronics boards.

**State: early development.** Version 0.1.0 is not released. It makes a two-part case round a board with four mounting holes, cuts openings for the connectors, and edits a case by building it again. Board presets and boards without mounting holes are still to come. The screw sizes are starting values that have not yet been checked against a standard.

## What works now

**Create Case** makes a case in two parts, built assembled in a component of their own:

- the **base**: the floor, a standoff under each of the board's mounting holes, and a low rim that ends level with the board's top surface, with a lip on it. A hole goes through floor and standoff under each mounting hole, countersunk underneath: the screws go in from below.
- the **cover**: the four walls and the top, with a groove for the base's lip, and a screw column over each mounting hole, from the ceiling down to 0.2 mm above the board. Each column has a pilot hole for the screw and is fused to the cover: by a block that fills the corner when both walls are within 10 mm of the hole, otherwise by a web to the nearest wall.

| Field | Default | Range |
|---|---|---|
| Board length, Board width | 85, 56 mm | 10 to 400 mm |
| Board thickness | 1.6 mm | 0.4 to 5 mm |
| Holes | rectangular pattern | rectangular pattern, list, none |
| Hole spacing along the length, across the width (pattern) | 58, 49 mm | 8 to 390 mm |
| First hole from the corner, along and across (pattern) | 3.5, 3.5 mm | 1 to 200 mm |
| Hole list | none | up to 8 holes, `along, across; along, across` in mm from the board's corner |
| Board hole diameter | 3.2 mm | 1 to 6 mm; under 2 mm the holes take locating pins |
| Overhang at the far end | 0 mm | 0 to 30 mm, at most half the board's length less 2 |
| Board screw | M2.5 | M2, M2.5, M3 |
| Standoff height | 5 mm | 1 to 50 mm |
| Room above the board | 16 mm | 5 to 300 mm |
| Clearance round the board | 1 mm | 0.2 to 10 mm |
| Wall | 2 mm | 1.7 to 10 mm |
| Floor, Top | 2 mm | 0.8 to 10 mm |
| Outside corner radius | 3 mm | 0, or 0.1 to 50 mm, and no more than the outline, the screw columns and a board with square corners leave room for |
| Joint gap | 0.2 mm | 0.1 to 0.5 mm |
| Position X, Position Y | 0, 0 mm | -10000 to 10000 mm |

**Any holes, or none.** The holes are four on a rectangle (the quick way), a list of up to eight, each from the board's corner (an Arduino Uno: `13.97, 2.54; 15.24, 50.8; 66.04, 7.62; 66.04, 35.56`), or none.
- A hole within 10 mm of a wall gets a column over it, as above. A hole farther from every wall stands on a standoff with a pilot hole, and the board is screwed to it from above with a short screw of its own; it has no column.
- Holes under 2 mm (Arduino Micro, Nano) get a locating pin on the standoff instead of a screw.
- The cover must be held by columns at least half the board's length apart. When the holes do not give that (a D1 mini's two holes at one end, or no holes), a column stands in one or two of the case's corners, fused into the corner, with a screw from below through the base's corner; the case grows by the column's size at a wall that has no opening, as little as it can.
- A board held by fewer than two screws (pins or no holes: ESP32 DevKits, XIAO and the like) rests on ledges at its two ends and is held down by pressers, ribs from the cover's end walls that come to 0.2 mm above it. They move aside for an opening in their wall; when an end wall has no room left, that end is held from the Front and Back walls. **Overhang at the far end** keeps pressers off a part nothing may press on, such as an ESP32 module's antenna past the board's Right end (give the board's length with it). An opening that leaves the pressers no room, or a Top opening over one, is refused with the positions that fit.
The reply and List Cases say how each hole is held, which corner columns were added and where the pressers are.

The outside is the board, the clearance and the walls: 91 x 62 x 26.6 mm with the defaults. The case stands with its outside corner at Position X, Y and its underside on z = 0, the board's length along X. The bodies are named `c1 Base` and `c1 Cover` (then `c2 ...`), in a component named like `c1 Case 91 x 62 x 26.6`; each has the face it is printed on marked (the base's underside, the cover's top). If another case already stands at the place asked for, the new one is moved along X to the first free place, 10 mm clear, and the reply says so.

Every length is rounded to 0.01 mm. A value the plugin cannot build well is refused before anything is built, with a message that names the field, the value, what is wrong and the range that would do:

```
Wall 1.79 mm is too small for the joint (a lip and a groove wall of 0.8 mm each beside the 0.2 mm gap): use 1.8 to 10 mm.
Floor 1.75 mm is too small for the countersink of an M3 screw: use 1.76 to 10 mm.
Outside corner radius 8 mm is too large for a board with square corners at 1 mm clearance (the round inside corners would touch them): use 0, or 0.1 to 5.41 mm, or a clearance of at least 1.76 mm.
Opening 1 on the Front wall would cut the web that holds a screw column (it joins the wall from 58.75 to 64.25 mm): use a position along the wall of 8.52 to 53.73 mm, or 69.27 to 79.98 mm.
```

The other entries:

- **Add Opening** cuts an opening for a connector in a wall or the top. Pick the wall on the case in the view, or choose it by name. Seen from above with the board's length along X and its first corner (the one its holes are measured from) at the lower left, **Front** is the long wall at that corner, **Back** the long wall opposite, **Left** the short wall at that corner, **Right** the short wall at the far end, **Top** the cover's top. The opening's shape (rounded rectangle, rectangle, round, slot), its width and height, its position from the board's corner to its centre along the wall, and its lower edge above the board's top surface (negative under the board, for a card slot) are given in millimetres. An opening that starts less than 4 mm above the board's top is cut as a **notch** open at the cover's lower edge, so that the cover still lowers straight over the connectors; what lies under the board's top is cut from the base's rim. Notches with less than 4 mm of wall between them become one, and the reply says which. A Raspberry Pi 4's USB-C and both micro-HDMI become one notch 41.3 wide, its USB stacks and Ethernet one 53 wide.
- **Remove Opening** takes one away again, by its number.
- **Edit Case** changes any value of a case; a value left out keeps what the case has. A case made by an earlier version gets this version's screw-hole sizes, and the reply says what changed. The case is built again where it stands, with its openings at the same places from the board's corner.
- **List Cases** shows each case with its id, outside and board sizes and its openings by number.

Edit Case, Add Opening and Remove Opening build the case again from its stored values. Features you made on its base or cover yourself would be lost: the plugin refuses and names them, unless **Rebuild anyway** is ticked. A case can be moved by its Position X and Y in Edit Case, or by moving or turning its component in the design (also inside a component of your own): it is built again where you put it. Only a move you have not captured yet (Capture Position) is refused, since building would lose it. A case is always made in the design itself, whichever component is active, and that component is active again afterwards.

## Build and test

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `python3` (for `fit-check`) and `solidcraft-cli` 0.54.1.

```
just build      # compile and make casewright/casewright.wasm
just check      # what SolidCraft's Install would refuse
just test       # clippy, the native tests and the plugin's cases on SolidCraft (headless)
just fit-check  # base against cover in built cases, and a Raspberry Pi 4 model in its case
just fixtures   # make the designs some plugin cases start from again
just release    # casewright.zip for Install plugin..., free of the builder's paths
```

See [docs/development.md](docs/development.md) for how the tests run, the rules and the builds they come from.

## Licence

MIT, see [LICENSE](LICENSE).
