#!/usr/bin/env python3
"""Checks that the cover fits the base in cases built by the plugin, headless on SolidCraft.

A plugin case (casewright/tests) can hold a build to its body count, volumes and bounding
boxes, but cannot run an inspect command afterwards. This does: for each case below it runs
Create Case (and for some Add Opening and Edit Case after it), then checks that
  - base and cover are one body each (inspect.measure),
  - base and cover do not overlap (inspect.clearance),
  - the cover, moved sideways in +X, -X, +Y and -Y, first meets the base after the joint gap
    (inspect.sweep_clearance): the lip has the play asked for, and nothing else is nearer,
  - the cover lifts straight off (+Z) and rests on the base (-Z).
For the boards given by a hole list or without holes it builds a block model of the board (a
board with its holes, and a box for the connector by an opening) and checks that no part of base
or cover overlaps it, that the cover lowers over it untouched, and that the board is held: moved
sideways it meets the case after no more than the clearance (where pins or the case hold it),
moved up it meets the cover (a presser or a column) within 0.5 mm (unless every hole is
screwed from above, which holds it).
For the Raspberry Pi 4 case it also builds a block model of the board (the board and a box for
each connector, from the maker's drawing; made here, not by the plugin) and checks that
  - no part of base or cover overlaps the model, and every connector stands free in its opening
    (inspect.clearance: the nearest distance from each connector to base and cover),
  - the cover lowers straight down over the board without touching it or a connector
    (inspect.sweep_clearance of the cover in +Z against the model, from where it sits).
Run it alone: it starts several SolidCraft processes.
"""
import concurrent.futures
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fixtures import PI4_CASE, PI4_OPENINGS  # noqa: E402

PLUGIN = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "casewright")
SMALL = dict(board_length=51, board_width=21, hole_spacing_along=47, hole_spacing_across=11.4,
             hole_offset_along=2, hole_offset_across=4.8, board_screw="M2")
LARGE = dict(board_length=160, board_width=100, hole_spacing_along=150, hole_spacing_across=90,
             hole_offset_along=5, hole_offset_across=5, board_screw="M3")
CASES = {
    "the default": {},
    "radius 0": {"corner_radius": 0},
    "radius equal to the wall": {"corner_radius": 2},
    "the largest radius, 8.4 at clearance 2": {"clearance": 2, "corner_radius": 8.4},
    "the small board": SMALL,
    "the large board": LARGE,
    "wall 1.7, gap 0.1": {"wall": 1.7, "joint_gap": 0.1},
    "wall 10, radius 12, gap 0.5": {"wall": 10, "corner_radius": 12, "joint_gap": 0.5},
    "wall 4, radius 8.67 (a spline inside corner under solid.shell)": {"wall": 4, "corner_radius": 8.67, "clearance": 3},
    "wall 4, holes 2 from the edge, its largest radius 7": {"wall": 4, "hole_offset_along": 2, "hole_offset_across": 2,
                                                          "hole_spacing_along": 81, "hole_spacing_across": 52, "corner_radius": 7},
    "holes nearest the edge": {"hole_offset_along": 2, "hole_offset_across": 2,
                               "hole_spacing_along": 81, "hole_spacing_across": 52},
    "webs to the end walls": {"hole_offset_across": 12, "hole_spacing_across": 32, "hole_spacing_along": 78},
    "floor 3, top 1, placed at 100, -50": {"floor": 3, "top": 1, "pos_x": 100, "pos_y": -50},
    "no board: inside 70 x 40, vents in the Top": {"board": "No board (inside size only)", "board_length": 70, "board_width": 40, "vents": "Top"},
    "no board: inside 30 x 20, vents in the Left wall, extra room above": {"board": "No board (inside size only)", "board_length": 30, "board_width": 20,
                                                                          "room_above": 20, "extra_above": 5, "vents": "Left"},
}
# Cases with openings: the case's parameters, then the entries run after Create Case, and
# whether the Pi 4 model goes in.
PI4_STEPS = [("opening", o) for o in PI4_OPENINGS]
WITH_OPENINGS = {
    "the Pi 4 with all its openings": (PI4_CASE, PI4_STEPS, True),
    "the Pi 4 at radius 0, placed at 30, 40": (dict(PI4_CASE, corner_radius=0, pos_x=30, pos_y=40), PI4_STEPS, True),
    "the Pi 4 case edited: board 95, wall 2.5": (PI4_CASE, PI4_STEPS + [("edit", {"board_length": 95, "wall": 2.5})], False),
    "a notch at the board's top, a hole, a top slot": ({}, [
        ("opening", {"wall": "Back", "position": 30, "width": 10, "above": 0, "height": 6}),
        ("opening", {"wall": "Left", "shape": "round", "position": 28, "width": 8, "above": 6}),
        ("opening", {"wall": "Top", "shape": "slot", "position": 30, "across": 28, "width": 20, "height": 4}),
    ], False),
}

# Boards by a hole list or without holes (board data: the makers' drawings; DevKitC, XIAO and
# Nano are test shapes where the record is typical), each with the connector boxes by its
# openings, in the board's frame as in PI4_BOXES.
UNO = {"board_length": 68.58, "board_width": 53.34, "holes": "list", "hole_diameter": 3.2, "board_screw": "M3",
       "hole_list": "13.97, 2.54; 15.24, 50.8; 66.04, 7.62; 66.04, 35.56"}
