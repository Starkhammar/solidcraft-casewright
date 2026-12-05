#!/usr/bin/env python3
"""The pictures of the README and the manual's pages, made headless with the real plugin.

    python3 tools/showcase.py              # the README's case pictures: docs/images/*.png
    python3 tools/showcase.py --manual     # every manual page to target/manual/<topic>.png
    python3 tools/showcase.py --manual vents openings   # only those pages

Run from the repository root after `just build`. Each scene is made by plugin.run steps (as a
person would make it with Create Case and Add Opening), saved to target/showcase/<name>.sc and
drawn with `solidcraft-cli snapshot`. The colours are the brand's (tools/icons/brand.json): the
cover in Casewright's tint, the base in the family's grey.

A manual page is drawn by the Manual entry into an empty design and snapshotted with the camera
the entry turns to (the same numbers as `manual::render::page_camera`) at the app window's size
(2692 x 1626), then cropped to the part the app's panels leave free (x 22 % to 90 %, y 23 % to
87 %), as Gearwright's manual pictures are.
"""
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLUGIN = ROOT / "casewright"
OUT = ROOT / "target" / "showcase"
IMAGES = ROOT / "docs" / "images"
MANUAL = ROOT / "target" / "manual"
BRAND = json.loads((ROOT / "tools" / "icons" / "brand.json").read_text())
ISO = {"yaw": -0.7853981633974483, "pitch": 0.6154797086703874}

# the manual's page and the app's free part of the view (manual/page.rs and manual/render.rs)
PAGE = ((-180.0, -112.5), (180.0, 112.5))
VIEW = (2692, 1626)
FREE_X, FREE_Y, SPARE, ORTHO = (0.22, 0.90), (0.23, 0.87), 1.04, 0.80
TOP_PITCH = 1.5707953267948966

PI4 = "Raspberry Pi 4 Model B (complete)"


def approval():
    out = subprocess.run(["solidcraft-cli", "exec", "plugin.inspect", json.dumps({"path": str(PLUGIN)})],
                         capture_output=True, text=True, check=True)
    return json.loads(out.stdout)["approval"]


def step(approved, entry, params):
    return {"command": "plugin.run", "params": {"path": str(PLUGIN), "approval": approved, "entry": entry,
                                                "preview": False, "params": params}}


def build(name, steps):
    OUT.mkdir(parents=True, exist_ok=True)
    script = OUT / f"{name}.json"
    script.write_text(json.dumps({"commands": steps}))
    design = OUT / f"{name}.sc"
    design.unlink(missing_ok=True)
    subprocess.run(["solidcraft-cli", "run", str(script), "--quiet", "--save", str(design)], check=True)
    return design


def snap(design, out, width, height, camera, bodies=()):
    args = ["solidcraft-cli", "snapshot", str(design), "--out", str(out), "--width", str(width), "--height", str(height),
            "--camera", json.dumps(camera), "--no-grid", "--no-axes", "--quality", "fine"]
    for b in bodies:
        args += ["--body", b]
    subprocess.run(args, check=True, capture_output=True)
    print(out.relative_to(ROOT))


def colours(*cases, lifted=()):
    tint, grey = BRAND["tones"]["tint"], BRAND["icon"]["side"]
    bodies = []
    for c in cases:
        bodies += [f"{c} Base:color={grey}", f"{c} Cover:color={tint}" + (",opacity=0.35" if c in lifted else "")]
    return bodies


def showcase():
    a = approval()
    IMAGES.mkdir(parents=True, exist_ok=True)
    # the hero: a Raspberry Pi 4's case with vents in the top, beside an Arduino Uno's and a case
    # for an ESP32 DevKit with extra room for its cable
    hero = build("showcase", [
        step(a, "create", {"board": PI4, "vents": "Top"}),
        step(a, "create", {"board": "Arduino Uno R3 (size and holes)", "pos_x": 0, "pos_y": 80}),
        step(a, "create", {"board": "ESP32-DevKitC V4 (WROOM-32E) (size and holes)", "pos_x": 120, "pos_y": 80, "extra_right": 15}),
    ])
    snap(hero, IMAGES / "showcase.png", 1600, 1000, {"target": [88, 72, 8], **ISO, "distance": 215}, colours("c1", "c2", "c3"))
    # inside: the Pi 4's case with its cover see-through, so the board's standoffs, the columns
    # and the openings show
    inside = build("inside", [step(a, "create", {"board": PI4})])
    snap(inside, IMAGES / "inside.png", 1200, 750, {"target": [48, 33, 10], "yaw": -2.3, "pitch": 0.6, "distance": 190},
         colours("c1", lifted=("c1",)))


def page_camera(by=(0.0, 0.0)):
    (x0, y0), (x1, y1) = PAGE
    aspect = VIEW[0] / VIEW[1]
    fw, fh = FREE_X[1] - FREE_X[0], FREE_Y[1] - FREE_Y[0]
    visible_h = max((y1 - y0) / fh, (x1 - x0) / (fw * aspect)) * SPARE
    visible_w = visible_h * aspect
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    fcx, fcy = (FREE_X[0] + FREE_X[1]) / 2 - 0.5, (FREE_Y[0] + FREE_Y[1]) / 2 - 0.5
    target = [cx - fcx * visible_w + by[0], cy + fcy * visible_h + by[1], 0.0]
    return {"target": target, "yaw": 0, "pitch": TOP_PITCH, "distance": visible_h / ORTHO, "fov": 0}


def manual(topics):
    a = approval()
    MANUAL.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((PLUGIN / "plugin.json").read_text())
    entry = next(e for e in manifest["runtime"]["entries"] if e["name"] == "manual")
    every = [o["const"] for o in entry["input_schema"]["properties"]["topic"]["oneOf"] if o["const"] != "close"]
    for topic in topics or every:
        design = build(f"manual-{topic}", [step(a, "manual", {"topic": topic})])
        full = MANUAL / f"{topic}-full.png"
        snap(design, full, VIEW[0], VIEW[1], page_camera())
        crop = f"{int(VIEW[0] * (FREE_X[1] - FREE_X[0]))}x{int(VIEW[1] * (FREE_Y[1] - FREE_Y[0]))}+{int(VIEW[0] * FREE_X[0])}+{int(VIEW[1] * FREE_Y[0])}"
        out = MANUAL / f"{topic}.png"
        subprocess.run(["magick", str(full), "-crop", crop, "+repage", "-resize", "1600x", str(out)], check=True)
        full.unlink()
        print(out.relative_to(ROOT))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--manual"]:
        manual(sys.argv[2:])
    else:
        showcase()
