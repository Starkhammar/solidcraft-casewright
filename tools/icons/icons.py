#!/usr/bin/env python3
"""Draws Casewright's icons (casewright/icons/*.svg: the ribbon, the menus, a dialog's header) in the
xxxWright family style: an isometric view (64 x 64 units), a navy outline of 1.5, silhouettes of 2.55,
neutral grey faces and the plugin's own tones (tint, main, deep). SolidCraft lets an entry's icon
use only its own palette, so the entry icons take the app's colour family nearest the brand's tones
(Casewright's copper: the app's orange); the plugin icon, the ribbon group's, keeps the brand's.

The colours come from one place, tools/icons/brand.json, a copy of the brand kit's rules (the icon's
neutral faces and outline) and of Casewright's tones. The plugin icon itself is the kit's drawing
(tools/icons/casewright-template.svg, colour slots var(--...)) with those colours filled in; the entry
icons are drawn here in the same projection and filled the same way. SolidCraft draws no paint
inherited from the <svg> root, so every element names its own fill and stroke.

    python3 tools/icons/icons.py                 # redraw casewright/icons/ from brand.json
    python3 tools/icons/icons.py --from-kit DIR  # first take brand.json, the template and the README
                                                 # logo from the brand kit at DIR (its kit/ and out/)
"""
import argparse
import json
import math
import re
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
OUT = ROOT / "casewright" / "icons"
BRAND = HERE / "brand.json"
TEMPLATE = HERE / "casewright-template.svg"
LOGO = ROOT / "docs" / "images" / "casewright-logo.svg"

C30 = math.cos(math.radians(30))
EDGE, BOLD = 1.5, 2.55


def from_kit(kit_root: Path) -> None:
    rules = json.loads((kit_root / "kit" / "rules.json").read_text())
    plugin = json.loads((kit_root / "kit" / "plugins" / "casewright.json").read_text())
    brand = {
        "about": "Taken from the xxxWright brand kit by tools/icons/icons.py --from-kit; the one place "
                 "Casewright's colours are read from.",
        "tones": plugin["tones"],
        "icon": rules["icon"],
        "ink": rules["ink"],
    }
    BRAND.write_text(json.dumps(brand, indent=2) + "\n")
    shutil.copyfile(kit_root / "kit" / plugin["icon"], TEMPLATE)
    LOGO.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(kit_root / "out" / "casewright" / "casewright-logo-for-light-backgrounds.svg", LOGO)


# SolidCraft's icon palette (0.54.1): an entry icon (x-solidcraft-icon) may use only these colours,
# or `plugin check` warns and the app shows the generic icon; the ribbon group's icon may use any.
# Each family is tint, main, deep, as the brand's tones are.
APP_FAMILIES = {
    "blue": ("#b9ddf8", "#328bd3", "#236ead"),
    "orange": ("#f1d2af", "#c06f00", "#a45000"),
    "yellow": ("#e5d99b", "#a28200", "#826700"),
}
APP_NEUTRALS = {"#ffffff", "#6f879c", "#34465b", "#e2e8ef", "#b8c3cf", "#8e9faf"}


def rgb(c):
    return tuple(int(c[i:i + 2], 16) for i in (1, 3, 5))


def app_tones(tones: dict) -> dict:
    """The brand's tones as the entry icons may show them: the app's family nearest to them, tone
    for tone (Casewright's copper comes out as the app's orange)."""
    roles = ("tint", "main", "deep")
    dist = lambda a, b: sum((x - y) ** 2 for x, y in zip(rgb(a), rgb(b)))
    family = min(APP_FAMILIES.values(), key=lambda f: sum(dist(tones[r], c) for r, c in zip(roles, f)))
    return dict(zip(roles, family))


def fill(svg: str, slots: dict) -> str:
    for k, v in slots.items():
        svg = svg.replace(f"var(--{k})", v)
    left = re.findall(r"var\(--[a-z]+\)", svg)
    if left:
        raise SystemExit(f"no colour for {', '.join(sorted(set(left)))}")
    return svg


