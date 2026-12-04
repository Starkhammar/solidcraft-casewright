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

# Base and cover of built cases against each other, headless: no overlap, the cover slides the
# joint gap sideways, lifts off and rests on the base (tools/fit-check.py). Takes a few minutes;
# run it alone.
fit-check: build
    python3 tools/fit-check.py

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
