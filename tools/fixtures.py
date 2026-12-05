#!/usr/bin/env python3
"""Makes the designs some plugin cases start from (casewright/tests/*.sc), headless on SolidCraft.

A plugin case runs one entry on one design, so a case about a case that already has openings,
or a feature of the person's own, needs a design that holds them. Each design below is built by
running the plugin's entries (and, for the person's own feature, a command) and saving the
result. Run it again (`just fixtures`) when what a build makes or what it stores changes, then
`just test`.
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLUGIN = os.path.join(ROOT, "casewright")
TESTS = os.path.join(PLUGIN, "tests")

# The Raspberry Pi 4 B's connectors, from the maker's drawing and DXF (centres along the edge,
# heights above the board), each opening with room round the plug, as in the trial case and in
# case-math's tests. Room above the board 18: the USB stacks stand 16 high.
PI4_OPENINGS = [
    {"wall": "Front", "position": 11.2, "width": 13, "above": -2.15, "height": 7.5},  # USB-C
    {"wall": "Front", "position": 26.0, "width": 13, "above": -2.5, "height": 8},  # micro-HDMI 0
    {"wall": "Front", "position": 39.5, "width": 13, "above": -2.5, "height": 8},  # micro-HDMI 1
    {"wall": "Front", "shape": "round", "position": 54, "width": 7, "above": -0.5},  # audio jack
    {"wall": "Right", "position": 9, "width": 15.5, "above": -0.5, "height": 17},  # USB 2 stack
    {"wall": "Right", "position": 27, "width": 15.5, "above": -0.5, "height": 17},  # USB 3 stack
    {"wall": "Right", "position": 45.75, "width": 17, "above": -0.5, "height": 14.5},  # Ethernet
    {"wall": "Left", "shape": "rectangle", "position": 28, "width": 14, "above": -5.6, "height": 4},  # microSD
]
PI4_CASE = {"room_above": 18}


def run(entry, params=None):
    return ("plugin", entry, params or {})


FIXTURES = {
    # the Pi 4 case with seven of its openings (all but the card slot), and with all eight
    "pi4-seven-openings.sc": (None, [run("create", PI4_CASE)] + [run("opening", o) for o in PI4_OPENINGS[:7]]),
    "pi4.sc": (None, [run("create", PI4_CASE)] + [run("opening", o) for o in PI4_OPENINGS]),
    # two default cases, the second moved along X beside the first
    "two-cases.sc": (None, [run("create"), run("create")]),
    # a case with a hole in its back wall, and a hole of the person's own in its cover's top
    "own-feature.sc": (None, [
        run("create"),
        run("opening", {"wall": "Back", "position": 30, "width": 10, "above": 5, "height": 5}),
        {"command": "solid.hole", "params": {"position": ["45.5 mm", "31 mm", "26.6 mm"], "diameter": "3 mm", "depth": "2 mm",
                                             "targets": ["c1 Cover"], "name": "My Vent"}},
    ]),
    # a default case whose component the person moved by 30, 20, 5
    "moved-case.sc": (None, [
        run("create"),
        {"command": "occurrence.ground", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "grounded": False}},
        {"command": "occurrence.move", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "space": "world", "translate": [30, 20, 5]}},
    ]),
    # a default case turned a quarter about Z and moved by 100, 10, 0
    "turned-case.sc": (None, [
        run("create"),
        {"command": "occurrence.ground", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "grounded": False}},
        {"command": "occurrence.move", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "space": "world", "axis": [0, 0, 1],
                                                  "angle": "90 deg", "origin": [0, 0, 0]}},
        {"command": "occurrence.move", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "space": "world", "translate": [100, 10, 0]}},
    ]),
    # a default case put in a component of the person's own, moved by 50, -40, 10, and turned a
    # quarter about Z in it
    "case-in-a-moved-component.sc": (None, [
        run("create"),
        {"command": "occurrence.ground", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "grounded": False}},
        {"command": "component.create", "params": {"name": "Sub", "parent": 0, "activate": False}},
        {"command": "occurrence.move", "params": {"occurrence": "Sub:1", "space": "world", "translate": [50, -40, 10]}},
        {"command": "occurrence.reparent", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "parent": "Sub"}},
        {"command": "occurrence.move", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "space": "local", "axis": [0, 0, 1],
                                                  "angle": "90 deg", "origin": [0, 0, 0]}},
    ]),
    # boards with too few holes (board data in tests/d1-mini.json and tests/xiao-no-holes.json):
    # a Wemos D1 mini (two holes at one end) and a Seeed XIAO (none)
    "d1-mini.sc": (None, [run("create", {"board_length": 34.3, "board_width": 25.4, "holes": "list",
                                          "hole_list": "31.01, 2.5; 31.01, 22.9", "hole_diameter": 2.0, "board_screw": "M2"})]),
    "xiao.sc": (None, [run("create", {"board_length": 20.955, "board_width": 17.78, "holes": "none", "board_screw": "M2"})]),
    # the XIAO with an opening for a USB-C plug's moulding (12.5 x 7) in its Left wall
    "xiao-usb-c.sc": (None, [run("create", {"board_length": 20.955, "board_width": 17.78, "holes": "none", "board_screw": "M2"}),
                             run("opening", {"wall": "Left", "position": 8.89, "width": 12.5, "above": -1.9, "height": 7})]),
    # an ESP32-DevKitC without holes: the board 48.26 and the module's antenna 6.04 past it, an
    # overhang no presser may press on; its USB opening in the Left wall
    "devkitc.sc": (None, [run("create", {"board_length": 54.3, "board_width": 27.94, "overhang": 6.04, "holes": "none",
                                         "board_screw": "M2.5"}),
                          run("opening", {"wall": "Left", "position": 13.97, "width": 10, "above": -0.5, "height": 5})]),
    # the review of 2026-12-05 (N1): boards without holes at clearance 10, where Add Opening ran
    # out of fuel
    "no-holes-clearance-10.sc": (None, [run("create", {"holes": "none", "clearance": 10})]),
    "narrow-no-holes-clearance-10.sc": (None, [run("create", {"holes": "none", "clearance": 10, "board_length": 21.2, "board_width": 59.86}),
                                               run("opening", {"wall": "Left", "position": 30, "width": 8, "above": 4, "height": 4})]),
    # the review of 2026-12-05 (N3): a case started from the Pi 4, none of its connectors open
    "custom-from-pi4.sc": (None, [run("create", {"board": "Custom (from Raspberry Pi 4 Model B)"})]),
    # the review of 2026-12-05 (N7, D1 mini): a Pi 4 of the catalogue with an opening of the
    # person's own in its top; a D1 mini with extra room at the Left and Back
    "catalogue-pi4.sc": (None, [run("create", {"board": "Raspberry Pi 4 Model B (complete)"}),
                                run("opening", {"wall": "Top", "shape": "round", "width": 10, "position": 40, "across": 28})]),
    # No board, 100 x 70, with a round opening in the Back wall (the eighth review, E1: Edit Case to a
    # board ran out of fuel)
    "no-board-back-opening.sc": (None, [run("create", {"board": "No board (inside size only)", "board_length": 100, "board_width": 70}),
                                        run("opening", {"wall": "Back", "shape": "round", "width": 6, "height": 6, "position": 50, "above": 4})]),
    # the ninth review's campaigns: a board of your own on pressers with four openings, its next
    # opening's hook (each place on an end wall tried against every presser) over 10 million fuel
    "campaign-custom-four-openings.sc": (None, [run("create", {"addon": "none", "addon_height": 5.0, "addon_spacing": 8.0, "board": "Custom", "board_length": 115.68, "board_screw": "M2", "board_thickness": 1.6, "board_width": 43.64, "clearance": 1.99, "corner_radius": 5.58, "extra_above": 0.0, "extra_back": 0.0, "extra_front": 17.53, "extra_left": 0.0, "extra_right": 0.0, "floor": 2.23, "headers": "up", "hole_diameter": 3.2, "hole_list": "", "hole_offset_across": 7.19, "hole_offset_along": 6.03, "hole_spacing_across": 28.14, "hole_spacing_along": 105.55, "holes": "none", "joint_gap": 0.2, "overhang": 0.0, "pos_x": -16.01, "pos_y": 46.15, "room_above": 26.77, "standoff_height": 4.45, "top": 1.61, "vents": "none", "wall": 2.35})] + [run("opening", o) for o in [{"above": 4.76, "height": 5.16, "position": 111.84, "rounding": 2.58, "shape": "round", "wall": "Back", "width": 5.16}, {"above": 3.52, "height": 7.92, "position": 5.09, "rounding": 3.96, "shape": "round", "wall": "Left", "width": 7.92}, {"above": -0.71, "height": 14.79, "position": 82.78, "rounding": 2.05, "shape": "rounded rectangle", "wall": "Front", "width": 7.41}, {"above": 0.62, "height": 7.7, "position": 93.31, "rounding": 3.85, "shape": "slot", "wall": "Front", "width": 20.71}]]),
    # and No board with extra room at the Front, which holds the corner columns there
    "campaign-no-board-extra-front.sc": (None, [run("create", {"addon": "none", "addon_height": 5.0, "addon_spacing": 8.0, "board": "No board (inside size only)", "board_length": 108.49, "board_screw": "M2", "board_thickness": 0.0, "board_width": 60.93, "clearance": 0.0, "corner_radius": 0.0, "extra_above": 0.0, "extra_back": 0.0, "extra_front": 9.62, "extra_left": 0.0, "extra_right": 0.0, "floor": 2.04, "headers": "none", "hole_diameter": 3.2, "hole_list": "", "hole_offset_across": 5.11, "hole_offset_along": 7.64, "hole_spacing_across": 48.94, "hole_spacing_along": 98.33, "holes": "none", "joint_gap": 0.2, "overhang": 0.0, "pos_x": -15.88, "pos_y": -11.9, "room_above": 8.29, "standoff_height": 9.06, "top": 2.82, "vents": "none", "wall": 3.33})]),
    # the Raspberry Pi 4 of the catalogue alone (the ninth review: Edit Case to a board on pressers)
    "catalogue-pi4-plain.sc": (None, [run("create", {"board": "Raspberry Pi 4 Model B (complete)"})]),
    "d1-mini-extra-room.sc": (None, [run("create", {"board": "LOLIN D1 mini V4 (size and holes)", "extra_left": 6, "extra_back": 6})]),
    # a default case whose base and cover the person removed (solid.remove), its component kept
    "bodies-removed.sc": (None, [run("create"), {"command": "solid.remove", "params": {"bodies": ["c1 Base", "c1 Cover"]}}]),
    # a default case tilted 30 degrees about X, and grounded there
    "tilted-case.sc": (None, [
        run("create"),
        {"command": "occurrence.ground", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "grounded": False}},
        {"command": "occurrence.move", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "space": "world", "axis": [1, 0, 0],
                                                  "angle": "30 deg", "origin": [0, 0, 0]}},
        {"command": "occurrence.ground", "params": {"occurrence": "c1 Case 91 x 62 x 26.6:1", "grounded": True}},
    ]),
    # a default case in a design whose unit is the inch
    "inch-case.sc": ("inch-design.sc", [run("create")]),
}


def approval():
    out = subprocess.run(["solidcraft-cli", "exec", "plugin.inspect", json.dumps({"path": PLUGIN})],
                         capture_output=True, text=True, check=True)
    return json.loads(out.stdout)["approval"]


def main():
    approved = approval()
    # `fixtures.py moved-case.sc ...` makes those only
    for name, (start, steps) in FIXTURES.items():
        if sys.argv[1:] and name not in sys.argv[1:]:
            continue
        script = []
        for step in steps:
            if isinstance(step, tuple):
                _, entry, params = step
                script.append({"command": "plugin.run", "params": {"path": PLUGIN, "approval": approved, "entry": entry,
                                                                   "preview": False, "params": params}})
            else:
                script.append(step)
        args = ["solidcraft-cli", "run", "-", "--quiet", "--save", os.path.join(TESTS, name)]
        if start:
            args += ["--in", os.path.join(TESTS, start)]
        out = subprocess.run(args, input=json.dumps(script), capture_output=True, text=True)
        if out.returncode != 0:
            print(f"FAIL  {name}: {(out.stdout + out.stderr)[-600:]}")
            sys.exit(1)
        print(f"made  {name}")


if __name__ == "__main__":
    main()