MEGA = dict(UNO, board_length=101.6, hole_list=UNO["hole_list"] + "; 90.17, 50.8; 96.52, 2.54")
D1 = {"board_length": 34.3, "board_width": 25.4, "holes": "list", "hole_list": "31.01, 2.5; 31.01, 22.9",
      "hole_diameter": 2.0, "board_screw": "M2"}
PICO = {"board_length": 51, "board_width": 21, "board_thickness": 1.0, "holes": "list", "hole_diameter": 2.1,
        "hole_list": "2, 4.8; 2, 16.2; 49, 4.8; 49, 16.2", "board_screw": "M2"}
# the case is made for the outline with the antenna, 54.3 long, the last 6.04 an overhang; the
# model is the board as it is, 48.26 long, with the module (x 28.8 to 54.3, 18 wide, 3.1 high)
# standing past its end
DEVKITC = {"board_length": 54.3, "board_width": 27.94, "overhang": 6.04, "holes": "none", "board_screw": "M2.5"}
XIAO = {"board_length": 20.955, "board_width": 17.78, "holes": "none", "board_screw": "M2"}
NANO = {"board_length": 43.18, "board_width": 17.78, "holes": "list", "hole_diameter": 1.7, "board_screw": "M2",
        "hole_list": "1.27, 1.27; 1.27, 16.51; 41.91, 1.27; 41.91, 16.51"}
USB_LEFT = lambda y, w, h: ("opening", {"wall": "Left", "position": y, "width": w + 2, "above": -0.5, "height": h + 1.5})
BOARDS = {
    "Uno R3, four uneven holes": (UNO, [], []),
    "Mega 2560, six holes, one held from above": (MEGA, [], []),
    # the case grows at the Left wall at Create Case, and keeps that: the USB opening there
    # needs Grow at moved first (the review of 2026-12-05, F2)
    "D1 mini, two holes at one end, USB opening": (D1, [("edit", {"grow_at": "Back"}), USB_LEFT(12.7, 9.0, 3.2)], [("USB", [-1.0, 8.2, 0], [7.0, 17.2, 3.2])]),
    "Pico, four 2.1 holes": (PICO, [], []),
    "Nano, holes under 2 mm on pins": (NANO, [], []),
    "DevKitC, no holes, its antenna an overhang, USB opening, then an edit": (
        DEVKITC, [USB_LEFT(13.97, 7.4, 2.7), ("edit", {"wall": 2.5})],
        [("USB", [-0.95, 10.27, 0], [4.5, 17.67, 2.7]), ("Module", [28.8, 4.94, 0], [54.3, 22.94, 3.1])]),
    "XIAO, no holes, an opening for a USB-C plug (12.5 x 7)": (
        XIAO, [("opening", {"wall": "Left", "position": 8.89, "width": 12.5, "above": -1.9, "height": 7})],
        [("USB", [-1.0, 4.39, 0], [6.0, 13.39, 3.2])]),
    "clearance 9: every hole held from above": ({"clearance": 9}, [], []),
}
# the review of 2026-12-05 (F1): at a large clearance a case grown for its corner columns let
# the board slide the clearance and the growth; a stop in the grown strip holds it
FRONT_BACK = [("edit", {"grow_at": "Left and Right"})] + [("opening", {"wall": w, "position": 40, "width": 8, "above": 4, "height": 4}) for w in ("Front", "Back")]
for c in (6, 8, 10):
    BOARDS[f"large clearance {c}: no holes"] = ({"holes": "none", "clearance": c}, [], [])
    BOARDS[f"large clearance {c}: no holes, Front and Back openings"] = ({"holes": "none", "clearance": c}, FRONT_BACK, [])
    BOARDS[f"large clearance {c}: every hole held from above"] = ({"clearance": c}, [], [])
    BOARDS[f"large clearance {c}: pins"] = (dict(NANO, clearance=c), [], [])
# Task 9: extra room (the board moves into it; a board on ledges is held by a stop in it) and vents
BOARDS["extra room: Left 20, above 10, vents in the Top"] = ({"extra_left": 20, "extra_above": 10, "vents": "Top"}, [], [])
BOARDS["extra room: no holes, Back 25 held by a stop, vents in the Front wall"] = (
    {"holes": "none", "board_length": 60, "board_width": 30, "corner_radius": 2.5, "extra_back": 25, "vents": "Front"}, [], [])
for name, (params, steps, _) in BOARDS.items():
    WITH_OPENINGS[name] = (params, steps, "board")

# Boards of the catalogue (crates/case-math/src/catalogue/boards.rs), as Create Case makes them
# with their openings, checked against a block model from the same numbers: the board with its
# holes, a box for each connector (as deep as typical: the catalogue gives no depth), the pin
# headers (8.5 high on the side they point to, 2.5 of pin tails on the other), and an add-on
# on spacers with its parts.
import re  # noqa: E402

BOARDS_RS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "crates", "case-math", "src", "catalogue", "boards.rs")
NUM = r"(-?[0-9.]+)"


