# Development

How Casewright is built and tested, and what was verified on SolidCraft. Everything here was run with `solidcraft-cli` 0.54.1, headless, on 2026-12-04 (Casewright 0.1.0, the skeleton).

## Layout

- `crates/case-math`: the rules, pure Rust without SolidCraft: the fields of Create Case with their ranges and defaults, the sizes that follow, every refusal with its message.
- `crates/casewright-plugin`: the plugin, compiled to a WebAssembly component. `host.rs` is its view of SolidCraft (a trait, with a fake host for the native tests), `build.rs` the build commands, `store.rs` the plugin's data in the design, `entries.rs` the entries, `manifest.rs` the checks of the manifest. `wit/plugin.wit` is SolidCraft's plugin interface (`craft:plugin@0.2.0`).
- `casewright/`: the package: `plugin.json`, the built `casewright.wasm` (not tracked), and `tests/`, the plugin's cases.

## Build

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just` and `solidcraft-cli`.

```
just build   # compile and make casewright/casewright.wasm
just check   # solidcraft-cli plugin check casewright
just test    # clippy (warnings are errors), the native tests, the plugin's cases
just zip     # build, then make casewright.zip
```

A release build is made with the paths remapped, or the builder's home folder ends up inside the plugin file:

```
RUSTFLAGS="--remap-path-prefix=$HOME=/home/build --remap-path-prefix=$(pwd)=/src" just zip
strings casewright/casewright.wasm | grep -c "$HOME"    # must say 0
```

## How the tests run

`just test` runs three things, in this order.

1. `cargo clippy` on the workspace with every target, and on the plugin's wasm build, with warnings as errors.
2. `cargo test --workspace`: the native tests. `case-math`'s cover the derived sizes, the volume against volumes SolidCraft measured, every range at both ends and just outside with its exact message, and the rule that ties the corner radius to the outline. The plugin's run the entries against a fake host that records every command: the exact parameters of each build command, the ids, the stored counter, and that a refusal makes no host call. `manifest.rs` holds `casewright/plugin.json` to the code: the fields, titles and defaults are `case-math`'s, each description ends with its range, the schema sets no bounds (so a value out of range reaches the plugin and gets its message), and the commands listed are exactly the ones the plugin runs.
3. `solidcraft-cli plugin test casewright --require-cases`: the cases in `casewright/tests/*.json`, each on a new headless session through the same `plugin.run` the app uses, with the manifest's limits. A building case states the reply, the body count, the volume calculated from the sizes (not copied from a run) and the body's bounding box; a refusing case states the whole message. `second-case` starts from `one-case.sc`, the design `create-default` leaves (`solidcraft-cli plugin test casewright --out DIR` keeps each case's design), and gets `c2`.

Nothing here installs a plugin into the app or touches an open design. No check sees the app's dialog: that the entry shows as "Create Case" (the manifest gives the entry's schema that title), where the descriptions with their ranges are drawn, and that a refusal shows in the dialog as it does headless are checks to make in the app.

## What was verified on SolidCraft 0.54.1

The body is built with plain numbers (no design parameters), as these commands; the default case:

```json
{"command": "solid.box", "params": {"corner": [-2, -2, 0], "length": 91, "width": 62, "height": 35, "name": "c1 Block", "body_name": "c1 Body"}}
{"command": "solid.fillet", "params": {"edges": [[-2, -2, 17.5], [89, -2, 17.5], [-2, 60, 17.5], [89, 60, 17.5]], "radius": 3, "body": "c1 Body", "name": "c1 Corners"}}
{"command": "solid.shell", "params": {"faces": [[43.5, 29, 35]], "thickness": 2, "body": "c1 Body", "name": "c1 Shell"}}
```

and, only when the floor is not as thick as the wall (here floor 3: the block stands on z = 1 and is 35 tall):

```json
{"command": "solid.offset_face", "params": {"faces": [[43.5, 29, 1]], "distance": 1, "body": "c1 Body", "name": "c1 Floor"}}
```

**The floor.** `solid.shell` takes one thickness, so the shell's floor is as thick as its walls. For a floor of its own the block is made `wall + inside height` tall, stood at z = `floor - wall`, shelled, and its underside is then moved to z = 0 with `solid.offset_face` (`distance` is along the face's outward normal: positive makes the floor thicker, negative thinner). Moving the floor's inside face instead also builds, but then the shell meets a block lower than its own wall in a low case with a thick wall: inside 10 x 10 x 5, wall 10, floor 0.8 is a block 5.8 tall and `solid.shell` refuses it (`invalid input: shell: the wall is too thick: it leaves no room inside the body`). With the underside moved, that case builds (plugin case `smallest-case-thickest-wall`).

**Builds tried** (inside length, width, height, wall, floor, radius; each built as one closed body whose measured volume equals the calculated one to 0.0001 mm³ or better):

| Case | Result |
|---|---|
| 87 58 33 2 2 3 (the defaults) | 30709.929 mm³, 19 faces |
| radius 0 | 30952.000, 11 faces |
| radius 0.01, 0.1, 1, 2, 2.01 with wall 2 | all build; inside corners sharp up to radius = wall, round above |
| radius 30.99, 31 (half the 62 mm outside width) | build; at 31 the short ends are half circles |
| radius 31.01 | refused by `solid.fillet`: `the fillet is larger than the faces beside its edges allow ... the largest radius that fits is 31 mm` |
| wall 0.8, floor 10, radius 29.8 (half of 59.6) | builds; radius 31 refused, `the largest radius that fits is 29.8 mm` |
| floor 3 with wall 2 at radius 0, 1, 2, 3; floor 0.8 at radius 0 and 3 | all build |
| floor 5, radius 31 | builds |
| wall 10, floor 0.8, radius 5, 12, 39 | all build |
| 10 10 5, wall 10: floor 10 at radius 15; floor 0.8 at radius 0, 3, 15 | all build |
| 10 10 5, wall 0.8, floor 0.8 or 10, radius 5.8 | build |
| 400 400 300, wall and floor 0.8 or 10 in all four pairings, radius 50 | all build |
| 400 10 300, wall 10, floor 0.8, radius 15; wall 0.8, floor 10, radius 5.8 | build |

So the only cross-field limit found is the radius against half the shorter outside side; the wall sets no limit on the radius. Both are tied to tests in `case-math` (`the_radius_stops_at_half_the_shorter_outside_side`, `any_radius_goes_with_any_wall`) and to plugin cases.

**The plugin run** (the spike ran no plugin):

- A default Create Case makes 5 host calls (`storage.get`, box, fillet, shell, `storage.set`), 6 with a floor of its own, 4 at radius 0 with the wall's floor (the native tests count them). Seen on the host by lowering `runtime.limits.host_calls` in a copy of the package: the default passes with 5 and is stopped with 4.
- It takes about 0.7 s (683 to 709 ms through `plugin.run`), nearly all of it `solid.shell` with round inside corners; 0.09 s at radius 0; about 1.3 s with a floor of its own (`solid.offset_face` takes 0.6 to 0.9 s on a body with round inside corners). The largest times seen were 2.5 to 3 s (radius at half the width with a floor of its own, or the largest case with thin walls).
- It uses between 100,000 and 300,000 fuel (passes with 300,000, stopped with 100,000); the manifest asks for 10,000,000, 16 MiB, 5 s of guest time and 32 host calls.
- The counter is kept in the plugin's main document (`{"next_id": 2}` after the first case; `storage@0.1`, `runtime.data_format` 1) and is saved in a `.sc` design as `plugins/casewright/data.json`.
- A refusal is returned as `invalid-input` and is shown after the plugin's name: `Casewright: Wall 0.3 mm is too small: use 0.8 to 10 mm.`

## Where SolidCraft differed from the spike and the documents

- **The spike's floor was the wall's.** The spike's body is shelled with the wall's thickness and its floor parameter only makes the block taller, so its floor is as thick as its wall whatever the floor parameter says, and the room inside grows instead. It does not say how to make a floor of another thickness; `solid.offset_face` on the underside is this project's answer (above).
- **`solid.shell` refuses a block no taller than its wall**, which the spike met only as "wall 40" on the reference case. It matters for low cases with thick walls, and is why the underside is moved and not the floor's inside face.
- **After `solid.offset_face` the bounding box's lowest z is 0 only to about 1e-15** (seen from -1.5e-14 to 2e-15). The cases compare it with 0 within the test's tolerance.

Everything else the spike says about the body held: fillet before shell, radius 0 refused by `solid.fillet` (so the fillet is left out), any radius against any wall, half the shorter side as the largest radius.

## Working on Casewright

- A limit lives once, in `crates/case-math`, and comes from a build that was tried; a comment at the limit says which, and a test holds it.
- A command SolidCraft refuses ends the run and cannot be caught, so every refusal is decided before the first host call (`entries::a_refusal_makes_no_host_call`).
- Messages name the field by its title in the dialog, the value and the whole range: `Wall 0.3 mm is too small: use 0.8 to 10 mm.`
- The plugin's id `casewright`, the entry names and the body names (`c1 Body`) are what designs and scripts know it by; they do not change.
