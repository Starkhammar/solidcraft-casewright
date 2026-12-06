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
    just hook-check

# The fuel and time of the dialog hook, pinned. (manual-close-with-no-page is there so that the Manual
# entry, which has no hook, is not run with its defaults: drawing a page needs 16 to 24 million fuel.) SolidCraft gives the hook at most 10 million fuel
# and 250 ms (or the entry's own limits, if lower), before the dialog shows its fields and before
# every script run. Here the cases whose hook works hardest run in a copy of the package whose
# fuel is two thirds of that, 6,666,666: a margin of 1.5. A hook (or a run) that grows dearer
# fails here. Add Opening's hook on a board without holes at clearance 10 (opening-*-no-holes-clearance-10,
# the review of 2026-12-05, N1) tried each wall's every quarter millimetre against the pressers,
# over 10 million; now under 3 million, its run 5.4 million. Measured 2026-12-05 (the least fuel each case passes with): mega-2560 4.2 million
# (the Mega with a board on spacers: header and add-on trials, its openings laid out),
# catalogue-pi4-hat 5.5 million, edit-own-feature-refused 1.2 million (Edit Case's hook with Grow
# at's trials; its run is refused after two host calls, so the hook is what is measured). The
# heaviest hook found, a 11.31 x 12.35 board on one pin with clearance 10
# (pins-tiny-board-large-clearance), needs 6.5 million in its hook, but its run needs 8.6 million
# and is left to `plugin test`, which runs every case at 10 million; so is vents-pi4-back (a Pi 4
# with twelve vent slots in its Back wall), whose hook needs under 3 million and its run about 6.9;
# and edit-no-board-to-pi4 (2026-12-06): until then its hook's reply was thrown away (it gave the
# No board case's headers, none, where the Pi 4 offers up only) and its run, of the two fields
# given, needed 6.64 million; now SolidCraft takes the reply and the run, with every field filled
# in, needs 6.88 million (its hook about 2,400 units of work, `dialog::HOOK_BUDGET`). The 250 ms is held in every
# case: a hook past it fails the case with `exhausted`.
# Since the tenth review the hook runs within a budget of work (dialog::HOOK_BUDGET, at most about
# 5.9 million fuel; docs/development.md): hook-* and edit-to-due-hook are the dearest inputs its sweep
# (budget_sweep in dialog.rs) found, and the two campaign cases (seed 31) that went over 10 million.
# Then tools/hook-run.py: real plugin.run calls through Create Case, Edit Case and Add Opening on a
# Raspberry Pi 4, which pass only when SolidCraft took the hook's reply (0.1.0's `enum` fields had
# every reply thrown away, unseen headless; the review of the 0.1.0 release).
hook-check: build
    #!/bin/sh
    set -e
    pkg=target/hook-check/casewright
    rm -rf target/hook-check
    mkdir -p $pkg/tests
    cp casewright/casewright.wasm $pkg/
    jq -c '.runtime.limits.fuel = 6666666' casewright/plugin.json > $pkg/plugin.json
    for case in mega-2560 catalogue-pi4-hat edit-own-feature-refused own-feature-refused pi4-remove-opening opening-no-holes-clearance-10 opening-narrow-no-holes-clearance-10 custom-from-pi4-connector edit-to-custom-from-pico-hook edit-to-custom-from-nano-every-hook edit-to-nano-every-hook hook-feather-fan-extra-room-vents-left hook-pico-clearance-0.68-headers-none-not-offered hook-nano-33-ble-vents-front hook-nano-every-vents-left hook-nano-33-iot-fan-extra-room edit-to-due-hook hook-campaign-custom-nine-openings hook-campaign-custom-vents-back manual-close-with-no-page; do
        cp casewright/tests/$case.json $pkg/tests/
        design=$(jq -r '.design // empty' casewright/tests/$case.json)
        if [ -n "$design" ]; then cp casewright/tests/$design $pkg/tests/; fi
    done
    echo "hook-check: the hook's heaviest cases with fuel 6666666 (the hook's 10 million times 2 / 3)"
    solidcraft-cli plugin test $pkg
    echo "hook-check: SolidCraft takes the hook's reply (narrowed choices refused, its defaults filled in)"
    python3 tools/hook-run.py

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
    cd casewright && zip -X -r ../casewright.zip plugin.json casewright.wasm icons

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
