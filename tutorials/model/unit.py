"""The unit: a sampler of the SP-404A's size and layout.

Where each control is comes from the emulator's own drawing (`crates/four0four-next-emu/assets/panel.svg`), so the names are the
emulator's. The drawing is flat, and simpler than the machine. The shape comes from the end views in the SP-404A's Reference manual
(page 4) and from photos:
- 177.6 x 256.7 x 72.1 mm in all, knobs and feet included;
- a wedge: 39.5 mm thick at the front and 54 mm at the back, on feet of 3.5 mm;
- a folded top plate with square corners, over a case that is widest at a toothed rubber strip 15 mm below the plate;
- tapered knobs in shallow dishes, slanted effect buttons;
- every button is part of one sheet of milky rubber: soft edges, sides that lean in, and on pads 1 to 12 a dark film printed flat on top.
"""
import json
import math
import pathlib
import re

import bmesh
from mathutils import Matrix

from shapes import add, box, inset, lathe, loft, material, rounded, slab

WIDTH, DEPTH, HEIGHT = 177.6, 256.7, 72.1
FRONT, BACK, FEET = 39.5, 54.0, 3.5
X0, X1, Y0, Y1 = 6, 942, 200, 1578              # the top panel in the drawing
SX, SY = WIDTH / (X1 - X0), DEPTH / (Y1 - Y0)
S = (SX + SY) / 2
TILT = math.atan((BACK - FRONT) / DEPTH)

EFFECTS = json.loads((pathlib.Path(__file__).parent.parent / "effects.json").read_text())

DARK = dict(colour=(0.012, 0.012, 0.014), rough=0.45)


def px(x):
    return (x - (X0 + X1) / 2) * SX


def py(y):
    return ((Y0 + Y1) / 2 - y) * SY


def uv(p):
    return p.x / WIDTH + 0.5, p.y / DEPTH + 0.5


def controls(svg):
    """The drawing's buttons: name -> (x, y, w, h), and the round ones as (x, y, r)."""
    found = {}
    for name, body in re.findall(r'<g id="btn-([\w-]+)">(.*?)>\s*(?:<rect|</g>|\n)', svg):
        n = {k: float(v) for k, v in re.findall(r'(?<![\w-])(x|y|width|height|cx|cy|r)="([\d.]+)"', body)}
        found[name] = (n["cx"], n["cy"], n["r"]) if "cx" in n else (n["x"], n["y"], n["width"], n["height"])
    return found


def knobs(svg):
    return {n: (float(x), float(y)) for n, x, y in re.findall(r'<g id="knob-([\w-]+)"><circle cx="([\d.]+)" cy="([\d.]+)"', svg)}


def bed_outline(steps=20, r=9):
    """The bed of the effect buttons: two arcs of a circle, with a small rounded corner where they meet its straight edges."""
    cx, cy, big = EFFECTS["bed"]["circle"]
    half = (EFFECTS["bed"]["bottom"] - EFFECTS["bed"]["top"]) / 2
    x = math.sqrt((big - r) ** 2 - (half - r) ** 2)
    end = math.asin((half - r) / (big - r))
    side = [(x + r * math.cos(a), -(half - r) - r * math.sin(-a)) for a in (-math.pi / 2 + (math.pi / 2 - end) * k / 6 for k in range(6))]
    side += [(big * math.cos(a), big * math.sin(a)) for a in (-end + 2 * end * k / steps for k in range(steps + 1))]
    side += [(p, -q) for p, q in reversed(side[:6])]
    middle = EFFECTS["middle"]
    right = [(cx + p, cy - q) for p, q in side]           # from the lower corner up
    return [(px(p), py(q)) for p, q in right + [(2 * middle - p, 2 * cy - q) for p, q in right]]


def soft_edge(top, r, lean, steps=6):
    """A rubber button's side, from the plate up, as (how far in, height): it leans in, then rounds over into the top."""
    turn = [math.pi / 2 * k / steps for k in range(steps + 1)]
    return [(0, -0.6), *((lean + r * (1 - math.cos(a)), top - r * (1 - math.sin(a))) for a in turn)]


def cap(name, shape, root):
    pad = name.isdigit()
    big = name in ("hold", "ext-source", "sub-pad")
    top = 5.4 if pad or big else 4.2
    soft, lean = (1.25, 0.35) if pad or big else (0.8, 0.25)
    if len(shape) == 3:
        x, y, r = shape
        r *= S
        profile = [(r - d, z) for d, z in soft_edge(top, soft, lean)] + [(0, top + 0.05)]
        at = (px(x), py(y), 0)
        bm = lathe(profile, 64, at)
    else:
        x, y, w, h = shape
        x, w, up, down = EFFECTS["buttons"].get(name, (x, w, 0, 0))
        points = [(px(x + down), py(y + h)), (px(x + w + down), py(y + h)), (px(x + w + up), py(y)), (px(x + up), py(y))]
        at = (px(x + w / 2), py(y + h / 2), 0)
        corner = 2.1 if pad or big else 1.4
        bm = loft([[(p.x, p.y, z) for p in rounded(inset(points, d), max(corner - d * 0.5, 0.3))] for d, z in soft_edge(top, soft, lean)])
    add("btn-" + name, bm, material("pad" if pad else "cap"), at, root, uv)


