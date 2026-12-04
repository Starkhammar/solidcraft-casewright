# Development

How Casewright is built and tested, the rules of a case and the builds they come from. Everything here was run with `solidcraft-cli` 0.54.1, headless, on 2026-12-04 (Casewright 0.1.0).

## Layout

- `crates/case-math`: the rules, pure Rust without SolidCraft. `field.rs` the number fields of Create Case with their ranges and defaults, `screw.rs` the screw table, `case.rs` a case's derived sizes, what holds each screw column, the volumes and every refusal with its message, `place.rs` where a new case stands among the others.
- `crates/casewright-plugin`: the plugin, compiled to a WebAssembly component. `host.rs` is its view of SolidCraft (a trait, with a fake host for the native tests), `params.rs` reads the parameters, `build.rs` holds the build commands, `store.rs` the plugin's data in the design, `entries.rs` the entries, `manifest.rs` the checks of the manifest. `wit/plugin.wit` is SolidCraft's plugin interface (`craft:plugin@0.2.0`).
- `casewright/`: the package: `plugin.json`, the built `casewright.wasm` (not tracked), and `tests/`, the plugin's cases.
- `tools/fit-check.py`: the check of base against cover (`just fit-check`).

## Build

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `python3` and `solidcraft-cli`.

```
just build      # compile and make casewright/casewright.wasm
just check      # solidcraft-cli plugin check casewright
just test       # clippy (warnings are errors), the native tests, the plugin's cases
just fit-check  # base against cover in twelve built cases; a few minutes, run it alone
just zip        # build, then make casewright.zip
just release    # the zip to hand out
```

