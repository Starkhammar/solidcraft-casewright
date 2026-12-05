wasm := "target/wasm32-unknown-unknown/release/casewright_plugin.wasm"

# Compile the plugin and make the component casewright/casewright.wasm.
build:
    cargo build --release --target wasm32-unknown-unknown -p casewright-plugin
    wasm-tools component new {{wasm}} -o casewright/casewright.wasm

# What Install and a run would refuse, without running the plugin.
check: build
    solidcraft-cli plugin check casewright

# Clippy with warnings as errors (native and the wasm build), the native tests, then the plugin's
# cases (casewright/tests/*.json) on SolidCraft, headless.
test: build
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy --release --target wasm32-unknown-unknown -p casewright-plugin -- -D warnings
    cargo test --workspace
    solidcraft-cli plugin test casewright --require-cases

# Base and cover of built cases against each other, headless: one body each, no overlap, the
# cover slides the joint gap sideways, lifts off and rests on the base; with openings too, and
# for the Raspberry Pi 4 against a block model of the board (tools/fit-check.py). Takes about
# ten minutes; run it alone.
fit-check: build
    python3 tools/fit-check.py

# Make again the designs some plugin cases start from (casewright/tests/*.sc: a case with
# openings, two cases, a feature of the person's own, an inch design), headless. Run it when what
# a build makes or stores changes, then `just test`.
fixtures: build
    python3 tools/fixtures.py

# Build, then make casewright.zip for Install plugin... (the package without its tests). For a
# zip that leaves the machine use `just release`: a plain build carries the builder's home folder.
zip: build
    rm -f casewright.zip
    cd casewright && zip -X -r ../casewright.zip plugin.json casewright.wasm

# The zip to hand out: built with the paths remapped, so that neither the builder's home folder
# nor the checkout's path is inside the plugin file, and refused if either still is.
release:
    #!/bin/sh
    set -e
    RUSTFLAGS="--remap-path-prefix=$HOME=/home/build --remap-path-prefix=$(pwd)=/src" just zip
    found=$(strings -a casewright/casewright.wasm | grep -c -F -e "$HOME" -e "$(pwd)" -e "/$(id -un)/" || true)
    if [ "$found" != "0" ]; then
        rm -f casewright.zip
        echo "release: casewright.wasm holds $found home or checkout path(s); casewright.zip removed"
        exit 1
    fi
    echo "release: casewright.zip made, no home or checkout path in casewright.wasm"
