#!/usr/bin/env python3
"""The pictures of the PDF user manual, made headless with the released plugin.

    python3 tools/manual/renders.py                       # every picture to manual/assets/
    python3 tools/manual/renders.py pi4-lifted vents-top  # only those
    python3 tools/manual/renders.py --pages               # the in-app manual's pages too
    python3 tools/manual/renders.py --zip FILE --out DIR  # another package or folder

Run from anywhere. The package is the release zip (target/demo/casewright-0.1.1-*.zip by default),
unpacked into a scratch folder named casewright, and every run uses a scratch plugins folder, so
nothing is installed and the app is not touched. Each scene is made by plugin.run steps, as a person
would make it with Create Case and Add Opening, and drawn with `solidcraft-cli snapshot` from the
brand's camera (yaw -45 degrees, pitch 35.26 degrees) on a transparent background, trimmed: the hero
part in Casewright's copper, every other part in the family's grey (brand/kit/rules.json). The
replies of the runs are written beside the pictures (replies/<scene>.json), to check the manual's
numbers against.

The in-app manual's pages are drawn as tools/showcase.py --manual draws them (its camera and crop).
"""
import json
import math
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import showcase  # noqa: E402  (the in-app pages' camera and crop)

BRAND = json.loads((ROOT / "tools" / "icons" / "brand.json").read_text())
COPPER = BRAND["tones"]["main"]
GREY = BRAND["icon"]["shade"]  # #8E9FAF, the family's render grey
YAW, PITCH = -0.7853981633974483, 0.6154797086703874

PI4 = "Raspberry Pi 4 Model B (complete)"
DEVKITC = "ESP32-DevKitC V4 (WROOM-32E) (size and holes)"
D1 = "LOLIN D1 mini V4 (size and holes)"
HIDE = [{"command": "browser.visibility", "params": {"visible": False, "folder": f}} for f in ("sketches", "joints")]


def move(body, by):
    return {"command": "solid.move", "params": {"bodies": [body], "translate": by}}


def flip(body, by):
    """Turns a body upside down (half a turn about X through the origin), then moves it by `by`."""
    return [{"command": "solid.move", "params": {"bodies": [body], "axis": [1, 0, 0], "angle": 180}}, move(body, by)]


