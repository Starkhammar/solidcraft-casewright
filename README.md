<p align="center"><img src="docs/images/casewright-logo.svg" alt="Casewright" width="440"></p>

# Casewright for SolidCraft

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/Y4M02BKWTY)

A plugin for the SolidCraft CAD app that makes 3D-printable cases for electronics boards.

**Version 0.1.1.** It makes a two-part case round a board of its catalogue (44 boards) or one of your own, with any mounting holes or none, or round an inside size with no board; cuts openings for the connectors and vents; edits a case by building it again; and has a manual inside the app. The screw sizes are starting values that have not yet been checked against a standard.

**User manual:** a 36-page PDF for beginners, from a board on the desk to a printed, screwed-together case: [Casewright-0.1.1-User-Manual.pdf](https://github.com/Starkhammar/solidcraft-casewright/releases/download/v0.1.1/Casewright-0.1.1-User-Manual.pdf) (attached to the [0.1.1 release](https://github.com/Starkhammar/solidcraft-casewright/releases/tag/v0.1.1)).

0.1.1 (2026-12-06) mends the dialogs on SolidCraft 0.56.0, which ignored everything Casewright's dialog hook sent: the live line with the outside size and the screws, the greyed fields and the narrowed choices (such as only M2 and M2.5 for a Raspberry Pi 4) are back. Every value is spelled as in 0.1.0, so cases made with 0.1.0 edit as before and scripts still read. A script's run now gets what the dialog gets: a value the dialog does not offer is refused (M3 for a Raspberry Pi 4 was taken as M2.5 with a note), and a field the script leaves out takes the dialog's value (a HAT's spacers 11 mm, not 8). So an Adafruit ItsyBitsy (size and holes) with Headers left out is now built with headers none, the only choice that holds it (0.1.0 refused it with headers up).

| ![Three cases made by Casewright: a Raspberry Pi 4 with vents in its top, an Arduino Uno and an ESP32 DevKit with extra room](docs/images/showcase.png) |
|---|
| Cases made by the plugin, headless (`tools/showcase.py`): a Raspberry Pi 4 Model B with vents in the Top, an Arduino Uno R3, and an ESP32-DevKitC with extra room at its Right end. |

| ![The Raspberry Pi 4's case with its cover see-through](docs/images/inside.png) | ![The manual's Extra room page](docs/images/manual-extra-room.png) |
|---|---|
| The Pi 4's case, the cover see-through: standoffs, screw columns and the openings for its connectors | A page of the manual as the plugin draws it in the 3D view (headless render): Extra room |

## Install

You need SolidCraft 0.55 or later.

**From GitHub:**

1. In SolidCraft open **Preferences › Plugins** and choose **Install from URL…**.
2. Enter `Starkhammar/solidcraft-casewright` and choose **Review package**: SolidCraft fetches the package of the latest release.
3. Read the confirmation screen and click **Install**. No restart is needed. SolidCraft records the repository for updates.

**From a .zip:**