def catalogue():
    boards = {}
    for block in open(BOARDS_RS).read().split("    Board {")[1:]:
        get = lambda key: re.search(rf'\b{key}: ("[^"]*"|[^,\n]+),', block).group(1)
        board = {"id": get("id").strip('"'), "name": get("name").strip('"'), "length": float(get("length")), "width": float(get("width")),
                 "thickness": None if get("thickness") == "None" else float(get("thickness")[5:-1]),
                 "holes": [(float(a), float(b)) for a, b in re.findall(rf"\({NUM}, {NUM}\)", re.search(r"holes: &\[(.*?)\]", block).group(1))],
                 "hole_diameter": float(get("hole_diameter")), "headers": get("headers").split("::")[1],
                 "quality": {"Complete": "complete", "SizeAndHoles": "size and holes", "Typical": "typical"}[get("quality").split("::")[1]],
                 "connectors": [], "rows": []}
        for c in re.findall(r"Connector \{(.*?)\}", block):
            field = lambda key: re.search(rf'\b{key}: ("[^"]*"|[^,]+)', c).group(1).strip()
            board["connectors"].append({"name": field("name").strip('"'), "wall": field("wall").split("::")[1], "plug": field("plug").split("::")[1],
                                        "centre": float(field("centre")), "width": float(field("width")), "height": float(field("height")),
                                        "bottom": float(field("bottom")), "under": field("under") == "true", "out": float(field("out"))})
        for z in re.findall(rf"Zone \{{ x0: {NUM}, x1: {NUM}, y0: {NUM}, y1: {NUM} \}}", block):
            board["rows"].append(tuple(float(v) for v in z))
        board["choice"] = f"{board['name']} ({board['quality']})"
        boards[board["id"]] = board
    return boards


CATALOGUE = catalogue()
DEPTH = {"UsbA": 17.5, "Ethernet": 21.0}
# parts the catalogue holds as a press, not as a connector: the DevKitC's module on its shield
EXTRA = {"esp32-devkitc-v4": [("Module", [28.8, 4.94, 0], [54.3, 22.94, 3.1])]}


def catalogue_model(board, params):
    """The block model of a board of the catalogue, in the world, from the case's reply."""
    def made(reply):
        t = params.get("board_thickness", board["thickness"] or 1.6)
        # the reply gives the board's corner when the case grew; else it is inside wall and
        # clearance, on the standoffs (raised for what hangs under the board, as the notes say)
        standoff = params.get("standoff_height", 5)
        for note in reply.get("notes", []):
            if note.startswith("Standoff height raised from"):
                standoff = float(note.split(" to ")[1].split(" mm")[0])
        inset = params.get("wall", 2) + params.get("clearance", 1)
        at = reply.get("board_corner") or {"x": params.get("pos_x", 0) + inset, "y": params.get("pos_y", 0) + inset}
        x0, y0, z0 = at["x"], at["y"], params.get("floor", 2) + standoff + t
        L, W = board["length"], board["width"]
        boxes = []
        for k, c in enumerate(board["connectors"]):
            depth = DEPTH.get(c["plug"], 6.0)
            lo_z, hi_z = (-t - c["height"], -t) if c["under"] else (c["bottom"], c["bottom"] + c["height"])
            a, b = c["centre"] - c["width"] / 2, c["centre"] + c["width"] / 2
            span = {"Front": ([a, -c["out"]], [b, depth - c["out"]]), "Back": ([a, W + c["out"] - depth], [b, W + c["out"]]),
                    "Left": ([-c["out"], a], [depth - c["out"], b]), "Right": ([L + c["out"] - depth, a], [L + c["out"], b])}[c["wall"]]
            boxes.append((f"Part {k + 1} {c['name']}", span[0] + [lo_z], span[1] + [hi_z]))
        pins = params.get("headers", "up")
        if board["headers"] != "None" and pins != "none":
            # the plastic and pins on the side they point to (8.5 high), the pins' tails on the
            # other (2.5), 0.95 inside the row's outline (the outer pins at 2.54 pitch)
            i = 0.95
            for k, (a, b, c, d) in enumerate(board["rows"]):
                if pins == "up":
                    boxes.append((f"Header {k + 1}", [a, c, 0], [b, d, 8.5]))
                    boxes.append((f"Header {k + 1} Tails", [a + i, c + i, -t - 2.5], [b - i, d - i, -t]))
                else:
                    boxes.append((f"Header {k + 1}", [a, c, -t - 2.5], [b, d, -t]))
                    boxes.append((f"Header {k + 1} Pins", [a + i, c + i, -t - 8.5], [b - i, d - i, -t - 2.5]))
                    boxes.append((f"Header {k + 1} Tails", [a + i, c + i, 0], [b - i, d - i, 2.5]))
        boxes += EXTRA.get(board["id"], [])
        steps = [{"command": "solid.box", "params": {"corner": [x0, y0, z0 - t], "length": L, "width": W, "height": t, "name": "Board", "body_name": "Board"}}]
        for k, (x, y) in enumerate(board["holes"]):
            steps.append({"command": "solid.hole", "params": {"position": [x0 + x, y0 + y, z0], "diameter": board["hole_diameter"],
                                                              "depth": t, "targets": ["Board"], "name": f"Board Hole {k + 1}"}})
        addon = params.get("addon", "none")
        if addon in ("HAT", "shield"):
            # the add-on on spacers at the board's holes, as long as the board, with its parts
            # over all of it but 7 at its edges (the HAT's keep-out round its holes)
            gap, high = params.get("addon_spacing", 11), params.get("addon_height", 5)
            length = 65.0 if addon == "HAT" else L
            for k, (x, y) in enumerate(board["holes"]):
                boxes.append((f"Spacer {k + 1}", [x - 2, y - 2, 0], [x + 2, y + 2, gap]))
            boxes.append(("Add-on", [0, 0, gap], [length, W, gap + 1.6]))
            boxes.append(("Add-on Parts", [7, 7, gap + 1.6], [length - 7, W - 7, gap + 1.6 + high]))
        for name, lo, hi in boxes:
            steps.append({"command": "solid.box", "params": {
                "corner": [x0 + lo[0], y0 + lo[1], z0 + lo[2]], "length": hi[0] - lo[0], "width": hi[1] - lo[1],
                "height": hi[2] - lo[2], "name": name, "body_name": name, "operation": "join", "targets": ["Board"]}})
        held_by_case = not board["holes"] or board["hole_diameter"] < 2
        return steps, held_by_case
    return made


