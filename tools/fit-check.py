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


def check(name, params, steps, with_model, approved):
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


def main():
    approved = approval()
    work = [(name, params, [], False) for name, params in CASES.items()]
    work += [(name, params, steps, model) for name, (params, steps, model) in WITH_OPENINGS.items()]
    # `fit-check.py Pi` runs the cases whose names hold "Pi" only
    if sys.argv[1:]:
        work = [w for w in work if any(word in w[0] for word in sys.argv[1:])]
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for name, faults, seen in pool.map(lambda w: check(*w, approved), work):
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
