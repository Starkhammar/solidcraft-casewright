# Development

How Casewright is built and tested, the rules of a case and the builds they come from. Everything here was run with `solidcraft-cli` 0.54.1, headless, on 2026-12-04 and 2026-12-05 (Casewright 0.1.0).

## Layout

- `crates/case-math`: the rules, pure Rust without SolidCraft. `field.rs` the number fields of Create Case with their ranges and defaults, `screw.rs` the screw table, `case.rs` a case's derived sizes, what holds each screw column, the volumes and every refusal with its message, `place.rs` where a new case stands among the others, `opening.rs` the openings: the walls' names, how each opening is cut, which are merged, every refusal, and the solids each cut is made of.
- `crates/casewright-plugin`: the plugin, compiled to a WebAssembly component. `host.rs` is its view of SolidCraft (a trait, with a fake host for the native tests), `params.rs` reads the parameters, `build.rs` holds the build commands, `store.rs` the plugin's data in the design, `entries.rs` the entries, `dialog.rs` the dialog hook (Edit Case's fields filled with the case's values, Add Opening's wall from the picked face), `manifest.rs` the checks of the manifest. `wit/plugin.wit` is SolidCraft's plugin interface (`craft:plugin@0.2.0`).
- `casewright/`: the package: `plugin.json`, the built `casewright.wasm` (not tracked), and `tests/`, the plugin's cases.
- `tools/fit-check.py`: the check of base against cover, and of a Raspberry Pi 4 model in its case (`just fit-check`).
- `tools/fixtures.py`: makes the designs some plugin cases start from (`just fixtures`).

## Build

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `python3` and `solidcraft-cli`.

```
just build      # compile and make casewright/casewright.wasm
just check      # solidcraft-cli plugin check casewright
just test       # clippy (warnings are errors), the native tests, the plugin's cases
just fit-check  # base against cover in sixteen built cases; about ten minutes, run it alone
just fixtures   # make the plugin cases' designs again
just zip        # build, then make casewright.zip
just release    # the zip to hand out
```

