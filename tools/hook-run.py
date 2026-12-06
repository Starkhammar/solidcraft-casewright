#!/usr/bin/env python3
"""The dialog hook's reply on SolidCraft itself, headless: real `plugin.run` calls through every
entry with a hook (Create Case, Edit Case, Add Opening), each on a catalogue board.

SolidCraft calls the hook once before a script's run and takes its reply whole or not at all. A
reply it does not take (0.1.0: choice fields declared with `enum`, "hook choices need schema
oneOf consts") left no trace headless in 0.56.0: no line on stderr, the run going on with the
plain schema. So each case here asks for what only a reply SolidCraft took gives:

- a value outside the choices the hook narrowed is refused by SolidCraft itself, before the
  plugin runs ("`board_screw` is outside the dialog hook's available choices");
- a default the hook gives fills a field left out (a HAT's spacers: 11 mm, not the schema's 8).

A case also fails when stdout or stderr says the hook's reply was ignored or holds an input
SolidCraft calls invalid. The hints (the live line, greyed fields) come in the same reply and
cannot be read headless; the native tests in dialog.rs hold their text.

`python3 tools/hook-run.py [package folder]`, default casewright/; run by `just hook-check`.
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TESTS = os.path.join(ROOT, "casewright", "tests")
PI4 = "Raspberry Pi 4 Model B (complete)"
S2 = "Custom (from LOLIN S2 mini)"
PICO = "Custom (from Raspberry Pi Pico, Pico W, Pico 2)"
PI4_FROM = "Custom (from Raspberry Pi 4 Model B)"
EVERY = "Custom (from Arduino Nano Every)"
OUTSIDE = "is outside the dialog hook's available choices"
# what SolidCraft says when it throws a hook's reply away, or refuses an input
BAD = ["hook reply ignored", "invalid input"]

# (name, entry, params, what the run starts from: a design, a list of (entry, params) run before
# it, or None; what must come back)
CASES = [
    # Create Case, the Pi 4: its 2.7 mm holes take M2 and M2.5 only; headers up only
    ("create-pi4-screw-m3", "create", {"board": PI4, "board_screw": "M3"}, None, {"refused": f"`board_screw` {OUTSIDE}"}),
    ("create-pi4-headers-down", "create", {"board": PI4, "headers": "down"}, None, {"refused": f"`headers` {OUTSIDE}"}),
    # a HAT on it: the hook's default spacing, 11 mm, fills the field left out
    ("create-pi4-hat", "create", {"board": PI4, "addon": "HAT", "board_screw": "M2.5"}, None,
     {"note": "The HAT stands on spacers 11 mm long"}),
    # Edit Case on a Pi 4 case of the catalogue: the same narrowing
    ("edit-pi4-headers-down", "edit", {"case": "c1", "headers": "down"}, "catalogue-pi4-plain.sc", {"refused": f"`headers` {OUTSIDE}"}),
    ("edit-pi4-screw-m3", "edit", {"case": "c1", "board_screw": "M3"}, "catalogue-pi4-plain.sc", {"refused": f"`board_screw` {OUTSIDE}"}),
    ("edit-pi4-screw-m2", "edit", {"case": "c1", "board_screw": "M2"}, "catalogue-pi4-plain.sc", {"result": {"case": "c1"}}),
    # Add Opening on that case: every connector of the Pi 4 is open, so my own only
    ("opening-pi4-connector-open", "opening", {"case": "c1", "connector": "micro-HDMI 0"}, "catalogue-pi4-plain.sc",
     {"refused": f"`connector` {OUTSIDE}"}),
    # Custom (from a board): the hook gives the board screw its holes pass (the LOLIN S2 mini's
    # 2 mm holes: M2), in Create Case and in Edit Case from a Pi 4 case with M2.5; 0.1.1 at first
    # gave nothing there, so the schema's M2.5 (Create) or the case's (Edit) was refused for them
    ("create-custom-from-s2-mini", "create", {"board": S2}, None,
     {"note": "with M2 screws from below", "result": {"component": "c1 Case 45.8 x 31.4 x 26.6"}}),
    ("create-custom-from-s2-mini-screw-m2.5", "create", {"board": S2, "board_screw": "M2.5"}, None,
     {"refused": f"`board_screw` {OUTSIDE}"}),
    ("edit-pi4-to-custom-from-s2-mini", "edit", {"case": "c1", "board": S2}, "catalogue-pi4-plain.sc",
     {"note": "with M2 screws from below", "result": {"case": "c1"}}),
    ("edit-pi4-to-custom-from-pico", "edit", {"case": "c1", "board": "Custom (from Raspberry Pi Pico, Pico W, Pico 2)"}, "catalogue-pi4-plain.sc",
     {"note": "with M2 screws from below", "result": {"component": "c1 Case 68 x 27 x 28"}}),
    # Custom (from a board) with a screw of the person's own: Create Case builds it, and Edit Case
    # with the board unchanged keeps it and the size (the review of the Custom-from fix: the
    # hook gave the board's own M2 as the default of every edit, so `{case: c1}` alone shrank
    # the Pico case with M3 from 69.8 to 68 mm and the Nano Every's with M2.5 from 61.08 to 60.18)
    ("create-custom-from-pico-m3", "create", {"board": PICO, "board_screw": "M3"}, None,
     {"note": "with M3 screws from below", "result": {"component": "c1 Case 69.8 x 27 x 26"}}),
    ("edit-custom-from-pico-m3-keeps-it", "edit", {"case": "c1"}, [("create", {"board": PICO, "board_screw": "M3"})],
     {"note": "with M3 screws from below", "result": {"component": "c1 Case 69.8 x 27 x 26"}}),
    ("edit-custom-from-pico-m3-room-above", "edit", {"case": "c1", "room_above": 12}, [("create", {"board": PICO, "board_screw": "M3"})],
     {"note": "with M3 screws from below", "result": {"component": "c1 Case 69.8 x 27 x 22"}}),
    ("edit-custom-from-nano-every-m2.5-keeps-it", "edit", {"case": "c1"}, [("create", {"board": EVERY, "board_screw": "M2.5"})],
     {"note": "with M2.5 screws from below", "result": {"component": "c1 Case 61.08 x 23.78 x 26.6"}}),
    # Edit Case of a Custom (from <board>) case with a board field of the person's own keeps it (the
    # review of 0.1.1, 2026-12-06: the hook gave the board's own values as Edit Case's defaults,
    # so these became 91 x 62, 68 and 59.34, and the Pi 4 with 3.4 mm holes and M3 was refused)
    ("edit-custom-from-pi4-length-90-room-above", "edit", {"case": "c1", "room_above": 12}, [("create", {"board": PI4_FROM, "board_length": 90})],
     {"result": {"component": "c1 Case 96 x 62 x 22.6"}}),
    ("edit-custom-from-pi4-length-90-keeps-it", "edit", {"case": "c1"}, [("create", {"board": PI4_FROM, "board_length": 90})],
     {"result": {"component": "c1 Case 96 x 62 x 26.6"}}),
    ("edit-custom-from-pico-length-90-keeps-it", "edit", {"case": "c1"}, [("create", {"board": PICO, "board_length": 90})],
     {"result": {"component": "c1 Case 107 x 27 x 26"}}),
    ("edit-custom-from-uno-width-60-keeps-it", "edit", {"case": "c1"}, [("create", {"board": "Custom (from Arduino Uno R3)", "board_width": 60})],
     {"result": {"component": "c1 Case 74.58 x 66 x 26.6"}}),
    ("edit-custom-from-pi4-holes-3.4-m3-keeps-it", "edit", {"case": "c1", "room_above": 12}, [("create", {"board": PI4_FROM, "hole_diameter": 3.4, "board_screw": "M3"})],
     {"result": {"component": "c1 Case 91 x 62 x 22.6"}}),
    # Create Case's run reads what the hook's live line does: the NodeMCU's holes left out for its
    # headers (as read_create starts it), corner columns with M2 (the review of 0.1.1: the hook's
    # own hole list gave 54.26 x 31.4); the BeagleBone's standoff on its 1.58 mm thickness, 6.75
    # (the hook's 6.76 from 1.575 made it 28.34 high)
    ("create-custom-from-nodemcu-m2", "create", {"board": "Custom (from NodeMCU V2 (Amica))", "board_screw": "M2"}, None,
     {"result": {"component": "c1 Case 54.26 x 36.9 x 26.6"}}),
    ("create-beaglebone-black", "create", {"board": "BeagleBone Black (size and holes)"}, None,
     {"result": {"component": "c1 Case 92.36 x 60.61 x 28.33"}}),
    # a script's M2.5 for the Pico is built as given (the hook's one call cannot tell it from the
    # schema's, so 0.1.0 built M2, 68 mm; a run never replaces a screw given)
    ("create-custom-from-pico-m2.5-given", "create", {"board": PICO, "board_screw": "M2.5"}, None,
     {"note": "with M2.5 screws from below", "result": {"component": "c1 Case 68.9 x 27 x 26"}}),
    # a case started from the Pi 4 has none open: offered, and made
    ("opening-custom-from-pi4-connector", "opening", {"case": "c1", "connector": "micro-HDMI 0"}, "custom-from-pi4.sc",
     {"result": {"opening": 1, "openings": [{"above": -2.5, "height": 8.0, "made": "notch in base and cover", "number": 1, "position": 26.0,
                                             "rounding": 1.0, "shape": "rounded rectangle", "wall": "Front", "width": 13.0}]}}),
]


# The sweep (the review of 0.1.1, 2026-12-06): ten boards of the catalogue and ten Custom (from
# <board>), each with one field of the person's own, made with Create Case and then edited with
# nothing changed and with Room above only: every stored field (Room above aside, when given),
# the outside's length and width and the screw stay as they were.
SWEEP = [
    {"board": "Raspberry Pi 4 Model B (complete)", "standoff_height": 7},
    {"board": "Raspberry Pi Pico, Pico W, Pico 2 (complete)", "clearance": 1.5},
    {"board": "Arduino Uno R3 (size and holes)", "board_thickness": 1.2},
    {"board": "Arduino Nano (complete)", "room_above": 20},
    {"board": "Arduino Nano Every (size and holes)", "standoff_height": 7},
    {"board": "LOLIN D1 mini V4 (size and holes)", "clearance": 1.5},
    {"board": "ESP32-DevKitC V4 (WROOM-32E) (size and holes)", "board_thickness": 1.2},
    {"board": "Adafruit Feather (size and holes)", "room_above": 20},
    {"board": "Seeed Studio XIAO (size and holes)", "standoff_height": 7},
    {"board": "BeagleBone Black (size and holes)", "clearance": 1.5},
    {"board": PI4_FROM, "board_length": 90},
    {"board": PICO, "board_width": 60},
    {"board": "Custom (from Arduino Uno R3)", "hole_diameter": 3.4, "board_screw": "M3"},
    {"board": "Custom (from Arduino Nano)", "board_length": 90},
    {"board": "Custom (from Arduino Nano Every)", "board_width": 30},
    {"board": "Custom (from LOLIN D1 mini V4)", "overhang": 2},
    {"board": "Custom (from ESP32-DevKitC V4 (WROOM-32E))", "board_screw": "M2"},
    {"board": "Custom (from Adafruit Feather)", "board_length": 60},
    {"board": "Custom (from Seeed Studio XIAO)", "hole_diameter": 3.4, "board_screw": "M3"},
    {"board": "Custom (from BeagleBone Black)", "board_width": 58},
]


def sweep_one(package, approved, create):
    """What is wrong with one start of the sweep, or None."""
    step = lambda entry, params: {"command": "plugin.run", "params": {"path": package, "approval": approved, "entry": entry, "params": params}}
    stored = {"command": "storage.get", "params": {"plugin": "casewright"}}
    edits = [{"case": "c1"}, {"case": "c1", "room_above": 12}]
    script = [step("create", create), stored]
    for edit in edits:
        script += [step("edit", edit), stored]
    out = subprocess.run(["solidcraft-cli", "run", "-", "--results", "--quiet"], input=json.dumps(script), capture_output=True, text=True)
    said = (out.stdout + out.stderr).lower()
    if any(bad in said for bad in BAD):
        return f"SolidCraft says {(out.stdout + out.stderr).strip()[-300:]}"
    try:
        reply = json.loads(out.stdout)
    except json.JSONDecodeError:
        return f"no JSON reply: {(out.stdout + out.stderr).strip()[-300:]}"
    if isinstance(reply, dict):
        return f"refused: {reply.get('error')}"
    # (storage.get's reply is the step's result itself; plugin.run's has the entry's in `result`)
    spec = lambda i: reply[i]["document"]["cases"]["c1"]["spec"]
    size = lambda i: reply[i]["result"]["component"].rsplit(" x ", 1)[0]
    before = spec(1)
    for k, edit in enumerate(edits):
        made, after = 2 + 2 * k, spec(3 + 2 * k)
        changed = [f"{key} {before[key]} -> {after.get(key)}" for key in before if key not in edit and after.get(key) != before[key]]
        if changed:
            return f"{edit}: {', '.join(changed)}"
        if size(made) != size(0):
            return f"{edit}: {reply[0]['result']['component']} -> {reply[made]['result']['component']}"
    return None


def approval(package):
    out = subprocess.run(["solidcraft-cli", "exec", "plugin.inspect", json.dumps({"path": package})],
                         capture_output=True, text=True, check=True)
    return json.loads(out.stdout)["approval"]


def run_case(package, approved, entry, params, design):
    step = lambda entry, params: {"command": "plugin.run", "params": {"path": package, "approval": approved, "entry": entry, "params": params}}
    before = design if isinstance(design, list) else []
    script = [step(e, p) for e, p in before] + [step(entry, params)]
    args = ["solidcraft-cli", "run", "-", "--results", "--quiet"]
    if isinstance(design, str):
        args += ["--in", os.path.join(TESTS, design)]
    out = subprocess.run(args, input=json.dumps(script), capture_output=True, text=True)
    return out.returncode, out.stdout, out.stderr


def check(expect, code, stdout, stderr):
    """What is wrong with one run, or None."""
    said = (stdout + stderr).lower()
    for bad in BAD:
        if bad in said:
            return f"SolidCraft says {bad!r}: {(stdout + stderr).strip()[-400:]}"
    try:
        reply = json.loads(stdout)
    except json.JSONDecodeError:
        return f"no JSON reply (exit {code}): {(stdout + stderr).strip()[-400:]}"
    # --results: the steps' results, or {results, error: {step, command, error}} when a step failed
    if isinstance(reply, list):
        reply = {"results": reply}
    error = (reply.get("error") or {}).get("error")
    if "refused" in expect:
        if code == 0 or not error or expect["refused"] not in error:
            return f"not refused by the hook's choices (exit {code}): {error or 'the run went on'}"
        return None
    if code != 0 or error:
        return f"refused (exit {code}): {error}"
    result = reply["results"][-1]["result"]
    if "note" in expect:
        notes = result.get("notes", [])
        if not any(expect["note"] in n for n in notes):
            return f"no note with {expect['note']!r}: {notes}"
    for key, value in expect.get("result", {}).items():
        if result.get(key) != value:
            return f"{key} is {json.dumps(result.get(key))}, not {json.dumps(value)}"
    return None


def main():
    package = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "casewright"))
    approved = approval(package)
    failed = 0
    for name, entry, params, design, expect in CASES:
        why = check(expect, *run_case(package, approved, entry, params, design))
        if why:
            failed += 1
            print(f"FAIL  {name}: {why}")
        else:
            print(f"ok    {name}")
    print(f"hook-run: {len(CASES) - failed} of {len(CASES)} passed")
    from concurrent.futures import ThreadPoolExecutor
    with ThreadPoolExecutor(4) as pool:
        found = list(pool.map(lambda create: sweep_one(package, approved, create), SWEEP))
    for create, why in zip(SWEEP, found):
        print(f"{'FAIL ' if why else 'ok   '} sweep {json.dumps(create)}{': ' + why if why else ''}")
    swept = sum(1 for why in found if why)
    print(f"hook-run sweep: {len(SWEEP) - swept} of {len(SWEEP)} kept every stored field and the size")
    sys.exit(1 if failed or swept else 0)


if __name__ == "__main__":
    main()