def case(root):
    """The plate, the case under it, the rubber strips and the feet."""
    flat, edge, drop, t = 82.6, 86.4, -15.2, 1.2
    top = [(-edge, drop), (-flat - 1.1, -1.6), (-flat - 0.5, -0.5), (-flat + 0.6, 0), (flat - 0.6, 0), (flat + 0.5, -0.5), (flat + 1.1, -1.6),
           (edge, drop)]
    under = [(edge - t, drop), (flat - 0.2, -t - 0.8), (-flat + 0.2, -t - 0.8), (-edge + t, drop)]
    y = DEPTH / 2
    add("plate", loft([[(x, v, z) for x, z in top + under] for v in (-y, y)]), material("plate"), parent=root, uv=uv, sharp=25)

    def section(v, d, shrink):
        half = [(83.6, -2.1), (85.4, -14.8), (85.4, -24.6), (78.8, -d + 2.6), (76.4, -d)]
        half = [(x - shrink, max(min(z, -2.1 - shrink), -d + shrink)) for x, z in half]
        return [(x, v, z) for x, z in half] + [(-x, v, z) for x, z in reversed(half)]
    y -= 0.3
    ends = [section(-y, FRONT, 0.8), section(-y + 0.8, FRONT, 0), section(y - 0.8, BACK, 0), section(y, BACK, 0.8)]
    add("case", loft(ends), material("plastic", **DARK), parent=root, sharp=20)

    bm = bmesh.new()
    y = DEPTH / 2 - 0.4
    n = 44
    pitch = 2 * y / n
    for side in (-1, 1):
        pieces = [(-y, y, 87.4)] + [(-y + pitch * k, -y + pitch * (k + 0.58), WIDTH / 2) for k in range(n)]
        for a, b, x in pieces:
            ring = [(85, -15.0), (x - 0.4, -15.0), (x, -15.5), (x, -23.6), (x - 0.4, -24.1), (85, -24.1)]
            loft([[(side * u, v, w) for u, w in ring] for v in (a, b)], bm=bm)
    add("strips", bm, material("rubber", (0.01, 0.01, 0.011), 0.8), parent=root)

    bm = bmesh.new()
    for x in (-52, 52):
        for v, d in ((-108, FRONT), (108, BACK)):
            z = -d - (v + (DEPTH / 2 if v < 0 else -DEPTH / 2)) * math.tan(TILT)
            part = lathe([(6.5, z - FEET), (6.5, z + 1)], 24, (x, v, 0))
            part.verts.ensure_lookup_table()
            loft([[p.co.copy() for p in part.verts[:24]], [p.co.copy() for p in part.verts[24:]]], bm=bm)
            part.free()
    add("feet", bm, material("rubber"), parent=root)

    steel = material("steel", (0.62, 0.62, 0.6), 0.28, 1.0)
    for x, v in ((90, 272), (858, 272), (85, 1495), (865, 1495)):
        at = (px(x), py(v), 0)
        r = 11 * S
        add("screw", lathe([(r, 0), (r, 1.9), (r - 0.3, 2.3), (1.15, 2.3)], 32, at, end=False), steel, at, root)
        add("screw-socket", lathe([(1.15, 2.3), (1.1, 0.9), (0, 0.8)], 6, at, start=False), material("plastic"), at, root)


def raised(root):
    """The band under the knobs, the bed of the effect buttons, and the display."""
    plate = material("plate")
    add("knob-band", slab(box(px(116), py(446), px(834), py(328)), 58 * S, -0.2, 0.9, 0.5), plate, parent=root, uv=uv)
    add("effects-bed", loft([[(p.x, p.y, z) for p in inset(bed_outline(), d)] for d, z in ((0, -0.2), (0, 0.5), (0.15, 0.8), (0.45, 0.9))]), plate, parent=root, uv=uv)
    at = (px(478), py(650), 0)
    r = 172 * S
    inner = 148 * S
    ring = [(r, 0), (r, 2.4), (r - 0.3, 3.0), (r - 0.9, 3.3), (inner + 1.0, 3.3), (inner + 0.2, 2.9), (inner, 1.6)]
    add("display-ring", lathe(ring, 96, at, end=False), material("satin", **DARK), at, root)
    dome = [(inner * math.cos(a), 1.6 + 1.1 * math.sin(a)) for a in (math.pi / 2 * k / 10 for k in range(11))]
    add("display", lathe(dome, 96, at, start=False), material("display"), at, root,
        uv=lambda p: ((p.x - at[0]) / inner / 2 + 0.5, (p.y - at[1]) / inner / 2 + 0.5))
    add("peak", lathe([(1.1, 0.8), (1.1, 1.2), (0.6, 1.6), (0, 1.7)], 24, (px(697), py(432), 0)),
        material("peak", (0.12, 0.005, 0.005), 0.25), (px(697), py(432), 0), root)


