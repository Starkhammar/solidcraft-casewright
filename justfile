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

# Build, then make casewright.zip for Install plugin... (the package without its tests).
#
# A RELEASE build needs the paths remapped, or the builder's home folder ends up inside the
# plugin file:
#
#   RUSTFLAGS="--remap-path-prefix=$HOME=/home/build --remap-path-prefix=$(pwd)=/src" just zip
#
# and then `strings casewright/casewright.wasm | grep -c /Users/` (or /home/<name>/) must say 0.
zip: build
    rm -f casewright.zip
    cd casewright && zip -X -r ../casewright.zip plugin.json casewright.wasm
