"""The night desk: a lamp, a puzzle cube, a small coffee cup and SD cards. Our own designs, with no brand on them.

World millimetres: the unit stands at the origin, the table's top is z = 0, and the viewer is on the -Y side.
"""
import math

import bmesh
import bpy
from mathutils import Matrix, Vector

from shapes import add, box, inset, lathe, loft, material, slab, tube


def place(bm, at, turn=0.0, tip=None):
    m = Matrix.Translation(at) @ Matrix.Rotation(math.radians(turn), 4, "Z")
    bm.transform(m @ tip if tip else m)
    return bm


def lamp():
    """Out of the overhead shot; the angled ones see it. Its bulb is where the renderer puts the light: the object `lamp-light`."""
    paint = material("lamp", (0.02, 0.055, 0.05), 0.35, 0.0, 0.5)
    brass = material("brass", (0.62, 0.42, 0.16), 0.3, 1.0)
    foot = Vector((-350, 265, 0))
    elbow, head = Vector((-430, 250, 230)), Vector((-318, 150, 345))
    add("lamp-foot", place(lathe([(78, 0), (78, 9), (75, 13), (12, 17), (9, 26), (0, 26)], 64), foot), paint)
    tube("lamp-arm", [foot + Vector((0, 0, 20)), elbow], 5, brass, smooth=False)
    tube("lamp-arm-2", [elbow, head], 5, brass, smooth=False)
    add("lamp-elbow", place(lathe([(9, -9), (11, -6), (11, 6), (9, 9)], 32), elbow, tip=Matrix.Rotation(math.pi / 2, 4, "X")), brass)
    aim = (Vector((-40, 10, 0)) - head).normalized()
    tip = Vector((0, 0, -1)).rotation_difference(aim).to_matrix().to_4x4()
    shade = [(14, 34), (20, 30), (24, 8), (66, -62), (67, -66), (65, -66), (63.5, -62), (22, 5), (4, 4)]
    add("lamp-shade", place(lathe(shade, 64), head, tip=tip), paint)
    bulb = [(0.1, -46), (12, -43), (19, -34), (19, -26), (12, -10), (9, 2)]
    o = add("lamp-bulb", place(lathe(bulb, 32), head, tip=tip), material("bulb", (1.0, 0.72, 0.42), 0.5, glow=1.0))
    light = add("lamp-light", lathe([(1, 0), (1, 1)], 6), material("bulb"))
    light.location = head + aim * 40
    return o


def cube(at, turn):
    """A 3 x 3 x 3 puzzle cube, really scrambled: the moves are played on it. Its top layer is left a little turned."""
    size, gap = 19.0, 0.35
    colours = {(0, 0, 1): ("white", (0.72, 0.72, 0.69)), (0, 0, -1): ("yellow", (0.80, 0.55, 0.015)),
               (0, -1, 0): ("green", (0.008, 0.24, 0.05)), (0, 1, 0): ("blue", (0.008, 0.045, 0.34)),
               (1, 0, 0): ("red", (0.42, 0.010, 0.014)), (-1, 0, 0): ("orange", (0.80, 0.15, 0.008))}
    grid = [Vector((x, y, z)) for x in (-1, 0, 1) for y in (-1, 0, 1) for z in (-1, 0, 1) if x or y or z]
    tiles = [(p, Vector(n), name) for n, (name, _) in colours.items() for p in grid if p.dot(Vector(n)) == 1]
    for axis, side, quarters in ((0, 1, 1), (2, 1, 1), (1, -1, 1), (0, -1, 3), (2, -1, 1), (1, 1, 2), (0, 1, 1), (2, 1, 3), (1, -1, 1),
                                 (0, -1, 1), (2, 1, 1), (1, 1, 1)):
        m = Matrix.Rotation(math.pi / 2 * quarters, 3, "XYZ"[axis])
        whole = lambda v: Vector([round(c) for c in m @ v])
        tiles = [(whole(p), whole(n), c) if round(p[axis]) == side else (p, n, c) for p, n, c in tiles]
    stand = Matrix.Translation(Vector(at) + Vector((0, 0, 1.5 * size))) @ Matrix.Rotation(math.radians(turn), 4, "Z")
    layer = lambda p: stand @ Matrix.Rotation(math.radians(13 if p.z == 1 else 0), 4, "Z")
    body = bmesh.new()
    for p in grid:
        made = bmesh.ops.create_cube(body, size=size - gap, matrix=layer(p) @ Matrix.Translation(p * size))
        edges = list({e for v in made["verts"] for e in v.link_edges})
        bmesh.ops.bevel(body, geom=edges, offset=1.5, segments=4, profile=0.5, affect="EDGES")
    add("cube", body, material("cube", (0.010, 0.010, 0.011), 0.38))
    for name, colour in colours.values():
        bm = bmesh.new()
        for p, n, c in tiles:
            if c == name:
                tile = slab(box(-7.9, -7.9, 7.9, 7.9), 2.2, -0.2, 0.35, 0.25)
                face = Matrix.Translation(p * size + n * (size - gap) / 2) @ Vector((0, 0, 1)).rotation_difference(n).to_matrix().to_4x4()
                tile.transform(layer(p) @ face)
                mesh = bpy.data.meshes.new("tile")
                tile.to_mesh(mesh)
                tile.free()
                bm.from_mesh(mesh)
                bpy.data.meshes.remove(mesh)
        add("cube-" + name, bm, material("cube-" + name, colour, 0.3))