class Scene:
    """Faces in world space (+x right-down, +y left-down, +z up; the viewer at (1, 1, 1)), drawn in
    the order given and fitted to the icon's middle 57 units."""

    def __init__(self):
        self.shapes = []  # (kind, points3d, fill, width, extra)

    def face(self, pts, fill, width=EDGE):
        self.shapes.append(("face", pts, fill, width))

    def outline(self, pts, width=BOLD, closed=True):
        self.shapes.append(("line" if closed else "open", pts, "none", width))

    def ring(self, outer, inner, fill):
        """A face with a hole: the rim of an open base."""
        self.shapes.append(("ring", outer + inner, fill, EDGE, len(outer)))

    def box(self, x0, x1, y0, y1, z0, z1, top, front, right):
        self.face([(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], top)
        self.face([(x0, y1, z1), (x1, y1, z1), (x1, y1, z0), (x0, y1, z0)], front)
        self.face([(x1, y0, z1), (x1, y1, z1), (x1, y1, z0), (x1, y0, z0)], right)

    def silhouette(self, x0, x1, y0, y1, z0, z1):
        self.outline([(x0, y0, z1), (x1, y0, z1), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0), (x0, y1, z1)])

    def svg(self, title, badge=None):
        raw = lambda x, y, z: ((x - y) * C30, (x + y) * 0.5 - z)
        flat = [raw(*p) for shape in self.shapes for p in shape[1]]
        xs, ys = [p[0] for p in flat], [p[1] for p in flat]
        span = max(max(xs) - min(xs), max(ys) - min(ys))
        # with a badge the scene keeps clear of the top right corner
        size, centre = (50.0, (29.0, 35.0)) if badge else (57.0, (32.0, 32.0))
        s = size / span
        cx, cy = centre[0] - (min(xs) + max(xs)) / 2 * s, centre[1] - (min(ys) + max(ys)) / 2 * s
        p = lambda q: (cx + raw(*q)[0] * s, cy + raw(*q)[1] * s)
        d = lambda pts: "M" + "L".join(f"{a:.2f} {b:.2f}" for a, b in map(p, pts))
        out = []
        for kind, pts, fill, width, *more in self.shapes:
            if kind == "ring":
                n = more[0]
                path, extra = f"{d(pts[:n])}Z{d(pts[n:])}Z", ' fill-rule="evenodd"'
            else:
                path, extra = d(pts) + ("" if kind == "open" else "Z"), ""
            out.append(f'  <path d="{path}" fill="{fill}"{extra} stroke="var(--outline)" stroke-width="{width}" '
                       'stroke-linejoin="round" stroke-linecap="round"/>')
        if badge:
            out.append(badge_svg(badge))
        return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">\n'
                f"  <title>{title}</title>\n" + "\n".join(out) + "\n</svg>\n")


def badge_svg(sign):
    """A round badge at the top right: plus (add) or minus (remove), white on the plugin's main tone."""
    cx, cy, r = 51.5, 12.5, 10.0
    bar = (f'  <path d="M{cx - 5.5:.2f} {cy:.2f}L{cx + 5.5:.2f} {cy:.2f}" fill="none" stroke="#FFFFFF" '
           'stroke-width="3" stroke-linecap="round"/>')
    if sign == "+":
        bar += (f'\n  <path d="M{cx:.2f} {cy - 5.5:.2f}L{cx:.2f} {cy + 5.5:.2f}" fill="none" stroke="#FFFFFF" '
                'stroke-width="3" stroke-linecap="round"/>')
    return (f'  <circle cx="{cx}" cy="{cy}" r="{r}" fill="var(--main)" stroke="var(--outline)" stroke-width="{EDGE}"/>\n'
            + bar)


# the case of the kit's icon: outside length, width, base height, wall, floor
L, W, HB, T, F = 40.0, 26.0, 8.0, 2.8, 1.8
HC = 5.0


def closed_case(sc, x=0.0, y=0.0, z=0.0, l=L, w=W):
    """A case with its cover seated: the base's sides in grey, the cover in the plugin's tint."""
    sc.box(x, x + l, y, y + w, z, z + HB, "var(--top)", "var(--side)", "var(--shade)")
    sc.box(x, x + l, y, y + w, z + HB, z + HB + HC, "var(--tint)", "var(--side)", "var(--shade)")
    sc.outline([(x, y + w, z + HB), (x + l, y + w, z + HB), (x + l, y, z + HB)], EDGE, closed=False)
    sc.silhouette(x, x + l, y, y + w, z, z + HB + HC)


def stadium(cx, cz, w, h, at_y, n=10):
    r = h / 2
    pts = []
    for i in range(n + 1):
        a = -math.pi / 2 + math.pi * i / n
        pts.append((cx + w / 2 - r + r * math.cos(a), at_y, cz + r * math.sin(a)))
    for i in range(n + 1):
        a = math.pi / 2 + math.pi * i / n
        pts.append((cx - w / 2 + r + r * math.cos(a), at_y, cz + r * math.sin(a)))
    return pts