CATALOGUE_CASES = {
    "catalogue: Pi 4, its header up": ("raspberry-pi-4b", {}),
    "catalogue: Pi 5, its header up": ("raspberry-pi-5", {}),
    "catalogue: Uno R3, its headers up": ("uno-r3", {}),
    "catalogue: Pico, headers up": ("raspberry-pi-pico", {"headers": "up"}),
    # the review of 2026-12-05 (S3): the pin standoffs stood in the rows' plastic with headers down
    "catalogue: Nano, headers down": ("nano-classic", {"headers": "down"}),
    "catalogue: Pico, headers down": ("raspberry-pi-pico", {"headers": "down"}),
    "catalogue: DevKitC, headers up, held by a pad on the module": ("esp32-devkitc-v4", {"headers": "up"}),
    "catalogue: DevKitC, headers down": ("esp32-devkitc-v4", {"headers": "down"}),
    "catalogue: DevKitC, no headers": ("esp32-devkitc-v4", {"headers": "none"}),
    "catalogue: Nano, held by a pad on its USB": ("nano-classic", {}),
    "catalogue: Pi 4 with a HAT, parts 12 high": ("raspberry-pi-4b", {"addon": "HAT", "addon_spacing": 11, "addon_height": 12}),
    "catalogue: Uno R3 with a shield": ("uno-r3", {"addon": "shield", "addon_spacing": 11, "addon_height": 8}),
    "catalogue: Pi 4 with vents in its Back wall": ("raspberry-pi-4b", {"vents": "Back"}),
}
# the eighth review (B1): a board held by the case (a Teensy 4.1 with headers down has no screw
# in its holes) slid into extra room at its Right end
CATALOGUE_CASES["catalogue: Teensy 4.1, headers down, extra room Right 20"] = ("teensy-4-1", {"headers": "down", "extra_right": 20})
for name, (board, extra) in CATALOGUE_CASES.items():
    WITH_OPENINGS[name] = (dict(extra, board=CATALOGUE[board]["choice"]), [], "catalogue")


# Commands run before Create Case, for a case made in a design that is not empty.
BEFORE = {
    # the review's case: a sub-component moved by 30, 20, 5 and active (the case is made in the
    # design itself and stands at the origin; a hole by a picked face follows)
    "made while a moved sub-component is active": [
        {"command": "component.create", "params": {"name": "Sub", "grounded": False}},
        {"command": "occurrence.move", "params": {"occurrence": "Sub:1", "space": "world", "translate": [30, 20, 5]}},
        {"command": "component.activate", "params": {"component": "Sub"}},
    ],
}
WITH_OPENINGS["made while a moved sub-component is active"] = ({}, [
    ("opening", {"face": [{"type": "face", "body": "c1 Cover", "index": 4, "point": [91.0, 30.0, 15.0]}],
                 "position": 28, "width": 10, "above": 5, "height": 5}),
], False)

# Cases the person moved after Create Case: each takes an opening by name, one by a face picked
# in the world, and an edit, and stays where it was put (the base's lowest corner given here).
CASE = "c1 Case 91 x 62 x 26.6:1"
UNGROUND = ("command", {"command": "occurrence.ground", "params": {"occurrence": CASE, "grounded": False}})


def moved_steps(moves, picked):
    return [UNGROUND] + [("command", m) for m in moves] + [
        ("opening", {"wall": "Back", "position": 30, "width": 10, "above": 5, "height": 5}),
        ("opening", {"face": [{"type": "face", "body": "c1 Cover", "index": 4, "point": picked}],
                     "position": 28, "width": 10, "above": 5, "height": 5}),
        ("edit", {"wall": 2.5}),
    ]


TURN = {"axis": [0, 0, 1], "angle": "90 deg", "origin": [0, 0, 0]}
WITH_OPENINGS["moved by 30, 20, 5, then two openings and an edit"] = ({}, moved_steps([
    {"command": "occurrence.move", "params": {"occurrence": CASE, "space": "world", "translate": [30, 20, 5]}},
], [121.0, 50.0, 20.0]), False)
WITH_OPENINGS["turned 90 about Z and moved, then two openings and an edit"] = ({}, moved_steps([
    {"command": "occurrence.move", "params": dict(TURN, occurrence=CASE, space="world")},
    {"command": "occurrence.move", "params": {"occurrence": CASE, "space": "world", "translate": [100, 10, 0]}},
], [70.0, 101.0, 15.0]), False)
WITH_OPENINGS["in a moved sub-component, turned, then two openings and an edit"] = ({}, moved_steps([
    {"command": "component.create", "params": {"name": "Sub", "parent": 0, "activate": False}},
    {"command": "occurrence.move", "params": {"occurrence": "Sub:1", "space": "world", "translate": [50, -40, 10]}},
    {"command": "occurrence.reparent", "params": {"occurrence": CASE, "parent": "Sub"}},
    {"command": "occurrence.move", "params": dict(TURN, occurrence=CASE, space="local")},
], [-20.0, 1.0, 15.0]), False)
# the edit to a wall of 2.5 makes the outside 92 x 63: its corner then stands where the moves put
# the case's (0, 0)
CORNER_AT = {
    "moved by 30, 20, 5, then two openings and an edit": (30, 20),
    "turned 90 about Z and moved, then two openings and an edit": (100 - 63, 10),
    "in a moved sub-component, turned, then two openings and an edit": (10 - 63, -90),
}