def cup():
    """A small coffee cup, behind the unit's right side so that it leaves the picture to the unit."""
    glaze = material("cup", (0.42, 0.13, 0.05), 0.3, 0.0, 0.7)
    at = Vector((183, 78, 0))
    profile = [(17, 0), (19, 1), (22.5, 5), (26.5, 16), (28.6, 34), (29, 50), (28.9, 52), (28.2, 53), (27.2, 53), (26.5, 51.5), (26, 40)]
    add("cup", place(lathe(profile, 96, end=False), at), glaze, sharp=50)
    add("coffee", place(lathe([(26.4, 42), (0, 42)], 64, start=False), at), material("coffee", (0.022, 0.009, 0.004), 0.08))
    d = Vector((math.cos(math.radians(-38)), math.sin(math.radians(-38)), 0))
    up = Vector((0, 0, 1))
    tube("cup-handle", [at + d * 27 + up * 43, at + d * 38 + up * 44, at + d * 45 + up * 34, at + d * 40 + up * 21, at + d * 24 + up * 15], 3.3, glaze)


def outline_block(points, z0, z1, bevel=0.2):
    """A block whose outline may have notches, with its top edge cut at a slant."""
    return loft([[(p.x, p.y, z) for p in inset(points, d)] for d, z in ((0, z0), (0, z1 - bevel), (bevel, z1))])


def cards():
    """Two SD cards of 24 x 32 x 2.1 mm: one shows its label, the other its contacts."""
    black, paper = material("sd", (0.016, 0.016, 0.018), 0.55), material("sd-switch", (0.72, 0.71, 0.66), 0.5)
    gold = material("sd-gold", (0.83, 0.56, 0.20), 0.28, 1.0)
    outline = [(-12, -16), (12, -16), (12, 5.6), (11.1, 5.6), (11.1, 7.4), (12, 7.4), (12, 12), (8, 16), (-12, 16), (-12, 10.8), (-11, 10.8),
               (-11, 4.8), (-12, 4.8)]

    def put(name, x, y, turn, back):
        m = Matrix.Translation((x, y, 0)) @ Matrix.Rotation(math.radians(turn), 4, "Z")

        def part(what, bm, mat, w=0, h=0, cy=0):
            bm.transform(m)
            back_to_card = m.inverted()
            uv = (lambda p: ((back_to_card @ p).x / w + 0.5, ((back_to_card @ p).y - cy) / h + 0.5)) if w else None
            add(f"sd-{name}-{what}", bm, mat, uv=uv, sharp=8)
        shape = [(-px, py) for px, py in reversed(outline)] if back else outline
        part("body", outline_block(shape, 0, 1.45), black)
        side = 1 if back else -1                         # the lock switch, pushed towards the contacts
        part("switch", slab(box(min(side * 10.6, side * 11.85), 7.6, max(side * 10.6, side * 11.85), 10.5), 0.3, 0.4, 1.35, 0.15), paper)
        if back:
            part("top", slab(box(-11.6, -15.6, 11.6, 9.6), 0.5, 1.4, 2.1, 0.2), black)
            part("print", slab(box(-9, -13, 9, 7), 0.3, 2.0, 2.115, 0.01), material("sd-back"), 18, 20, -3)
            ribs, pads = bmesh.new(), bmesh.new()

            def join(bm, piece):
                mesh = bpy.data.meshes.new("piece")
                piece.to_mesh(mesh)
                piece.free()
                bm.from_mesh(mesh)
                bpy.data.meshes.remove(mesh)
            for k in range(8):
                left = -7.55 + 2.38 * k
                join(pads, slab(box(left, 10.3, left + 1.75, 15.3), 0.15, 1.4, 1.52, 0.03))
                join(ribs, slab(box(left + 1.86, 9.4, left + 2.27, 15.7), 0.12, 1.4, 2.1, 0.1))
            join(pads, slab(box(-10.4, 8.0 + 2.3, -8.3, 12.6), 0.15, 1.4, 1.52, 0.03))
            join(ribs, slab(box(-8.2, 9.4, -7.75, 15.6), 0.12, 1.4, 2.1, 0.1))
            join(ribs, slab(box(-11.6, 9.4, -10.6, 12.2), 0.2, 1.4, 2.1, 0.1))
            part("contacts", pads, gold)
            part("ribs", ribs, black)
        else:
            part("top", slab([(-11.15, -15.4), (11.15, -15.4), (11.15, 12.2), (7.5, 15.85), (-11.15, 15.85)], 0.4, 1.4, 2.1, 0.2), black)
            part("label", slab([(-10.2, -13.2), (10.2, -13.2), (10.2, 11.7), (7.1, 14.8), (-10.2, 14.8)], 0.7, 2.0, 2.15, 0.03),
                 material("sd-label"), 20.4, 28, 0.8)
            for k in (0, 1):
                part(f"grip-{k}", slab(box(-7, -14.95 + 0.7 * k, 7, -14.65 + 0.7 * k), 0.1, 2.0, 2.28, 0.08), black)
    put("front", -200, -82, 17, False)
    put("back", -165, -104, -24, True)