def wall_with_opening(sc):
    """A base without its cover, a USB-C opening in its long front wall."""
    sc.face([(T, T, HB), (L - T, T, HB), (L - T, T, F), (T, T, F)], "var(--side)")
    sc.face([(T, T, HB), (T, W - T, HB), (T, W - T, F), (T, T, F)], "var(--shade)")
    sc.face([(T, T, F), (L - T, T, F), (L - T, W - T, F), (T, W - T, F)], "var(--side)")
    sc.ring([(0, 0, HB), (L, 0, HB), (L, W, HB), (0, W, HB)],
            [(T, T, HB), (T, W - T, HB), (L - T, W - T, HB), (L - T, T, HB)], "var(--top)")
    sc.face([(0, W, HB), (L, W, HB), (L, W, 0), (0, W, 0)], "var(--side)")
    sc.face([(L, 0, HB), (L, W, HB), (L, W, 0), (L, 0, 0)], "var(--shade)")
    sc.face(stadium(16.0, 4.4, 14.0, 4.6, W), "var(--deep)")
    sc.silhouette(0, L, 0, W, 0, HB)


def create():
    sc = Scene()
    closed_case(sc)
    return sc.svg("Create Case", "+")


def opening():
    sc = Scene()
    wall_with_opening(sc)
    return sc.svg("Add Opening", "+")


def remove_opening():
    sc = Scene()
    wall_with_opening(sc)
    return sc.svg("Remove Opening", "-")


def edit():
    sc = Scene()
    closed_case(sc)
    # a pencil lying across the cover, its point at the front right
    z = HB + HC
    x0, x1, y, t = 6.0, 36.0, 9.0, 4.0
    sc.box(x0, x1, y, y + t, z, z + t, "var(--main)", "var(--deep)", "var(--deep)")
    tip = [(x1, y, z + t), (x1 + 7, y + t / 2, z + t / 2), (x1, y + t, z + t)]
    sc.face(tip, "var(--top)")
    sc.face([(x1, y + t, z + t), (x1 + 7, y + t / 2, z + t / 2), (x1, y + t, z)], "var(--side)")
    sc.face([(x0 - 4, y, z + t), (x0, y, z + t), (x0, y + t, z + t), (x0 - 4, y + t, z + t)], "var(--tint)")
    sc.face([(x0 - 4, y + t, z + t), (x0, y + t, z + t), (x0, y + t, z), (x0 - 4, y + t, z)], "var(--side)")
    return sc.svg("Edit Case")


def list_icon():
    sc = Scene()
    # three flat cases stacked with a gap, as the lines of a list
    for k in range(3):
        z = k * 14.0
        sc.box(0, L, 0, W, z, z + 3.5, "var(--top)", "var(--side)", "var(--shade)")
        sc.box(0, L, 0, W, z + 3.5, z + 6.0, "var(--tint)", "var(--side)", "var(--shade)")
        sc.silhouette(0, L, 0, W, z, z + 6.0)
    return sc.svg("List Cases")


def manual():
    sc = Scene()
    # an open book lying flat: two pages, a few lines in the plugin's tone
    l, w, t = 24.0, 34.0, 3.0
    sc.box(0, l, 0, w, 0, t, "var(--top)", "var(--side)", "var(--shade)")
    sc.box(l, 2 * l, 0, w, 0, t, "var(--top)", "var(--side)", "var(--shade)")
    for k in range(3):
        yy = 7.0 + k * 8.5
        for x0 in (3.0, l + 3.0):
            sc.face([(x0, yy, t), (x0 + l - 6, yy, t), (x0 + l - 6, yy + 2.2, t), (x0, yy + 2.2, t)],
                    "var(--main)" if k == 0 else "var(--deep)", 0.8)
    sc.silhouette(0, 2 * l, 0, w, 0, t)
    return sc.svg("Manual")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--from-kit", type=Path)
    a = ap.parse_args()
    if a.from_kit:
        from_kit(a.from_kit)
    brand = json.loads(BRAND.read_text())
    slots = {**brand["icon"], **brand["tones"]}
    OUT.mkdir(parents=True, exist_ok=True)
    plugin = TEMPLATE.read_text()
    plugin = re.sub(r"<!--.*?-->\s*", "", plugin, flags=re.S)
    icons = {
        "casewright": plugin,
        "create": create(),
        "opening": opening(),
        "remove-opening": remove_opening(),
        "edit": edit(),
        "list": list_icon(),
        "manual": manual(),
    }
    neutrals = {k.lower() for k in brand["icon"].values()}
    assert neutrals <= APP_NEUTRALS, f"the brand's icon greys are not all the app's: {neutrals - APP_NEUTRALS}"
    entry_slots = {**slots, **app_tones(brand["tones"])}
    for name, svg in icons.items():
        # the plugin icon (the ribbon group's) in the brand's own tones; the entries' in the app's
        (OUT / f"{name}.svg").write_text(fill(svg, slots if name == "casewright" else entry_slots))
        print(f"casewright/icons/{name}.svg")


if __name__ == "__main__":
    main()