# The Raspberry Pi 4 B as blocks, in the board's own frame (x along its length from the corner
# the holes are measured from, y across, z up from the board's top surface), from the maker's
# drawing and DXF (docs: catalogue data, raspberry-pi-4b). Where the maker gives no depth or
# thickness a value is assumed and marked; each box is the connector's widest outline over its
# whole depth, so the model errs on the large side.
BOARD_THICKNESS = 1.6  # not given by the maker; the default of Create Case
PI4_BOXES = {
    "Pi Board": ([0, 0, -BOARD_THICKNESS], [85, 56, 0]),
    "Pi USB-C": ([6.875, -1.25, 0], [15.525, 6.15, 3.2]),
    "Pi HDMI 0": ([22.4, -1.43, 0], [29.6, 6.0, 3.0]),  # depth 7.4 assumed
    "Pi HDMI 1": ([35.9, -1.43, 0], [43.1, 6.0, 3.0]),  # depth 7.4 assumed
    "Pi Audio": ([50.5, 0, 0], [57.5, 12.5, 6.0]),
    "Pi USB 2": ([70.5, 1.65, 0], [88.0, 16.35, 16.0]),  # across its tabs; depth 17.5 assumed
    "Pi USB 3": ([70.5, 19.75, 0], [88.0, 34.25, 16.0]),  # across its tabs; depth 17.5 assumed
    "Pi Ethernet": ([66.65, 37.995, 0], [88.0, 53.505, 13.5]),
    # the 40-pin GPIO header (J8), 8.5 high; the 4-pin PoE header (J14), its height not given:
    # the Pi 5's pin header's 8.54 assumed
    "Pi GPIO": ([7.1, 50.0, 0], [57.9, 55.0, 8.5]),
    "Pi PoE": ([59.0, 43.86, 0], [64.0, 48.86, 8.54]),
    # under the board: the card in its slot, 1.45 thick (the Pi 5's tallest part below; not given)
    "Pi microSD": ([-2.265, 22.51, -BOARD_THICKNESS - 1.45], [1.685, 33.51, -BOARD_THICKNESS]),
}
# the board's corners are rounded, radius 3
PI4_BOARD_RADIUS = 3.0
# the audio jack's barrel past the board's edge: round, 6 across, its axis 3 above the board
PI4_BARREL = ("Pi Audio Barrel", [54.0, -2.5, 3.0], 6.0, 2.5)

# how exactly the first contact is found, and how far past the gap it may lie
FOUND_WITHIN = 0.002
SLACK = 0.005


def approval():
    out = subprocess.run(["solidcraft-cli", "exec", "plugin.inspect", json.dumps({"path": PLUGIN})],
                         capture_output=True, text=True, check=True)
    return json.loads(out.stdout)["approval"]


def board_frame(params):
    """Where the board's corner and top surface are in the design, as Create Case builds it."""
    get = lambda key, default: params.get(key, default)
    inset = get("wall", 2) + get("clearance", 1)
    top = get("floor", 2) + get("standoff_height", 5) + get("board_thickness", 1.6)
    return get("pos_x", 0) + inset, get("pos_y", 0) + inset, top


def model_steps(params):
    x0, y0, z0 = board_frame(params)
    steps = []
    for name, (lo, hi) in PI4_BOXES.items():
        steps.append({"command": "solid.box", "params": {
            "corner": [x0 + lo[0], y0 + lo[1], z0 + lo[2]], "length": hi[0] - lo[0], "width": hi[1] - lo[1],
            "height": hi[2] - lo[2], "name": name, "body_name": name}})
    (lo, hi) = PI4_BOXES["Pi Board"]
    mid = z0 + (lo[2] + hi[2]) / 2
    steps.append({"command": "solid.fillet", "params": {
        "edges": [[x0 + x, y0 + y, mid] for x in (lo[0], hi[0]) for y in (lo[1], hi[1])],
        "radius": PI4_BOARD_RADIUS, "body": "Pi Board", "name": "Pi Board Corners"}})
    name, (bx, by, bz), diameter, length = PI4_BARREL
    steps.append({"command": "solid.cylinder", "params": {
        "base": [x0 + bx, y0 + by, z0 + bz], "axis": "Y", "diameter": diameter, "height": length, "name": name, "body_name": name}})
    return steps, list(PI4_BOXES) + [name]


def hole_points(params):
    if params.get("holes") == "list":
        return [tuple(float(n) for n in h.split(",")) for h in params["hole_list"].split(";") if h.strip()]
    if params.get("holes") == "none":
        return []
    oa, oc = params.get("hole_offset_along", 3.5), params.get("hole_offset_across", 3.5)
    sa, sc = params.get("hole_spacing_along", 58), params.get("hole_spacing_across", 49)
    return [(oa, oc), (oa, oc + sc), (oa + sa, oc), (oa + sa, oc + sc)]