def leads(root):
    """What leaves the unit's back: the line out and the power."""
    black = material("cable", (0.012, 0.012, 0.013), 0.55)
    m = root.matrix_basis
    for x, name in ((-38.1, "line-r"), (-51.9, "line-l")):
        p = m @ Vector((x, 128, -28.7))
        add("plug-" + name, place(lathe([(5.2, 0), (5.2, 18), (3.6, 26), (1.8, 34), (0, 34)], 32), p, tip=Matrix.Rotation(-math.pi / 2, 4, "X")), material("satin"))
        tube("lead-" + name, [p + Vector((0, 30, 0)), p + Vector((-3, 52, -9)), Vector((x - 16, 222, 5)), Vector((x - 36, 290, 2.4)), Vector((x - 90, 380, 2.4)), Vector((x - 190, 560, 2.4))], 1.8, black)
    p = m @ Vector((56.8, 128, -29.5))
    add("plug-dc", place(lathe([(4.8, 0), (4.8, 24), (2.4, 34), (0, 34)], 32), p, tip=Matrix.Rotation(-math.pi / 2, 4, "X")), material("satin"))
    tube("lead-dc", [p + Vector((0, 30, 0)), p + Vector((4, 52, -10)), Vector((74, 222, 5)), Vector((78, 290, 2.5)), Vector((62, 390, 2.5)), Vector((10, 570, 2.5))], 2.0, black)


def room():
    """The table, and behind it a dark wall with a string of small warm lights, always out of focus."""
    table = bmesh.new()
    bmesh.ops.create_grid(table, x_segments=1, y_segments=1, size=1)
    table.transform(Matrix.Diagonal((1100, 620, 1, 1)))
    add("table", table, material("table"), uv=lambda p: (p.x / 2200 + 0.5, p.y / 1240 + 0.5))
    edge = slab(box(-1100, -620, 1100, 620), 4, -40, -0.4, 2)
    add("table-edge", edge, material("table-edge", (0.05, 0.028, 0.016), 0.6))
    wall = bmesh.new()
    bmesh.ops.create_grid(wall, x_segments=1, y_segments=1, size=1)
    wall.transform(Matrix.Translation((0, 1150, 500)) @ Matrix.Rotation(math.pi / 2, 4, "X") @ Matrix.Diagonal((2600, 1300, 1, 1)))
    add("wall", wall, material("wall", (0.035, 0.05, 0.075), 0.95))
    lights = bmesh.new()
    for i in range(15):
        x = -1250 + i * 180
        z = 112 - 46 * math.sin(math.pi * ((i % 5) + 0.5) / 5) + 12 * math.sin(i * 2.3)
        part = bmesh.ops.create_icosphere(lights, subdivisions=2, radius=9)
        bmesh.ops.translate(lights, verts=part["verts"], vec=(x, 1120, z))
    add("string-lights", lights, material("string-light", (1.0, 0.62, 0.28), 0.5, glow=1.0))


def build(root):
    room()
    lamp()
    cube((-160, 18, 0), 24)
    cup()
    cards()
    leads(root)