1. Download `casewright-0.1.1.zip` from the [latest release](https://github.com/Starkhammar/solidcraft-casewright/releases/latest), or build `casewright.zip` yourself with `just release` (see [Build and test](#build-and-test)).
2. In SolidCraft open **Preferences › Plugins**, choose **Install plugin…** and pick the file.
3. Read the confirmation screen and click **Install**. No restart is needed.

Casewright asks for up to 50 million fuel per run (SolidCraft's measure of a plugin's work; the default allowance is 10 million): a case for a small board at a tight clearance needs more than 10 million. Approve it on the confirmation screen, or raise **Preferences › Plugins › Max plugin fuel**. The manual draws its pages with sketches and turns the view, so the confirmation lists those commands too.

The **Casewright** group appears in the **Model** ribbon tab, with the entries Create Case, Add Opening, Remove Opening, Edit Case, List Cases and Manual; they are also in the Plugins menu. Scripts and agents reach them as `casewright.create`, `casewright.opening` and so on.

Version 0.1.1 was tested headless with `solidcraft-cli` 0.56.0 (the plugin's cases, the dialog hook's replies through `plugin.run`, a fit check of base against cover in 59 built cases, and random campaigns over the catalogue); 0.1.0 was tested with 0.55.0 too and tried in the app on SolidCraft 0.56.0; 0.1.1 was tried in the app on SolidCraft 0.56.0 too. It has been tested on macOS only; it runs in SolidCraft's sandbox and holds no code for a particular system. The screw sizes and the printed fit are starting values: tell us how your print came out.

## Questions, ideas, problems

Open an [issue](https://github.com/Starkhammar/solidcraft-casewright/issues): a board you miss (with a link to its maker's drawing), a case that did not fit when printed (say the printer, nozzle and material), or a message you did not understand.

## What works now

**Create Case** makes a case in two parts, built assembled in a component of their own:

- the **base**: the floor, a standoff under each of the board's mounting holes, and a low rim that ends level with the board's top surface, with a lip on it. A hole goes through floor and standoff under each mounting hole, countersunk underneath: the screws go in from below.
- the **cover**: the four walls and the top, with a groove for the base's lip, and a screw column over each mounting hole, from the ceiling down to 0.2 mm above the board. Each column has a pilot hole for the screw and is fused to the cover: by a block that fills the corner when both walls are within 10 mm of the hole, otherwise by a web to the nearest wall.

| Field | Default | Range |
|---|---|---|
| Board | Custom | Custom, No board (inside size only), or one of 44 boards of the catalogue (below), each with its Custom (from ...) |
| Board length, Board width | 85, 56 mm | 10 to 400 mm |
| Board thickness | 1.6 mm | 0.4 to 5 mm |
| Holes | rectangular pattern | rectangular pattern, list, none |
| Hole spacing along the length, across the width (pattern) | 58, 49 mm | 8 to 390 mm |
| First hole from the corner, along and across (pattern) | 3.5, 3.5 mm | 1 to 200 mm |
| Hole list | none | up to 8 holes, `along, across; along, across` in mm from the board's corner |
| Board hole diameter | 3.2 mm | 1 to 6 mm; under 2 mm the holes take locating pins |
| Overhang at the far end | 0 mm | 0 to 30 mm, at most half the board's length less 2 |
| Board screw | M2.5 | M2, M2.5, M3 |
| Headers | up | none, up, down: the board's pin headers (a board whose maker solders them on its top: up only) |
| Standoff height | 5 mm | 1 to 50 mm; raised to what hangs under the board, 9 mm for headers down |
| Room above the board | 16 mm | 5 to 300 mm; raised to the board's tallest part and its openings, and the add-on |
| Add-on | none | none, HAT, HAT+ over the Active Cooler, Active Cooler, shield, FeatherWing, own board on spacers, fan or heatsink: those that fit the board |
| Add-on spacing | 8 mm | 0 to 100 mm between the boards; less than the add-on needs is raised to it, not refused (the reply says so): at least 8 for a HAT, 15 for a HAT+ over the Active Cooler, 8.5 for a shield, 2 for a FeatherWing or a board of your own |
| Add-on height | 5 mm | 0 to 200 mm: the add-on's tallest part over it |
| Clearance round the board | 1 mm | 0.2 to 10 mm |
| Wall | 2 mm | 1.8 to 10 mm: the joint's lip and groove wall of 0.8 mm each beside the joint gap (1.7 with a gap of 0.1) |
| Floor, Top | 2 mm | 0.8 to 10 mm |
| Outside corner radius | 3 mm | 0, or 0.1 to 50 mm, and no more than the outline, the screw columns and a board with square corners leave room for |
| Joint gap | 0.2 mm | 0.1 to 0.5 mm |
| Position X, Position Y | 0, 0 mm | -10000 to 10000 mm |
| Extra room at the Front, Back, Left, Right, above | 0 mm | 0 to 200 mm each: room inside the case besides the clearance |
| Vents | none | none, Top, Front, Back, Left, Right: those with room for at least three slots |

**Any holes, or none.** The holes are four on a rectangle (the quick way), a list of up to eight, each from the board's corner (an Arduino Uno: `13.97, 2.54; 15.24, 50.8; 66.04, 7.62; 66.04, 35.56`), or none.
- A hole within 10 mm of a wall gets a column over it, as above. A hole farther from every wall stands on a standoff with a pilot hole, and the board is screwed to it from above with a short screw of its own; it has no column.
- Holes under 2 mm (Arduino Micro, Nano) get a locating pin on the standoff instead of a screw.
- The cover must be held by columns at least half the board's length apart. When the holes do not give that (a D1 mini's two holes at one end, or no holes), a column stands in one or two of the case's corners, fused into the corner, with a screw from below through the base's corner; the case grows by the column's size at a wall that has no opening, as little as it can. A stop in the base fills the strip it grew by, so that the board still slides no more than the clearance.
- A board held by fewer than two screws (pins or no holes: ESP32 DevKits, XIAO and the like) rests on ledges at its two ends and is held down by pressers, ribs from the cover's end walls that come to 0.2 mm above it. They move aside for an opening in their wall; when an end wall has no room left, that end is held from the Front and Back walls. **Overhang at the far end** keeps pressers off a part nothing may press on, such as an ESP32 module's antenna past the board's Right end (give the board's length with it). An opening that leaves the pressers no room, or a Top opening over one, is refused with the positions that fit.
The reply and List Cases say how each hole is held, which corner columns were added and where the pressers are.