# name: (plugin runs [(entry, params)], commands after them, pictures [(file, look)])
# look: hero (bodies in copper), hide (bodies left out), see (see-through bodies), section, yaw, pitch, zoom,
# target (the camera's, instead of the middle of what is shown)
SCENES = {
    # chapter 1 and the cover: a Raspberry Pi 4's case, the cover lifted off its base
    "pi4-lifted": ([("create", {"board": PI4})], [move("c1 Cover", [0, 0, 25])],
                   [("pi4-lifted.png", {"hero": ["c1 Cover"]})]),
    # the same case closed, from the brand's side and from the opposite corner
    "pi4-closed": ([("create", {"board": PI4})], [],
                   [("pi4-closed.png", {"hero": ["c1 Cover"]}),
                    ("pi4-closed-back.png", {"hero": ["c1 Cover"], "yaw": YAW + math.pi})]),
    # a cut through the two screw columns at the board's Front holes (y = 3 + 3.5), seen from the Front
    "pi4-section": ([("create", {"board": PI4})], [],
                    [("pi4-section.png", {"hero": ["c1 Cover"], "section": "y=6.5,flip", "zoom": 0.8})]),
    # the base alone, and the cover alone seen from below
    "pi4-parts": ([("create", {"board": PI4})], [],
                  [("pi4-base.png", {"hide": ["c1 Cover"], "hero": []}),
                   ("pi4-cover-below.png", {"hide": ["c1 Base"], "hero": ["c1 Cover"], "pitch": -PITCH})]),
    # how the two parts lie on the printer's bed: the base as built, the cover upside down beside it
    "print-bed": ([("create", {"board": PI4})], flip("c1 Cover", [105, 62, 28.6]),
                  [("print-bed.png", {"hero": ["c1 Cover"]})]),
    # the default Custom case with three openings of your own: a notch, a hole and a round hole
    "openings": ([("create", {}),
                  ("opening", {"wall": "Front", "shape": "rounded rectangle", "width": 12, "height": 6, "position": 20, "above": 0}),
                  ("opening", {"wall": "Front", "shape": "rectangle", "width": 14, "height": 5, "position": 42, "above": 6}),
                  ("opening", {"wall": "Right", "shape": "round", "width": 8, "position": 28, "above": 6})], [],
                 [("openings.png", {"hero": ["c1 Cover"]})]),
    # vents in the Top of a Pi 4's case, and up the Front wall of the default case
    "vents-top": ([("create", {"board": PI4, "vents": "Top"})], [], [("vents-top.png", {"hero": ["c1 Cover"]})]),
    "vents-front": ([("create", {"vents": "Front"})], [], [("vents-front.png", {"hero": ["c1 Cover"]})]),
    # an ESP32-DevKitC: no screws through its holes, held on ledges and by pressers
    "esp32": ([("create", {"board": DEVKITC})], [move("c1 Cover", [0, 0, 30])],
              [("esp32-lifted.png", {"hero": ["c1 Cover"]}),
               ("esp32-cover-below.png", {"hide": ["c1 Base"], "hero": ["c1 Cover"], "pitch": -PITCH})]),
    "esp32-base": ([("create", {"board": DEVKITC})], [], [("esp32-base.png", {"hide": ["c1 Cover"], "hero": []})]),
    # extra room at the Right end of an ESP32-DevKitC's case, for its cable
    "extra-room": ([("create", {"board": DEVKITC, "extra_right": 15})], [],
                   [("extra-room-base.png", {"hide": ["c1 Cover"], "hero": []})]),
    # no board: a box round an inside of 70 x 40 mm
    "no-board": ([("create", {"board": "No board (inside size only)", "board_length": 70, "board_width": 40})],
                 [move("c1 Cover", [0, 0, 25])], [("no-board.png", {"hero": ["c1 Cover"]})]),
    # a D1 mini: two holes at one end, so corner columns hold the cover's other end
    "d1-mini": ([("create", {"board": D1})], [move("c1 Cover", [0, 0, 22])], [("d1-mini.png", {"hero": ["c1 Cover"]})]),
    # a HAT on a Raspberry Pi 4: the columns end on the HAT, cut through the far holes
    "pi4-hat": ([("create", {"board": PI4, "addon": "HAT"})], [],
                [("pi4-hat-section.png", {"hero": ["c1 Cover"], "section": "y=6.5,flip", "zoom": 0.8})]),
    # headers down: the standoffs rise so that the pins clear the floor
    "headers-down": ([("create", {"headers": "down"})], [],
                     [("headers-down-section.png", {"hero": ["c1 Cover"], "section": "y=6.5,flip", "zoom": 0.8})]),
    # three cases side by side, as in the README
    "three": ([("create", {"board": PI4, "vents": "Top"}),
               ("create", {"board": "Arduino Uno R3 (size and holes)", "pos_x": 0, "pos_y": 80}),
               ("create", {"board": DEVKITC, "pos_x": 120, "pos_y": 80, "extra_right": 15})], [],
              [("three.png", {"hero": ["c1 Cover", "c2 Cover", "c3 Cover"]})]),
}


class Cli:
    def __init__(self, package: Path, scratch: Path):
        self.pkg, self.scratch = package, scratch
        (scratch / "plugins").mkdir(exist_ok=True)
        self.base = ["solidcraft-cli", "--plugins-dir", str(scratch / "plugins")]
        out = self.call(["exec", "plugin.inspect", json.dumps({"path": str(package)})])
        self.approval = json.loads(out)["approval"]

    def call(self, args):
        r = subprocess.run(self.base + args, capture_output=True, text=True)
        if r.returncode != 0:
            raise SystemExit(f"solidcraft-cli {' '.join(args[:2])} failed:\n{r.stderr[-2000:]}")
        return r.stdout

    def step(self, entry, params):
        return {"command": "plugin.run", "params": {"path": str(self.pkg), "approval": self.approval, "entry": entry,
                                                    "preview": False, "params": params}}

    def build(self, name, runs, after, hide=True):
        """The design the runs and commands make; sketches and joints hidden, except for a manual page,
        which is made of sketches."""
        script = self.scratch / f"{name}.json"
        script.write_text(json.dumps({"commands": [self.step(e, p) for e, p in runs] + after + (HIDE if hide else [])}))
        design = self.scratch / f"{name}.sc"
        design.unlink(missing_ok=True)
        replies = json.loads(self.call(["run", str(script), "--quiet", "--results", "--save", str(design)]))
        return design, [r.get("result", r) for r in replies[:len(runs)]]

    def bodies(self, design):
        out = self.scratch / "eval.json"
        self.call(["eval", str(design), "--quiet", "--json-out", str(out)])
        return {b["name"]: b["bbox"] for b in json.loads(out.read_text())["bodies"]}


