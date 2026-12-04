# Casewright for SolidCraft

A plugin for the SolidCraft CAD app that makes 3D-printable cases for electronics boards.

**State: early development.** Version 0.1.0 is not released and makes only the plain body of a case. The lid, the standoffs, the openings and the board presets are still to come.

## What works now

**Create Case** makes one body, an open-topped tray, from the room you want inside it:

| Field | Default | Range |
|---|---|---|
| Inside length | 87 mm | 10 to 400 mm |
| Inside width | 58 mm | 10 to 400 mm |
| Inside height | 33 mm | 5 to 300 mm |
| Wall | 2 mm | 0.8 to 10 mm |
| Floor | 2 mm | 0.8 to 10 mm |
| Outside corner radius | 3 mm | 0 to 50 mm, and at most half the shorter outside side |

The body is named `c1 Body` (then `c2 Body`, and so on). Its inside corner stands at the origin and its underside on z = 0. A value outside its range is refused before anything is built, with a message that names the field, the value and the range: `Wall 0.3 mm is too small: use 0.8 to 10 mm.`

## Build and test

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, and `solidcraft-cli` 0.54.1.

```
just build   # compile and make casewright/casewright.wasm
just check   # what SolidCraft's Install would refuse
just test    # clippy, the native tests and the plugin's cases on SolidCraft (headless)
just zip     # casewright.zip for Install plugin...
```

See [docs/development.md](docs/development.md) for how the tests run and what was verified on SolidCraft.

## Licence

MIT, see [LICENSE](LICENSE).