`just release` builds with the paths remapped (a plain build carries the builder's home folder inside the plugin file), then searches `casewright.wasm` for the home folder, the checkout's path and the user's name, and removes the zip and fails if it finds any.

## How the tests run

`just test` runs three things, in this order.

1. `cargo clippy` on the workspace with every target, and on the plugin's wasm build, with warnings as errors.
2. `cargo test --workspace`: the native tests. `case-math`'s cover the derived sizes, the volumes against volumes SolidCraft measured, every range at both ends and just outside with its exact message, and each rule that ties fields together, at its limit and a hundredth past it. The plugin's run the entries against a fake host that records every command: the exact parameters of each build command, the ids, the stored record, the move along X, and that a refusal makes no host call. `manifest.rs` holds `casewright/plugin.json` to the code: the fields, titles and defaults are `case-math`'s, each description ends with its range, the schema sets no bounds (so a value out of range reaches the plugin and gets its message), the commands listed are exactly the ones the plugin runs, and the host-call limit is the stated one.
3. `solidcraft-cli plugin test casewright --require-cases`: the cases in `casewright/tests/*.json`, each on a new headless session through the same `plugin.run` the app uses, with the manifest's limits. A building case states the whole reply, the body count, and for each body its name, that it is closed, its bounding box and its volume. The volume is the one `case-math` calculates (the reply carries it), not one copied from a measurement, so each such case holds the build to the calculation within one part in a million. A refusing case states the whole message. Cases that need a design to start from use a `.sc` file beside them: an inch and a centimetre design, a design with one case (`one-case.sc`), one with the person's own bodies named like a case's, and one where a case's base was renamed.

A plugin case cannot run a command after the plugin, so it cannot check one body against the other. `just fit-check` does: it builds twelve cases through `plugin.run` and checks with `inspect.clearance` that base and cover do not overlap, and with `inspect.sweep_clearance` that the cover, moved in +X, -X, +Y and -Y, first meets the base after the joint gap (found: 0.201 for 0.2, 0.101 for 0.1, 0.501 for 0.5; the search stops within 0.002), that it lifts straight off and that it rests on the base. It is not part of `just test`.

Nothing here installs a plugin into the app or touches an open design. No check sees the app's dialog: how the fields and the screw's list are drawn, and how a refusal or the reply's notes show there, are checks to make in the app.

## How a case is built

The case stands with its outside corner at Position X, Y, its underside on z = 0, the board's length along X. With the defaults: outside 91 x 62 x 26.6; the split, level with the board's top, at z = 8.6 (floor 2, standoff 5, board 1.6); the ceiling at 24.6.

Every length goes to SolidCraft as text with its unit (`"91 mm"`), every pick (a point on a face or an edge) as plain numbers in millimetres. In order:

1. `component.create` with the name `c1 Case 91 x 62 x 26.6`; it becomes the active component.
2. The base: `solid.box` (the body `c1 Base`), `solid.fillet` on the four upright edges (left out at radius 0), `solid.shell` from the top face, `solid.offset_face` on the underside when the floor is not as thick as the wall, `plastic.lip` (type `lip`, side `inside`, 1.5 high, half of what the gap leaves of the wall wide) on the rim, four `solid.cylinder` joined as standoffs, four `solid.hole` of type `countersink` from the underside.
3. The cover: `solid.box` (the body `c1 Cover`), fillet, `solid.shell` from the underside, `solid.offset_face` on the top when the top is not as thick as the wall, `plastic.lip` (type `groove`, with the gap), four `solid.cylinder` joined as columns from 0.2 above the board to the ceiling, the corner blocks and webs as joined `solid.box` from above the groove to the ceiling, four `solid.hole` as pilot holes, at most 10 deep.
4. `body.print_face` on the base's underside and the cover's top; `component.activate.parent`.

Before that the plugin reads its data (`storage.get`) and the names of the design's bodies (`component.list`), and afterwards it saves the case (`storage.set`): `{"next_id": 2, "cases": {"c1": {"spec": {...every field...}, "component": "...", "base": "c1 Base", "cover": "c1 Cover"}}}`. The `spec` is Create Case's parameters as built, with the place the case was built at.

The body names are taken from the replies of the commands that made them. An id whose body names are already in the design (the person's own bodies, or a case's bodies renamed), or that a stored case has, is passed over.

**What holds a column.** For each hole, the distance from the inside of the end wall and of the side wall of its corner (the hole's distance from the board's edge plus the clearance). Both within 10 mm: a block fills the corner up to the hole's centre lines. Where the inside corner is round the block is two boxes, with a square of a quarter of the inside radius left out at the very corner, so that no box corner comes near the round outside. Only one within 10 mm: a web as wide as the column to that wall. Blocks and webs start 1.8 above the split, above the groove, so that none stands beside the base's lip.

## The rules and where they come from

SolidCraft refuses very little of what cannot be printed or does not fit, and a command it does refuse ends the run and cannot be caught. So every rule is checked in `case-math` before the first command, and most rules are the plugin's own. Each is tied to a native test and to plugin cases at the limit and past it.

| Rule | Where it comes from |
|---|---|
| Every length is rounded to 0.01 mm first | A radius 0.000001 to 0.0002 above the wall, or a floor a hair off the wall, failed in `solid.shell` or `solid.offset_face`; a hundredth off builds (cases `hundredths-*`). |
| Radius 0, or 0.1 and up | 0.1 builds (`radius-a-tenth`); `solid.fillet` refuses 0, so the fillet is left out. |
| Wall at least 1.6 mm and the joint gap | A printing rule: the lip and the cover's wall beside the groove are each two lines of a 0.4 mm nozzle. SolidCraft made the joint in walls of 0.5, 0.8, 1.0 and 1.2 without complaint. At the limit, wall 1.8 with gap 0.2 and wall 1.7 with gap 0.1 build and slide the gap (`thin-wall`, `thinnest-wall`, fit-check). |
| Floor at least the countersink's depth (M2 0.8, M2.5 1.05, M3 1.3) | The plugin's rule: the countersink stays in the floor. SolidCraft built an M3 countersink in a floor of 0.8, its cone widening inside the standoff. At the limit: `m3-floor-at-the-countersink`, `small-board-thin-floor`. |
| A hole at least max(hole radius, standoff radius - clearance, column radius + gap - clearance) from the board's edge | With the hole 2 from the edge and clearance 1 the M2.5 standoff just touches the wall; the build has the calculated volumes and the cover slides 0.2 (`holes-nearest-the-edge`, fit-check). |
| Each hole within 10 mm of the inside of one of its corner's walls | A design rule: SolidCraft joins a web of any length. At the limit: `holes-at-the-reach`. The refusal names the first-hole distance or the spacing, whichever has to change, with a range. |
| Corner radius at most half the shorter outside side | `solid.fillet` refuses more: on a 91 x 62 outline at 31.01, "the largest radius that fits is 31 mm". At the limit: `radius-half-the-width`. |
| Corner radius no larger than the columns allow: each standoff and column clear of the round inside corner, and each corner of a block or web 0.4 mm inside the round outside | The default case builds to its calculated volumes at 8.4 and the cover slides 0.2 (`radius-largest`, fit-check), as does wall 4 at 12.12; wall 1.8 at 7.4 builds to its calculated volumes without overlap. Past the rule SolidCraft still builds, wrongly: the default at 10.2 came out with the base 0.24 mm³ under and the cover 0.15 mm³ over the calculation (a standoff in the round wall, a block's corner through it), and wall 4 at 13.12 with base and cover overlapping by 0.63 mm³. |
| Room above the board at least 5 mm | The field's range: builds at 5 (columns 4.8 long, pilot holes right through, `lowest-cover`) and at 300 (`tallest-case`). No limit from the column was found. |

The reply carries a note, not a refusal, when the inside corners are so round that a board with square corners does not fit (`radius-8`).

**The screw table** in `case-math/src/screw.rs` (clearance, pilot and countersink diameters for M2, M2.5 and M3) is marked to be checked against a standard before release. The standoff and column diameters are the project's own.

**Not checked.** Nothing was printed. That a column 300 mm long prints, that a pilot hole of these sizes takes a screw in printed plastic, and that 10 mm is the right reach for a web are judgements, not findings.

## The plugin run

- Host calls: 37 for the default case, 41 for the heaviest (a floor and a top of their own, and blocks of two boxes in all four corners; the native tests count them). The manifest's limit is 64: the heaviest and half as much again. SolidCraft allows 256.
- Time through `plugin.run`: about 2.8 s for the default, 1.0 s with square corners, 4.6 to 5.1 s for the slowest cases (a floor and a top of their own, or a thick or thin wall with round inside corners; the slowest seen was wall 10 with radius 10.01); nearly all of it is SolidCraft's `solid.shell`, `solid.offset_face` and `plastic.lip` on round corners. The manifest's deadline of 5 s is not what this is held to: a run of 4.7 s passed with the deadline set to 1 s, so the deadline does not count the time SolidCraft spends in the commands.
- Fuel: a build uses between 2 and 3 million (the heaviest passes with 3,000,000 and is stopped with 2,000,000); the manifest asks for 10,000,000, 16 MiB and 5 s.
- A refusal is returned as `invalid-input` and is shown after the plugin's name: `Casewright: Wall 0.3 mm is too small: use 1.7 to 10 mm.`

## What SolidCraft does that is easy to get wrong

- **A plain number is read in the design's unit, a pick is always millimetres.** In an inch design a block built with plain numbers was 91 inches long and the picks missed it. Hence lengths as text with the unit (`inch-design`, `cm-design`).
- **`solid.shell` takes one thickness and refuses a block no taller than its wall.** For a floor or top of its own the block is made a wall thick at that end, shelled, and the outside face is then moved with `solid.offset_face` (`distance` is along the outward normal).
- **`plastic.lip` makes a groove `height + gap` deep and `width + gap` wide.** Asked 1.8 deep with gap 0.2, the groove took 2.0 off the wall. The plugin asks for 1.8 less the gap.
- **A web joined after a pilot hole fills part of the hole again.** The cover came out a quarter of a pilot hole heavier at each block. The holes are made last.
- **A body name is used once in a design, in whichever component.** Asked for a name another body has, SolidCraft names the new body `Body1` and says so only in the reply's `created_bodies`. A component's name may be used twice.
- **Two features may have one name, and a pattern then copies the first of them.** `solid.pattern.rectangular` takes feature names only, and a plugin has no command to see which feature names a design has. So the plugin makes each standoff, column and hole on its own and uses no pattern.
- **After `solid.offset_face` the bounding box's lowest z is 0 only to about 1e-14.** The cases compare it with 0 within the test's tolerance.

## Working on Casewright

- A limit lives once, in `crates/case-math`, and comes from a build that was tried or is named as a printing or design rule; a comment at the limit says which, and a test holds it.
- Every refusal is decided before the first host call (`entries::a_refusal_makes_no_host_call`).
- Messages name the field by its title in the dialog, the value, what is wrong and the range that would do.
- The plugin's id `casewright`, the entry names, the body names (`c1 Base`, `c1 Cover`) and the stored data's shape are what designs and scripts know it by; they do not change without a new `data_format`.