def frame(boxes, look):
    """A camera on the brand's angles that holds every body shown; the picture is trimmed afterwards."""
    lo = [min(b["min"][i] for b in boxes) for i in range(3)]
    hi = [max(b["max"][i] for b in boxes) for i in range(3)]
    if look.get("section", "").startswith("y="):
        lo[1] = max(lo[1], float(look["section"][2:].split(",")[0]))
    centre = [(a + b) / 2 for a, b in zip(lo, hi)]
    size = math.dist(lo, hi)
    return {"target": look.get("target", centre), "yaw": look.get("yaw", YAW), "pitch": look.get("pitch", PITCH),
            "distance": size * 1.9 * look.get("zoom", 1.0)}


def picture(cli, design, out, look):
    shown = {n: b for n, b in cli.bodies(design).items() if n not in look.get("hide", [])}
    hide = cli.scratch / "hide.json"
    hide.write_text(json.dumps({"commands": [{"command": "browser.visibility", "params": {"items": [n], "visible": False}}
                                             for n in look.get("hide", [])]}))
    args = ["snapshot", str(hide), "--in", str(design), "--out", str(cli.scratch / "raw.png"), "--width", "2400", "--height", "1800",
            "--camera", json.dumps(frame(list(shown.values()), look)), "--no-grid", "--no-axes", "--transparent",
            "--quality", "fine"]
    for name in cli.bodies(design):
        if name not in look.get("hide", []):
            colour = COPPER if name in look.get("hero", []) else GREY
            see = ",opacity=0.35" if name in look.get("see", []) else ""
            args += ["--body", f"{name}:color={colour}{see}"]
    if "section" in look:
        args += ["--section", look["section"]]
    cli.call(args)
    subprocess.run(["magick", str(cli.scratch / "raw.png"), "-trim", "+repage", "-bordercolor", "none", "-border", "12",
                    "-resize", "1400x1400>", "-strip", str(out)], check=True)
    print(out)


def pages(cli, out: Path):
    manifest = json.loads((cli.pkg / "plugin.json").read_text())
    entry = next(e for e in manifest["runtime"]["entries"] if e["name"] == "manual")
    for topic in [o["const"] for o in entry["input_schema"]["properties"]["topic"]["oneOf"] if o["const"] != "close"]:
        design, _ = cli.build(f"page-{topic}", [("manual", {"topic": topic})], [], hide=False)
        full = cli.scratch / "page-full.png"
        cli.call(["snapshot", str(design), "--out", str(full), "--width", str(showcase.VIEW[0]), "--height",
                  str(showcase.VIEW[1]), "--camera", json.dumps(showcase.page_camera()), "--no-grid", "--no-axes",
                  "--quality", "fine"])
        (fx0, fx1), (fy0, fy1), (w, h) = showcase.FREE_X, showcase.FREE_Y, showcase.VIEW
        crop = f"{int(w * (fx1 - fx0))}x{int(h * (fy1 - fy0))}+{int(w * fx0)}+{int(h * fy0)}"
        dst = out / f"page-{topic}.png"
        subprocess.run(["magick", str(full), "-crop", crop, "+repage", "-resize", "1600x", "-strip", str(dst)], check=True)
        print(dst)


def main(argv):
    zip_path = next(iter(sorted((ROOT / "target" / "demo").glob("casewright-0.1.1-*.zip"))), None)
    out = ROOT / "manual" / "assets"
    names, want_pages = [], False
    it = iter(argv)
    for a in it:
        if a == "--zip":
            zip_path = Path(next(it))
        elif a == "--out":
            out = Path(next(it))
        elif a == "--pages":
            want_pages = True
        else:
            names.append(a)
    if zip_path is None or not zip_path.is_file():
        raise SystemExit("no package: give the release zip with --zip")
    out.mkdir(parents=True, exist_ok=True)
    (out / "replies").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="casewright-manual-") as tmp:
        tmp = Path(tmp)
        pkg = tmp / "casewright"  # a package folder is named after its plugin's id
        with zipfile.ZipFile(zip_path) as z:
            z.extractall(pkg)
        cli = Cli(pkg, tmp)
        for name in names or ([] if want_pages and not names else list(SCENES)):
            runs, after, pics = SCENES[name]
            design, replies = cli.build(name, runs, after)
            (out / "replies" / f"{name}.json").write_text(json.dumps(replies, indent=1))
            for file, look in pics:
                picture(cli, design, out / file, look)
        if want_pages:
            pages(cli, out)
    shutil.rmtree(ROOT / "tools" / "__pycache__", ignore_errors=True)


if __name__ == "__main__":
    main(sys.argv[1:])