`just release` builds with the paths remapped (a plain build carries the builder's home folder inside the plugin file), then searches `casewright.wasm` for the home folder, the checkout's path and the user's name, and removes the zip and fails if it finds any.

## How the tests run

`just test` runs three things, in this order.

1. `cargo clippy` on the workspace with every target, and on the plugin's wasm build, with warnings as errors.
2. `cargo test --workspace`: the native tests. `case-math`'s cover the derived sizes, the volumes against volumes SolidCraft measured, every range at both ends and just outside with its exact message, and each rule that ties fields together, at its limit and a hundredth past it. The plugin's run the entries against a fake host that records every command: the exact parameters of each build command, the ids, the stored record, the move along X, and that a refusal makes no host call. `manifest.rs` holds `casewright/plugin.json` to the code: the fields, titles and defaults are `case-math`'s, each description ends with its range, the schema sets no bounds (so a value out of range reaches the plugin and gets its message), the commands listed are exactly the ones the plugin runs, and the host-call limit is the stated one.
3. `solidcraft-cli plugin test casewright --require-cases`: the cases in `casewright/tests/*.json`, each on a new headless session through the same `plugin.run` the app uses, with the manifest's limits. A building case states the whole reply, the body count, and for each body its name, that it is closed, its bounding box and its volume. The volume is the one `case-math` calculates (the reply carries it), not one copied from a measurement, so each such case holds the build to the calculation within one part in a million. A refusing case states the whole message. Cases that need a design to start from use a `.sc` file beside them: an inch and a centimetre design, a design with one case (`one-case.sc`, saved by an earlier build that kept no list of its features), one with the person's own bodies named like a case's, one where a case's base was renamed, and those `tools/fixtures.py` makes by running the plugin: the Raspberry Pi 4 case with seven and with all eight openings (`pi4-seven-openings.sc`, `pi4.sc`), two cases, a case with a hole of the person's own in its cover (`own-feature.sc`), and a case in an inch design. A case runs one entry, so these designs are how Edit, Add Opening, Remove Opening and List are tested on cases that already have openings. They hold what a build stored: run `just fixtures` when that changes.

A plugin case cannot run a command after the plugin, so it cannot check one body against the other. `just fit-check` does: it builds sixteen cases through `plugin.run` (four of them with openings, one edited after its openings were cut; the largest radii at the square-board rule's limits, as `radius-largest` and `radius-largest-thick-wall`) and checks with `inspect.measure` that base and cover are one body each, with `inspect.clearance` that they do not overlap, and with `inspect.sweep_clearance` that the cover, moved in +X, -X, +Y and -Y, first meets the base after the joint gap (found: 0.201 for 0.2, 0.101 for 0.1, 0.501 for 0.5; the search stops within 0.002), that it lifts straight off and that it rests on the base. For the Raspberry Pi 4 case (twice: radius 3 at the origin, radius 0 placed elsewhere) it also builds a block model of the board in the check's own script: the board and a box for each connector from the maker's drawing (each box its connector's widest outline over its whole depth; depths and the card's thickness the maker does not give are assumed and marked), the audio jack's barrel a cylinder. It checks that no part of the case overlaps the model, that every connector's nearest distance to base and cover is more than 0 (the board rests on the standoffs), and that the cover, moved straight up 25 mm from where it sits in steps of 0.25, never touches the board or a connector: it lowers over them. The nearest connector is the USB 2 stack, 0.219 from the cover: the corner of its mouth tab (taken as square, 16 high) under the notch's rounded upper corner (radius 1, top 16.5). Every other connector stands further off. A deliberate fault (the audio jack's block made 7.5 high and reaching 2 past the board's edge) failed the check. It is not part of `just test`.

Nothing here installs a plugin into the app or touches an open design. No check sees the app's dialog: how the fields and the screw's list are drawn, and how a refusal or the reply's notes show there, are checks to make in the app.

## How a case is built

The case stands with its outside corner at Position X, Y, its underside on z = 0, the board's length along X. With the defaults: outside 91 x 62 x 26.6; the split, level with the board's top, at z = 8.6 (floor 2, standoff 5, board 1.6); the ceiling at 24.6.

Every length goes to SolidCraft as text with its unit (`"91 mm"`), every pick (a point on a face or an edge) as plain numbers in millimetres. In order:

1. `component.list` (compact, with body names: the ids taken, and which component is active), then `component.create` with the name `c1 Case 91 x 62 x 26.6` and `parent` the design itself, whichever component is active; it becomes the active component.
2. The base: `solid.box` (the body `c1 Base`), the inside cut out by a `solid.box` with `operation: cut` from the floor's top to 1 mm above the rim, `solid.fillet` on the inside's four upright edges (radius less wall; left out when that is 0) and then on the outside's (left out at radius 0), `plastic.lip` (type `lip`, side `inside`, 1.5 high, half of what the gap leaves of the wall wide) on the rim, four `solid.cylinder` joined as standoffs, four `solid.hole` of type `countersink` from the underside.
3. The cover: `solid.box` (the body `c1 Cover`), the inside cut out from 1 mm below the rim to the ceiling, the two fillets, `plastic.lip` (type `groove`, with the gap), four `solid.cylinder` joined as columns from 0.2 above the board to the ceiling, the corner blocks and webs as joined `solid.box` from above the groove to the ceiling, four `solid.hole` as pilot holes, at most 10 deep.
4. The openings (below): for each cut one to six `solid.box` and `solid.cylinder` with `operation: cut` on the base or the cover, named `c1 Cover Opening 3 Cut 1` (or `Openings 1+2+3` for a merged notch).
5. `body.print_face` on the base's underside and the cover's top (picked above the front wall, where no opening in the top can be); `component.activate.parent` when the design itself was active, else `component.activate` on the component that was (with its placement path when the list gave one).

Before that the plugin reads its data (`storage.get`) and the names of the design's bodies (`component.list`), and afterwards it saves the case (`storage.set`): `{"next_id": 2, "cases": {"c1": {"spec": {...every field...}, "openings": [...], "next_opening": 1, "component": "...", "component_id": 1, "base": "c1 Base", "cover": "c1 Cover", "features": [...]}}}`. The `spec` is Create Case's parameters as built, with the place the case was built at; `openings` each opening as Add Opening took it, with its number; `features` the name of every feature the build made, so that a rebuild removes exactly those. A record without the keys added on 2026-12-05 (`openings`, `next_opening`, `component_id`, `features`) is read as a case without openings whose features are known by their names; the data format stays 1.

The body names are taken from the replies of the commands that made them. An id whose body names are already in the design (the person's own bodies, or a case's bodies renamed), or that a stored case has, is passed over.

**What holds a column.** For each hole, the distance from the inside of the end wall and of the side wall of its corner (the hole's distance from the board's edge plus the clearance). Both within 10 mm: a block fills the corner up to the hole's centre lines. Where the inside corner is round the block is two boxes, with a square of a quarter of the inside radius left out at the very corner, so that no box corner comes near the round outside. Only one within 10 mm: a web as wide as the column to that wall. Blocks and webs start 1.8 above the split, above the groove, so that none stands beside the base's lip.

## Openings

**The walls** are named from the board, once, in `case-math/src/opening.rs` and in the manifest. Seen from above with the board's length along X and its first corner (the one its holes are measured from) at the lower left: **Front** is the long wall at that corner (-Y), **Back** the long wall opposite (+Y), **Left** the short wall at that corner (-X), **Right** the short wall at the far end (+X), **Top** the cover's top. An opening's **position** is measured from the board's first corner to the opening's centre, along the wall (along X on Front and Back, along Y on Left and Right; on the Top along X, with a second position across along Y). Its **lower edge** is measured from the board's top surface, which is where base and cover meet (the split); negative reaches under the board.

**A picked face** sets the wall without a host call: the point SolidCraft sends with the pick (`{type: face, body, index, point}`) is compared with the stored case's outside faces, and the nearest one is the wall (the underside is no wall and is refused). The body picked tells the case. A wall chosen by name stands over the pick.

**How an opening is cut** (`openings_plan`, before anything is built):

| What | How |
|---|---|
| Lower edge 4 mm or more above the split | A closed hole through the cover's wall, in its own shape (a rounded rectangle is two crossing boxes and four cylinders, a slot a box and two cylinders, a round hole one cylinder, a rectangle one box). |
| Lower edge under 4 mm above the split | A **notch**: in the cover from its lower edge up to the opening's top, its two upper corners rounded as the opening's (a round opening becomes a slot with a round top, as the trial case's audio jack); what lies under the split is cut from the base's rim downward, square. A card slot under the board is a notch in the base's rim only. |
| Lower edge above the split but under the lip's top (1.5) | The notch in the cover, and the base's lip taken away under it, else the lip stands in front of the connector. Found on the plan, not in a build: the default opening (lower edge 0) would have left it. Plugin case `opening-at-the-board-s-top`, fit-check. |
| Two notches on one wall with a leg of wall under 4 mm between them | Merged into one notch, as wide as both and as tall as the taller, as deep as the deeper, recomputed from the whole list at every build (chains of three and more merge whatever the order). The reply names each group. This is also what keeps the base from a lone strip of lip or a tab of rim under 3 mm: what would stand between two notches is swallowed. A closed hole joins a notch beside it when less than 4 mm of wall would stand between the hole and the notch's top as well as sideways; two closed holes become one rectangle when less than 1.2 mm stands between them. |
| Top | A plain cut through the cover's top, never merged. |

**Refusals** (each with a message that says what would fit):

| Rule | Where it comes from |
|---|---|
| A wall opening stays on its wall, with a leg of at least 3 mm at each corner measured to the adjoining wall's outside, and clear of the round inside corner | A design rule (the brief's 3 mm). The two corner legs and the strip under the top are what holds the wall across a notch. |
| Not below the floor's upper side | The base's rim stands on the floor. |
| At least 1.2 mm of wall between a closed hole and the underside of the cover's top; 1.5 mm over a notch | The trial case's widest notch (52.5 wide, the USB end) left 1.5 under a 2 mm top and was the weak point named to the owner. SolidCraft cuts thinner strips without complaint; refused rather than warned, since across a notch the wall's ends hang from that strip. A hole merged into a notch is held to 1.5 too. |
| A cut must not go through the wall where a corner block or web joins it (above the groove), nor into a standoff that touches the wall | Cutting either would loosen what holds a screw column. The cuts start 0.5 outside the wall and end 0.05 past its inside, less than the least gap between a column and the wall (the joint gap, 0.1 at the least), so a cut never reaches a column itself. |
| A column or block standing behind an opening is allowed and noted | The rule is about the opening's own cut. Whether the connector's place behind it is free is not known from the opening (it is wider than its connector): the trial board's USB-C socket sits 0.45 from a column that stands 1.75 behind its opening. The reply says where a column stands behind an opening; fit-check measures it for the Pi 4. |
| A Top opening at least 1.2 mm (or the inside corner's radius) from the walls' inside, not over a screw column or what holds it, and not overlapping another | Columns, blocks and webs are joined to the top. |
| At most 20 openings | Each costs up to six commands; the heaviest run is then 165 host calls (below). |

Nothing found in a build cut a wall leg loose: the legs between notches are at least 4 mm by the merge, the corner legs at least 3, and no notch reaches the top. Base and cover came out one body each in every build tried (plugin cases and fit-check).

## Building a case again: Edit Case, Add Opening, Remove Opening

All three change the stored specification and build the case again from it (`build::rebuild`), openings included; nothing is changed in place. In order: `storage.get`; `component.list` (the case's component by its stored id, and the features in it); `timeline.dependents` on the base's and the cover's first feature (`<id> Base Block`, `<id> Cover Block`), which names every feature that would fail without them; anything there the plugin did not make is the person's own. A case whose component no longer sits at the design's origin unturned (the person moved it, or a component it is in) is refused in words at this point (see below). If there is any and Rebuild anyway is not ticked, the run is refused naming them (at most six, then "and N more"), before anything changes. Otherwise `component.activate` on the case's component, one `timeline.delete` of every feature the earlier build made (the list is stored with the case; for a case stored before that, the features whose names start with `<id> Base ` or `<id> Cover `) and the person's dependent ones, the build as Create Case's from the base on, the earlier active component made active again as after Create Case, `component.rename` when the size in the component's name changed (a name the person gave it is kept), `storage.set`. The bodies get their old names back, the case keeps its id and component, and features of the person's own that do not depend on the case stay.

Edit Case takes every field of Create Case; a field left out keeps its stored value (the dialog hook fills the dialog with them). An edited case stays where it stands and the reply says if it now overlaps another. Openings keep their numbers; a number is never given twice in a case. Remove Opening takes one opening away by its number. List Cases changes nothing.

## The rules and where they come from

SolidCraft refuses very little of what cannot be printed or does not fit, and a command it does refuse ends the run and cannot be caught. So every rule is checked in `case-math` before the first command, and most rules are the plugin's own. Each is tied to a native test and to plugin cases at the limit and past it.

| Rule | Where it comes from |
|---|---|
| Every length is rounded to 0.01 mm first | A radius 0.000001 to 0.0002 above the wall, or a floor a hair off the wall, failed in `solid.shell` or `solid.offset_face` (used until 2026-12-05); a hundredth off builds (cases `hundredths-*`). |
| Radius 0, or 0.1 and up | 0.1 builds (`radius-a-tenth`); `solid.fillet` refuses 0, so the fillet is left out. |
| Wall at least 1.6 mm and the joint gap | A printing rule: the lip and the cover's wall beside the groove are each two lines of a 0.4 mm nozzle. SolidCraft made the joint in walls of 0.5, 0.8, 1.0 and 1.2 without complaint. At the limit, wall 1.8 with gap 0.2 and wall 1.7 with gap 0.1 build and slide the gap (`thin-wall`, `thinnest-wall`, fit-check). |
| Floor at least the countersink's depth (M2 0.8, M2.5 1.05, M3 1.3) | The plugin's rule: the countersink stays in the floor. SolidCraft built an M3 countersink in a floor of 0.8, its cone widening inside the standoff. At the limit: `m3-floor-at-the-countersink`, `small-board-thin-floor`. |
| A hole at least max(hole radius, standoff radius - clearance, column radius + gap - clearance) from the board's edge | With the hole 2 from the edge and clearance 1 the M2.5 standoff just touches the wall; the build has the calculated volumes and the cover slides 0.2 (`holes-nearest-the-edge`, fit-check). |
| Each hole within 10 mm of the inside of one of its corner's walls | A design rule: SolidCraft joins a web of any length. At the limit: `holes-at-the-reach`. The refusal names the first-hole distance or the spacing, whichever has to change, with a range. |
| Corner radius at most half the shorter outside side | `solid.fillet` refuses more: on a 91 x 62 outline at 31.01, "the largest radius that fits is 31 mm". At the limit: `radius-half-the-width`. |
| Corner radius no larger than the columns allow: each standoff and column clear of the round inside corner, and each corner of a block or web 0.4 mm inside the round outside | The default case builds to its calculated volumes at 8.4 and the cover slides 0.2 (`radius-largest`, fit-check), as does wall 4 at 12.12; wall 1.8 at 7.4 builds to its calculated volumes without overlap. Past the rule SolidCraft still builds, wrongly: the default at 10.2 came out with the base 0.24 mm³ under and the cover 0.15 mm³ over the calculation (a standoff in the round wall, a block's corner through it), and wall 4 at 13.12 with base and cover overlapping by 0.63 mm³. |
| Room above the board at least 5 mm | The field's range: builds at 5 (columns 4.8 long, pilot holes right through, `lowest-cover`) and at 300 (`tallest-case`). No limit from the column was found. |

A radius whose round inside corners would touch a board with square corners is refused, with the radius and the clearance that would do (`refuses-radius-8-for-a-square-board`, `refuses-radius-with-tight-clearance`; at the limit `radius-largest-square-board`). The makers' drawings give some boards round corners; the board is taken as square until a board's own outline is known.

**The screw table** in `case-math/src/screw.rs` (clearance, pilot and countersink diameters for M2, M2.5 and M3) is marked to be checked against a standard before release. The standoff and column diameters are the project's own.

**Not checked.** Nothing was printed. That a column 300 mm long prints, that a pilot hole of these sizes takes a screw in printed plastic, and that 10 mm is the right reach for a web are judgements, not findings.

## The plugin run

- Host calls (the native tests count them): Create Case 37 for the default, 41 for the heaviest (a floor and a top of their own, blocks of two boxes in all four corners). Building a case again costs the build and 6 or 7 more (`component.list`, two `timeline.dependents`, `component.activate`, `timeline.delete`, `component.rename` when the size changed). The Raspberry Pi 4 case with all eight openings: 54 for an Add Opening or an Edit that keeps the size, 57 for the edit to a board 95 long and a wall of 2.5 (a floor and a top of their own then). The heaviest run found: an edit that changes the size of the heaviest case with twenty rounded holes (six solids each), 165. The manifest's limit is 196, that and nearly a fifth more, under the project's 200; SolidCraft allows 256.
- Time through `plugin.run`, nearly all of it in SolidCraft's commands: Create Case about 2.8 s for the default; the Pi 4 case with all its openings 3.8 to 3.9 s for an Add Opening or an unchanged edit, 6.2 to 6.9 s for the edit to a longer board and a thicker wall; the heaviest run 16 to 24 s (each opening adds about half a second). The manifest's deadline of 5 s is not what this is held to: a run of 4.7 s passed with the deadline set to 1 s, and the heaviest passed with 5 s, so the deadline does not count the time SolidCraft spends in the commands.
- Fuel: Create Case uses 2 to 3 million; the Pi 4 case's edit between 4 and 6 million (stopped at 4, through at 6); the heaviest run between 18 and 21 million (stopped at 18, through at 21). The manifest asks for 50,000,000 (it asked for 10,000,000 until the heaviest run was found to stop at the eleventh opening), 16 MiB and 5 s.
- A refusal is returned as `invalid-input` and is shown after the plugin's name: `Casewright: Wall 0.3 mm is too small: use 1.7 to 10 mm.`

## What SolidCraft does that is easy to get wrong

- **A plain number is read in the design's unit, a pick is always millimetres.** In an inch design a block built with plain numbers was 91 inches long and the picks missed it. Hence lengths as text with the unit (`inch-design`, `cm-design`).
- **`solid.shell` can make a round inside corner a spline, and `plastic.lip` refuses a spline rim.** At wall 2.5 with radius 7.16 or 7.17, 3.5 with 8.17, 4 with 8.67, 5 with 9.67, 8 with 12.67 (and 7.18 built), `plastic.lip` failed with "a rim edge that is a spline". The plugin no longer shells: it cuts the inside out as a box and rounds its upright edges with `solid.fillet`, which gives true arcs (cases `inside-corner-*`). The inside is rounded before the outside: with a large radius the inside box's corner lies outside the rounded block, and its edge is then not there to pick ("is where 2 edges meet").
- **`solid.shell` takes one thickness and refuses a block no taller than its wall** (why the plugin first moved a face with `solid.offset_face` for a floor or top of its own).
- **`plastic.lip` makes a groove `height + gap` deep and `width + gap` wide.** Asked 1.8 deep with gap 0.2, the groove took 2.0 off the wall. The plugin asks for 1.8 less the gap.
- **A web joined after a pilot hole fills part of the hole again.** The cover came out a quarter of a pilot hole heavier at each block. The holes are made last.
- **A body name is used once in a design, in whichever component.** Asked for a name another body has, SolidCraft names the new body `Body1` and says so only in the reply's `created_bodies`. A component's name may be used twice.
- **Two features may have one name, and a pattern then copies the first of them.** `solid.pattern.rectangular` takes feature names only, and a plugin has no command to see which feature names a design has. So the plugin makes each standoff, column and hole on its own and uses no pattern.
- **`timeline.dependents` names the features that change a body wherever they are.** A hole the person cut in `c1 Cover` from the design's top level (not in the case's component) is named in `would_fail` of `c1 Cover Block`, after the plugin's own features; one `timeline.delete` by name takes features of several components at once. After the delete the bodies' names are free again, and the new build's bodies take them (`own-feature-rebuild-anyway`).
- **A package folder must be named after the plugin's id** for `plugin.inspect` and `plugin.run`: a copy of the package in a folder of another name is refused.
- **After `solid.offset_face` the bounding box's lowest z was 0 only to about 1e-14.** The cases compare it with 0 within the test's tolerance.

- **Inside a component placed away from the design's origin, a plugin's build misses its own picks.** In a sub-component moved by 30, 20, 5 and active, the old Create Case failed at its first fillet (`no edge at [0, 0, 4.3]: the nearest edge is 20.012 mm away`); a case whose own component was moved failed in its rebuild with the picks given in the component's frame (`nearest edge 20.072 mm away`) and with them carried into the world (`19.207 mm away`). The same commands sent through `solidcraft-cli run` (not through a plugin) built in the component's frame and found the picks there. So Create Case makes its component in the design itself and makes the earlier component active again (fit-check `made while a moved sub-component is active`), and Edit, Add Opening and Remove Opening refuse a case whose component has been moved or turned, before anything changes, saying where its origin now is (`refuses-edit-of-a-moved-case`, `refuses-opening-on-a-moved-case-by-a-picked-face`). A case moved back to the origin is built again as usual.
- **A saved design does not keep which component was active**: it opens with the design itself active. A plugin case cannot start with a sub-component active, so that case is in the fit-check.
- **The design's first component is grounded**; `occurrence.move` refuses it until `occurrence.ground` with `grounded: false`.

## Working on Casewright

- A limit lives once, in `crates/case-math`, and comes from a build that was tried or is named as a printing or design rule; a comment at the limit says which, and a test holds it.
- Every refusal of a value is decided before the first host call (`entries::a_refusal_makes_no_host_call`). Edit Case, Add Opening and Remove Opening first read the stored case (`storage.get`); the rebuild's own refusal (features of the person's own) needs `component.list` and `timeline.dependents`, which change nothing, and comes before the first command that does (`entries::a_feature_of_the_person_s_own_is_named_and_kept_unless_rebuild_anyway`).
- Messages name the field by its title in the dialog, the value, what is wrong and the range that would do.
- The plugin's id `casewright`, the entry names, the body names (`c1 Base`, `c1 Cover`) and the stored data's shape are what designs and scripts know it by; they do not change without a new `data_format`.