def board_steps(params, corner, connectors):
    """A block model of a board: the board with its holes, and the connector boxes."""
    x0, y0, z0 = corner
    t = params.get("board_thickness", 1.6)
    length = 48.26 if params is DEVKITC else params.get("board_length", 85)
    steps = [{"command": "solid.box", "params": {
        "corner": [x0, y0, z0 - t], "length": length, "width": params.get("board_width", 56),
        "height": t, "name": "Board", "body_name": "Board"}}]
    for k, (x, y) in enumerate(hole_points(params)):
        steps.append({"command": "solid.hole", "params": {"position": [x0 + x, y0 + y, z0], "diameter": params.get("hole_diameter", 3.2),
                                                          "depth": t, "targets": ["Board"], "name": f"Board Hole {k + 1}"}})
    for name, lo, hi in connectors:
        steps.append({"command": "solid.box", "params": {
            "corner": [x0 + lo[0], y0 + lo[1], z0 + lo[2]], "length": hi[0] - lo[0], "width": hi[1] - lo[1],
            "height": hi[2] - lo[2], "name": name, "body_name": name, "operation": "join", "targets": ["Board"]}})
    return steps


def check_board(name, params, steps, connectors, approved, model=None):
    """A case for a board by a hole list or without holes, checked against a block model of it.
    `model`, for a board of the catalogue: the reply -> (its block model's steps, whether the
    case holds it sideways)."""
    gap, c = params.get("joint_gap", 0.2), params.get("clearance", 1)
    run = lambda entry, p: {"command": "plugin.run", "params": {
        "path": PLUGIN, "approval": approved, "entry": entry, "preview": False, "params": p}}
    sweep = lambda occurrence, direction, to, against, step: {"command": "inspect.sweep_clearance", "params": {
        "occurrence": occurrence, "direction": direction, "against": against,
        "from": 0, "to": to, "step": step, "contact_tolerance": FOUND_WITHIN}}
    # the case first, to read where the board stands in it
    script = [run("create", params)] + [run(entry, p) for entry, p in steps]
    out = subprocess.run(["solidcraft-cli", "run", "-", "--results", "--save", os.path.join(WORK, f"{abs(hash(name))}.sc")],
                         input=json.dumps(script), capture_output=True, text=True)
    try:
        results = json.loads(out.stdout)
        results = results["results"] if isinstance(results, dict) else results
        reply = results[-1]["result"]
    except (ValueError, KeyError, IndexError, TypeError):
        return name, [f"the run failed: {(out.stdout + out.stderr)[-400:]}"], ""
    x, y, z = board_frame(params)
    at = reply.get("board_corner")
    if at:
        x, y = at["x"], at["y"]
    corner = (x, y, z)
    held_by_case = params.get("holes") == "none" or params.get("hole_diameter", 3.2) < 2
    if model:
        made, held_by_case = model(reply)
    else:
        made = board_steps(params, corner, connectors)
    # what the reply says holds the board: fewer than two screws (ledges and pressers) or
    # locating pins means the case holds it; otherwise its screws do, which the model has not
    # (the review of 2026-12-05, eighth: a screwed board is not held to the slide check). (The
    # first form of this, de788d5, took the board model's `else` with it: a case without a model
    # whose board the case holds crashed the run with "cannot access local variable 'made'".)
    said = " ".join(n for n in reply.get("notes") or [] if isinstance(n, str))
    if "held by fewer than two screws" in said or "locating pin" in said:
        held_by_case = True
    sideways = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]]
    script = [{"command": "inspect.measure", "params": {}},
              {"command": "inspect.clearance", "params": {"bodies": ["c1 Base"], "against": ["c1 Cover"]}}]
    script += made
    script += [{"command": "inspect.clearance", "params": {"bodies": ["Board"], "against": ["c1 Base", "c1 Cover"]}},
               {"command": "component.from_bodies", "params": {"bodies": ["c1 Cover"]}},
               {"command": "component.from_bodies", "params": {"bodies": ["Board"]}}]
    sweeps = [sweep("c1 Cover", d, 2.5 * gap, ["c1 Base"], gap / 4) for d in sideways]
    sweeps += [sweep("c1 Cover", [0, 0, 1], 3.0, ["c1 Base"], gap / 4), sweep("c1 Cover", [0, 0, -1], gap, ["c1 Base"], gap / 4),
               sweep("c1 Cover", [0, 0, 1], 25.0, ["Board"], 0.25)]
    # far enough to see a board that is held by nothing but the far wall of a grown case
    reach = c + 7
    sweeps += [sweep("Board", d, reach, ["c1 Base", "c1 Cover"], 0.05) for d in sideways]
    sweeps.append(sweep("Board", [0, 0, 1], 3.0, ["c1 Cover"], 0.05))
    script += sweeps
    saved = os.path.join(WORK, f"{abs(hash(name))}.sc")
    with_model = os.path.join(WORK, f"{abs(hash(name))}-model.sc")
    out = subprocess.run(["solidcraft-cli", "run", "-", "--results", "--in", saved, "--save", with_model],
                         input=json.dumps(script), capture_output=True, text=True)
    try:
        results = json.loads(out.stdout)
        results = results["results"] if isinstance(results, dict) else results
        bodies = [b["name"] for b in results[0]["bodies"]]
        overlaps = results[1]["overlaps"]
        board = results[-len(sweeps) - 3]
        tail = results[-len(sweeps):]
        contact = [r["pairs"][0]["first_contact"] if r["pairs"] else None for r in tail[:6]]
        lowered = tail[6]
        slides = [min((p["first_contact"] for p in r["pairs"] if p["first_contact"] is not None), default=None) for r in tail[7:]]
    except (ValueError, KeyError, IndexError, TypeError):
        return name, [f"the check failed: {(out.stdout + out.stderr)[-400:]}"], ""
    faults = []
    if sorted(bodies) != ["c1 Base", "c1 Cover"]:
        faults.append(f"the case is not one base and one cover: {bodies}")
    if overlaps:
        faults.append(f"base and cover overlap: {json.dumps(overlaps)[:200]}")
    for direction, d in zip(("+X", "-X", "+Y", "-Y"), contact[:4]):
        if d is None or not gap - FOUND_WITHIN <= d <= gap + SLACK:
            faults.append(f"moved {direction} the cover meets the base after {d} mm, not the gap of {gap}")
    if contact[4] is not None:
        faults.append(f"the cover does not lift off: it meets the base after {contact[4]} mm")
    if contact[5] is None or contact[5] > FOUND_WITHIN:
        faults.append(f"the cover does not rest on the base: pushed down it meets it after {contact[5]} mm")
    if board["overlaps"]:
        faults.append("the case overlaps the board model: " + "; ".join(
            f"{o['b']} {o['volume_mm3']:.2f} mm3 in {[round(v, 2) for v in o['bbox']['min']]} to {[round(v, 2) for v in o['bbox']['max']]}" for o in board["overlaps"])[:1500])
    touching = [(p["b"], p["first_contact"], p["overlap_intervals"]) for p in lowered["pairs"]
                if p["first_contact"] is not None or p["overlap_intervals"]]
    if touching:
        faults.append(f"the cover does not lower straight over the board: {touching}")
    for direction, d in zip(("+X", "-X", "+Y", "-Y"), slides[:4]):
        if d is None and (held_by_case or "large clearance" in name):
            faults.append(f"moved {direction} the board meets nothing within {reach} mm")
        elif (held_by_case or "large clearance" in name) and d > c + 0.01:
            faults.append(f"moved {direction} the board slides {d:.3f} mm, more than the clearance {c}")
    # a board held by the case must not lift more than 0.5; one held by screws from above into
    # its standoffs (no column over it) is held by them, which the model does not have
    from_above = "every hole held from above" in name
    if (slides[4] is None or slides[4] > 0.5) and not from_above:
        faults.append(f"lifted, the board meets the cover after {slides[4]} mm")
    seen = (f"gap {gap}: slides {', '.join(f'{d:.3f}' for d in contact[:4])}; lifts off; rests; lowers over the board untouched; "
            f"board slides {', '.join('-' if d is None else f'{d:.2f}' for d in slides[:4])}, lifts {slides[4]}")
    # a board on ledges, slid as far as it goes each way, still rests on them: lowered, it
    # meets the base at once
    if held_by_case and not faults:
        moves = []
        for v, d in zip(sideways, slides[:4]):
            shift = [x * min(d, c) for x in v]
            moves += [{"command": "occurrence.move", "params": {"occurrence": "Board", "space": "world", "translate": shift}},
                      sweep("Board", [0, 0, -1], 1.0, ["c1 Base"], 0.05),
                      {"command": "occurrence.move", "params": {"occurrence": "Board", "space": "world", "translate": [-x for x in shift]}}]
        out = subprocess.run(["solidcraft-cli", "run", "-", "--results", "--in", with_model], input=json.dumps(moves), capture_output=True, text=True)
        try:
            results = json.loads(out.stdout)
            results = results["results"] if isinstance(results, dict) else results
            rests = [min((p["first_contact"] for p in results[k]["pairs"] if p["first_contact"] is not None), default=None) for k in range(1, len(moves), 3)]
        except (ValueError, KeyError, IndexError, TypeError):
            return name, [f"the slide check failed: {(out.stdout + out.stderr)[-400:]}"], ""
        for direction, r in zip(("+X", "-X", "+Y", "-Y"), rests):
            if r is None or r > 0.01:
                faults.append(f"slid {direction} as far as it goes, the board no longer rests on its ledges: lowered it meets the base after {r}")
        seen += "; slid each way it still rests on its ledges"
    pads = [n for n in reply.get("notes", []) if "held by a pad" in n]
    for note in pads:
        end = note.split("'s ")[1].split(" end")[0]
        seen += f"; {end} end held by a pad and a post"
    if model:
        seen += f"; {len(reply.get('openings', []))} openings"
    return name, faults, seen