**Boards of the catalogue.** Choose a board and the case takes its outline, holes, hole size and (where its maker gives it) thickness, with an opening for each of its connectors made in the same run, sized for the plug's moulding (USB-C 12.5 x 7, micro-USB 11 x 7.5, USB-A and Ethernet as for the Pi 4). The dialog greys what the board sets and offers only the screws its holes pass, the headers and add-ons that work with it, naming the others with the reason. Each board's choice says how good its numbers are: **complete** (11 boards: outline, holes and connectors from the maker's drawing: Raspberry Pi 3 B+, 4 B, 5 and Pico, Arduino Uno R4 Minima and WiFi, Nano, Nano ESP32 and Due, Teensy 4.0, STM32 Black Pill), **size and holes** (31: outline and holes from the maker, connectors where found, typical sizes filled in), **typical** (2). Custom keeps every field free; **Custom (from a board)** starts from the board's values and leaves them yours to change (a script that names it gets the board's values for the fields it leaves out, and its screw). The dialog offers only fields that are open: a refusal on a board of the catalogue names the clearance, the screw or the room, or says to choose Custom (from ...).
- **Pin headers** are kept clear: no presser or ledge comes down on a header row, and with headers down the standoff clears the pins. A board whose rows leave an end no room (an ESP32-DevKitC) is held there by a pad from the cover onto a part (the module's shield, or the connector at that end) and a post under the board.
- The **Active Cooler** is taken by its height only: no room for its air and no opening; the reply says so.
- **Add-ons** raise the cover. A HAT, shield, FeatherWing or a board of your own stands on spacers at the board's holes: the columns end on it, and the reply gives the spacer and screw lengths. The Active Cooler and a fan or heatsink only need the room.

**Extra room** at a side moves the board away from that wall by the amount given; extra room above raises the cover. Every board, whatever holds it, gets a stop in that strip (6 mm long, or down to 2 mm where ledges or columns leave less room), so that it slides no more than the clearance.

**Vents** are a row of slots 2 mm wide, 2 mm apart, in the Top (across the board, up to 30 mm long) or up a wall (above the notch limit, so each is closed), placed from the middle outwards. They keep a strip of wall from each other, clear of the columns, their webs and blocks, the pressers, the pads, the lip and the case's other openings (a leg's width, 4 mm, from those on a wall). At most 12 slots; Vents offers only the places with room for three, and a wall the case grew at is not offered.

**No board.** The Board choice No board (inside size only) makes a case round an inside of Board length x Board width, with the standoff height as the base's rim and the room above as the space over it. Corner columns hold the cover; there are no standoffs, ledges or clearance. Openings and vents work as usual.

**The live line** under the dialog's fields gives the outside size and the screws to buy, with the lengths that leave at least 3 mm of thread in a pilot and stop 0.5 mm short of its end, as sold; a value out of range shows there and at its field in red, with the range allowed.

The outside is the board, the clearance and the walls: 91 x 62 x 26.6 mm with the defaults. The case stands with its outside corner at Position X, Y and its underside on z = 0, the board's length along X. The bodies are named `c1 Base` and `c1 Cover` (then `c2 ...`), in a component named like `c1 Case 91 x 62 x 26.6`; each has the face it is printed on marked (the base's underside, the cover's top). If another case already stands at the place asked for, the new one is moved along X to the first free place, 10 mm clear, and the reply says so.

Every length is rounded to 0.01 mm. A value the plugin cannot build well is refused before anything is built, with a message that names the field, the value, what is wrong and the range that would do:

```
Wall 1.79 mm is too small for the joint (a lip and a groove wall of 0.8 mm each beside the 0.2 mm gap): use 1.8 to 10 mm.
Floor 1.75 mm is too small for the countersink of an M3 screw: use 1.76 to 10 mm.
Outside corner radius 8 mm is too large for a board with square corners at 1 mm clearance (the round inside corners would touch them): use 0, or 0.1 to 5.41 mm, or a clearance of at least 1.76 mm.
Opening 1 on the Front wall would cut the web that holds a screw column (it joins the wall from 58.75 to 64.25 mm): use a position along the wall of 8.52 to 53.73 mm, or 69.27 to 79.98 mm.
```

The other entries:

- **Add Opening** cuts an opening for a connector in a wall or the top. On a board of the catalogue, **Connector** offers the board's connectors not yet open by name and fills in their wall, place and size; Wall offers only walls where the opening can go and greys a wall the case grew at, with the reason. Pick the wall on the case in the view, or choose it by name. Seen from above with the board's length along X and its first corner (the one its holes are measured from) at the lower left, **Front** is the long wall at that corner, **Back** the long wall opposite, **Left** the short wall at that corner, **Right** the short wall at the far end, **Top** the cover's top. The opening's shape (rounded rectangle, rectangle, round, slot), its width and height, its position from the board's corner to its centre along the wall, and its lower edge above the board's top surface (negative under the board, for a card slot) are given in millimetres. An opening that starts less than 4 mm above the board's top is cut as a **notch** open at the cover's lower edge, so that the cover still lowers straight over the connectors; what lies under the board's top is cut from the base's rim. Notches with less than 4 mm of wall between them become one, and the reply says which. A Raspberry Pi 4's USB-C and both micro-HDMI become one notch 41.05 mm wide, its USB stacks and Ethernet one 53.01 mm wide.
- **Remove Opening** takes one away again, by its number.
- **Edit Case** changes any value of a case; a value left out keeps what the case has. **Grow at** chooses the walls a case grows at for its corner columns: Create Case picks them, and they are kept, so an opening never moves the board; an opening on such a wall is refused with the reason, and Grow at offers only the walls with which the case's openings fit. A case made by an earlier version gets this version's screw-hole sizes, and the reply says what changed. The case is built again where it stands, with its openings at the same places from the board's corner.
- **List Cases** shows each case with its id, outside and board sizes and its openings by number.
- **Manual** draws a page of the manual in the 3D view: see [The manual](#the-manual).

Edit Case, Add Opening and Remove Opening build the case again from its stored values. Features you made on its base or cover yourself would be lost: the plugin refuses and names them, unless **Rebuild anyway** is ticked. A case can be moved by its Position X and Y in Edit Case, or by moving or turning its component in the design (also inside a component of your own): it is built again where you put it. Only a move you have not captured yet (Capture Position) is refused, since building would lose it. A case is always made in the design itself, whichever component is active, and that component is active again afterwards.

## The manual

Open it with **Casewright › manual**; its one field is the Topic. Choose a topic and press **Run**: the page is drawn in the 3D view, in the design itself, beside your cases (at the origin in a design without cases, otherwise 20 mm clear of them), and the camera turns square on to it. A page is a title, a picture drawn from a case as the plugin makes it (seen from above, or cut across through a mounting hole), a short explanation and the related topics. The topics: Start here; A case for a board; Custom: your own board; No board; Openings; Vents; Extra room; Add-ons; Headers; How the board is held; Printing (0.4 mm nozzle); Screws to buy; What the notes mean; Limits. The first choice of the list, **Close the manual**, removes the page and returns the view to Home. The next run of the manual replaces the page; a page you built a feature on is kept, and the manual names that feature. The page is placed clear of the cases, not of bodies of your own.

## Icons

The ribbon's **Casewright** group and each entry (Create Case, Add Opening, Remove Opening, Edit Case, List Cases, Manual) have an icon: an isometric case, neutral greys with a navy outline, and Casewright's copper. The plugin's icon and the logo above come from the brand kit; the entry icons are drawn by `tools/icons/icons.py`, which reads every colour from one place, `tools/icons/brand.json`. SolidCraft lets an entry's icon use only its own palette, so the entry icons show the app's orange nearest to the copper, and the openings' entries the app's blue, so that they do not read as Create Case; a white halo keeps them readable on a dark ribbon.

## Build and test

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `python3` (for `fit-check`) and `solidcraft-cli` 0.55.0.

```
just build      # compile and make casewright/casewright.wasm
just check      # what SolidCraft's Install would refuse
just test       # clippy, the native tests and the plugin's cases on SolidCraft (headless)
just fit-check  # base against cover in built cases, and a Raspberry Pi 4 model in its case
just fixtures   # make the designs some plugin cases start from again
just release    # casewright.zip for Install plugin..., free of the builder's paths
python3 tools/showcase.py            # the README's pictures, built headless with the plugin
python3 tools/showcase.py --manual   # every manual page to target/manual/<topic>.png
python3 tools/icons/icons.py         # the icons, from tools/icons/brand.json
```

See [docs/development.md](docs/development.md) for how the tests run, the rules and the builds they come from.

## Licence

MIT, see [LICENSE](LICENSE).
