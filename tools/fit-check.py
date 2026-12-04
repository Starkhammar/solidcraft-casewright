#!/usr/bin/env python3
"""Checks that the cover fits the base in cases built by the plugin, headless on SolidCraft.

A plugin case (casewright/tests) can hold a build to its body count, volumes and bounding
boxes, but cannot run an inspect command afterwards. This does: for each case below it runs
Create Case, then checks that
  - base and cover do not overlap (inspect.clearance),
  - the cover, moved sideways in +X, -X, +Y and -Y, first meets the base after the joint gap
    (inspect.sweep_clearance): the lip has the play asked for, and nothing else is nearer,
  - the cover lifts straight off (+Z) and rests on the base (-Z).
Run it alone: it starts several SolidCraft processes.
"""
import concurrent.futures
import json
import os
import subprocess
import sys

PLUGIN = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "casewright")
SMALL = dict(board_length=51, board_width=21, hole_spacing_along=47, hole_spacing_across=11.4,
             hole_offset_along=2, hole_offset_across=4.8, board_screw="M2")
LARGE = dict(board_length=160, board_width=100, hole_spacing_along=150, hole_spacing_across=90,
             hole_offset_along=5, hole_offset_across=5, board_screw="M3")
CASES = {
    "the default": {},
    "radius 0": {"corner_radius": 0},
    "radius equal to the wall": {"corner_radius": 2},
    "the largest radius, 8.4": {"corner_radius": 8.4},
    "the small board": SMALL,
    "the large board": LARGE,
    "wall 1.7, gap 0.1": {"wall": 1.7, "joint_gap": 0.1},
    "wall 10, radius 12, gap 0.5": {"wall": 10, "corner_radius": 12, "joint_gap": 0.5},
    "wall 4, its largest radius 12.12": {"wall": 4, "corner_radius": 12.12},
    "holes nearest the edge": {"hole_offset_along": 2, "hole_offset_across": 2,
                               "hole_spacing_along": 81, "hole_spacing_across": 52},
    "webs to the end walls": {"hole_offset_across": 12, "hole_spacing_across": 32, "hole_spacing_along": 78},
    "floor 3, top 1, placed at 100, -50": {"floor": 3, "top": 1, "pos_x": 100, "pos_y": -50},
}
# how exactly the first contact is found, and how far past the gap it may lie
FOUND_WITHIN = 0.002
SLACK = 0.005


def approval():
    out = subprocess.run(["solidcraft-cli", "exec", "plugin.inspect", json.dumps({"path": PLUGIN})],
                         capture_output=True, text=True, check=True)
    return json.loads(out.stdout)["approval"]


def check(name, params, approved):
    gap = params.get("joint_gap", 0.2)
    sweep = lambda direction, to: {"command": "inspect.sweep_clearance", "params": {
        "occurrence": "c1 Cover", "direction": direction, "against": ["c1 Base"],
        "from": 0, "to": to, "step": gap / 4, "contact_tolerance": FOUND_WITHIN}}
    sideways = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]]
    script = [
        {"command": "plugin.run", "params": {"path": PLUGIN, "approval": approved, "entry": "create", "preview": False, "params": params}},
        {"command": "inspect.clearance", "params": {"bodies": ["c1 Base"], "against": ["c1 Cover"]}},
        # the cover needs an occurrence of its own to be moved
        {"command": "component.from_bodies", "params": {"bodies": ["c1 Cover"]}},
    ] + [sweep(d, 2.5 * gap) for d in sideways] + [sweep([0, 0, 1], 3.0), sweep([0, 0, -1], gap)]
    out = subprocess.run(["solidcraft-cli", "run", "-", "--results"], input=json.dumps(script), capture_output=True, text=True)
    try:
        results = json.loads(out.stdout)
        results = results["results"] if isinstance(results, dict) else results
        contact = [r["pairs"][0]["first_contact"] for r in results[3:9]]
        overlaps = results[1]["overlaps"]
    except (ValueError, KeyError, IndexError, TypeError):
        return name, [f"the run failed: {(out.stdout + out.stderr)[-400:]}"], ""
    faults = []
    if overlaps:
        faults.append(f"base and cover overlap: {json.dumps(overlaps)[:200]}")
    for direction, at in zip(("+X", "-X", "+Y", "-Y"), contact[:4]):
        if at is None or not gap - FOUND_WITHIN <= at <= gap + SLACK:
            faults.append(f"moved {direction} the cover meets the base after {at} mm, not the gap of {gap}")
    if contact[4] is not None:
        faults.append(f"the cover does not lift off: it meets the base after {contact[4]} mm")
    if contact[5] is None or contact[5] > FOUND_WITHIN:
        faults.append(f"the cover does not rest on the base: pushed down it meets it after {contact[5]} mm")
    return name, faults, f"gap {gap}: slides {', '.join(f'{c:.3f}' for c in contact[:4])}; lifts off; rests on the base"


def main():
    approved = approval()
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for name, faults, seen in pool.map(lambda item: check(item[0], item[1], approved), CASES.items()):
            if faults:
                failed += 1
                print(f"FAIL  {name}")
                for fault in faults:
                    print(f"      {fault}")
            else:
                print(f"pass  {name} ({seen})")
    print(f"fit-check: {len(CASES) - failed} passed, {failed} failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