def guarded(work, approved):
    """A case's check, or its failure with the reason when the check itself breaks (one case must
    not end the whole run: the ninth review, an UnboundLocalError after the Pico case)."""
    try:
        return check(*work, approved)
    except Exception as e:  # noqa: BLE001 - reported as the case's fault
        return work[0], [f"the check broke: {type(e).__name__}: {e}"], ""


def check(name, params, steps, with_model, approved):
    if with_model == "board":
        return check_board(name, params, steps, BOARDS[name][2], approved)
    if with_model == "catalogue":
        board = CATALOGUE[CATALOGUE_CASES[name][0]]
        return check_board(name, params, steps, [], approved, catalogue_model(board, params))
    gap = params.get("joint_gap", 0.2)
    sweep = lambda direction, to, against, step: {"command": "inspect.sweep_clearance", "params": {
        "occurrence": "c1 Cover", "direction": direction, "against": against,
        "from": 0, "to": to, "step": step, "contact_tolerance": FOUND_WITHIN}}
    run = lambda entry, p: {"command": "plugin.run", "params": {
        "path": PLUGIN, "approval": approved, "entry": entry, "preview": False, "params": p}}
    sideways = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]]
    before = BEFORE.get(name, [])
    # a step is an entry of the plugin, or ("command", a command of SolidCraft's)
    script = before + [run("create", params)] + [p if entry == "command" else run(entry, p) for entry, p in steps]
    script += [
        {"command": "inspect.measure", "params": {}},
        {"command": "inspect.clearance", "params": {"bodies": ["c1 Base"], "against": ["c1 Cover"]}},
    ]
    model, made = [], []
    if with_model:
        made, model = model_steps(params)
        script += made + [
            {"command": "inspect.clearance", "params": {"bodies": model, "against": ["c1 Base", "c1 Cover"], "nearest": 2}},
        ]
    # the cover needs an occurrence of its own to be moved
    script.append({"command": "component.from_bodies", "params": {"bodies": ["c1 Cover"]}})
    sweeps = [sweep(d, 2.5 * gap, ["c1 Base"], gap / 4) for d in sideways]
    sweeps += [sweep([0, 0, 1], 3.0, ["c1 Base"], gap / 4), sweep([0, 0, -1], gap, ["c1 Base"], gap / 4)]
    if with_model:
        sweeps.append(sweep([0, 0, 1], 25.0, model, 0.25))
    script += sweeps
    out = subprocess.run(["solidcraft-cli", "run", "-", "--results"], input=json.dumps(script), capture_output=True, text=True)
    first = len(before) + 1 + len(steps)
    try:
        results = json.loads(out.stdout)
        results = results["results"] if isinstance(results, dict) else results
        bodies = [b["name"] for b in results[first]["bodies"]]
        corners = {b["name"]: b["bbox"]["min"] for b in results[first]["bodies"]}
        overlaps = results[first + 1]["overlaps"]
        tail = results[-len(sweeps):]
        contact = [r["pairs"][0]["first_contact"] if r["pairs"] else None for r in tail[:6]]
    except (ValueError, KeyError, IndexError, TypeError):
        return name, [f"the run failed: {(out.stdout + out.stderr)[-400:]}"], ""
    faults = []
    if sorted(bodies) != ["c1 Base", "c1 Cover"]:
        faults.append(f"the case is not one base and one cover: {bodies}")
    at = corners.get("c1 Base", [None, None])
    x, y = CORNER_AT.get(name, (params.get("pos_x", 0), params.get("pos_y", 0)))
    if at[0] is None or abs(at[0] - x) > 1e-6 or abs(at[1] - y) > 1e-6:
        faults.append(f"the base does not stand at its position: its corner is at {at}")
    if overlaps:
        faults.append(f"base and cover overlap: {json.dumps(overlaps)[:200]}")
    for direction, at in zip(("+X", "-X", "+Y", "-Y"), contact[:4]):
        if at is None or not gap - FOUND_WITHIN <= at <= gap + SLACK:
            faults.append(f"moved {direction} the cover meets the base after {at} mm, not the gap of {gap}")
    if contact[4] is not None:
        faults.append(f"the cover does not lift off: it meets the base after {contact[4]} mm")
    if contact[5] is None or contact[5] > FOUND_WITHIN:
        faults.append(f"the cover does not rest on the base: pushed down it meets it after {contact[5]} mm")
    seen = f"gap {gap}: slides {', '.join(f'{c:.3f}' for c in contact[:4])}; lifts off; rests on the base"
    if with_model:
        clearance = results[first + 2 + len(made)]
        if clearance["overlaps"]:
            faults.append(f"the case overlaps the Pi model: {json.dumps(clearance['overlaps'])[:300]}")
        # each connector's nearest distance to base and to cover; the board rests on the standoffs
        nearest = {}
        for body, others in (clearance.get("nearest") or {}).items():
            for other in others:
                nearest[(body, other["body"])] = other["distance_mm"]
        least = (None, None)
        for body in model:
            for part in ("c1 Base", "c1 Cover"):
                d = nearest.get((body, part))
                if body == "Pi Board" and part == "c1 Base":
                    continue
                if d is None or d <= 0:
                    faults.append(f"{body} touches {part} (nearest {d})")
                elif body != "Pi Board" and (least[0] is None or d < least[0]):
                    least = (d, f"{body} to {part}")
        lowered = tail[6]
        touching = [(p["b"], p["first_contact"], p["overlap_intervals"]) for p in lowered["pairs"] if p["first_contact"] is not None or p["overlap_intervals"]]
        if touching:
            faults.append(f"the cover does not lower straight over the board: {touching}")
        seen += f"; lowers over the Pi model untouched; nearest connector {least[0]:.3f} ({least[1]})"
    return name, faults, seen


WORK = None


def main():
    global WORK
    import tempfile
    WORK = tempfile.mkdtemp()
    approved = approval()
    work = [(name, params, [], False) for name, params in CASES.items()]
    work += [(name, params, steps, model) for name, (params, steps, model) in WITH_OPENINGS.items()]
    # `fit-check.py Pi` runs the cases whose names hold "Pi" only
    if sys.argv[1:]:
        work = [w for w in work if any(word in w[0] for word in sys.argv[1:])]
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for name, faults, seen in pool.map(lambda w: guarded(w, approved), work):
            if faults:
                failed += 1
                print(f"FAIL  {name}")
                for fault in faults:
                    print(f"      {fault}")
            else:
                print(f"pass  {name} ({seen})")
    print(f"fit-check: {len(work) - failed} passed, {failed} failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