def knob(name, x, y, root):
    at = (px(x), py(y), 0.9)
    r = 50 * S
    dish = [(r, -0.2), (r - 0.1, 0.5), (r - 0.5, 0.8), (r - 1.1, 0.8), (r - 2.2, 0.3), (6.3, 0.1), (0, 0.1)]
    add("dish-" + name, lathe(dish, 64, at), material("satin"), at, root)
    top = HEIGHT - FEET - (at[1] * math.sin(TILT) + FRONT + DEPTH / 2 * math.tan(TILT)) - 0.9
    body = [(5.75, 0.5), (5.75, 1.6), (5.55, 2.2), (4.95, top - 0.9), (4.7, top - 0.5)]
    o = add("knob-" + name, lathe(body, 64, at, end=False), material("knob", (0.014, 0.014, 0.016), 0.5), at, root)
    crown = add("crown", lathe([(4.7, top - 0.5), (4.5, top - 0.15), (4.0, top), (0, top + 0.12)], 64, start=False),
                material("crown", (0.78, 0.79, 0.8), 0.32, 0.9))
    crown.parent = o
    line = slab(box(-0.45, 1.7, 0.45, 4.9), 0.2, top - 0.6, top + 0.16, 0.05)
    mark = add("pointer", line, material("ink", (0.01, 0.01, 0.01), 0.5))
    mark.parent = o


def ends(root):
    """The front edge, and the sockets at the back. Places are measured on photos of both ends."""
    front, back = -DEPTH / 2 + 0.3, DEPTH / 2 - 0.3
    facing = Matrix.Rotation(math.pi / 2, 4, "X")

    def round_part(name, profile, x, y, z, mat, away=False, steps=40):
        bm = lathe(profile, steps)
        bm.transform(Matrix.Translation((x, y, z)) @ (Matrix.Rotation(math.pi, 4, "Z") if away else Matrix()) @ facing)
        add(name, bm, mat, (x, y, z), root)
    satin, steel, plastic = material("satin"), material("steel"), material("plastic")
    hole = material("hole", (0.002, 0.002, 0.002), 0.9)
    for name, x in (("phones", -57.2), ("mic-in", 56.2)):
        round_part("jack-" + name, [(6.4, 0), (6.4, 1.2), (5.8, 1.7), (4.3, 1.7)], x, front, -29.2, satin)
        round_part("nut-" + name, [(4.3, 1.7), (3.4, 1.5), (3.2, 0.4)], x, front, -29.2, steel)
        round_part("hole-" + name, [(3.25, 0.45), (0, 0.4)], x, front, -29.2, hole)
    round_part("knob-mic-level", [(4.6, 0), (4.4, 2.6), (3.9, 3.0), (0, 3.0)], 35.1, front, -29.4, satin)
    cover = slab(box(-47.7, -37.4, 25.2, -16.2), 0.8, 0, 1.0, 0.4)
    cover.transform(Matrix.Translation((0, front, 0)) @ facing)
    add("sd-cover", cover, plastic, parent=root)
    # At the back, X is measured from the right end, as the photo shows it.
    side = WIDTH / 2
    for x, colour in ((96.5, "rca-red"), (110.5, "rca-white"), (126.9, "rca-red"), (140.7, "rca-white")):
        paint = material(colour, (0.35, 0.02, 0.02) if colour.endswith("red") else (0.7, 0.7, 0.68), 0.4)
        round_part("jack-line", [(4.6, 0), (4.6, 1.5), (4.2, 2.0), (3.4, 2.0)], side - x, back, -28.7, paint, True)
        round_part("jack-line-pin", [(3.4, 0), (3.4, 7.5), (2.8, 7.8), (1.4, 7.8), (1.4, 1)], side - x, back, -28.7, steel, True)
    round_part("jack-midi", [(7.6, 0), (7.6, 0.9), (7.0, 1.2), (0, 0.8)], side - 73, back, -32, satin, True)
    dc = slab(box(-4.7, -6, 4.7, 6), 0.4, 0, 0.8, 0.2)
    dc.transform(Matrix.Translation((side - 32, back, -29.5)) @ Matrix.Rotation(math.pi, 4, "Z") @ facing)
    add("jack-dc", dc, satin, parent=root)


def build(svg, root):
    case(root)
    raised(root)
    for name, shape in controls(svg).items():
        cap(name, shape, root)
    for name, (x, y) in knobs(svg).items():
        knob(name, x, y, root)
    ends(root)
    root.rotation_euler = (TILT, 0, 0)
    root.location = (0, 0, FEET + DEPTH / 2 * math.sin(TILT) + FRONT * math.cos(TILT))
