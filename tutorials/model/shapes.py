"""Shapes the unit and the desk are made of. Lengths are in millimetres; X goes right, Y away from the viewer, Z up."""
import math

import bmesh
import bpy
from mathutils import Matrix, Vector


def material(name, colour=(0.8, 0.8, 0.8), rough=0.5, metal=0.0, coat=0.0, glow=0.0):
    """The material of this name, made the first time. The renderer replaces those of the unit by name (scene.js)."""
    m = bpy.data.materials.get(name)
    if m:
        return m
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    p = m.node_tree.nodes["Principled BSDF"].inputs
    p["Base Color"].default_value = (*colour, 1)
    p["Roughness"].default_value = rough
    p["Metallic"].default_value = metal
    p["Coat Weight"].default_value = coat
    p["Coat Roughness"].default_value = 0.22
    if glow:
        p["Emission Color"].default_value = (*colour, 1)
        p["Emission Strength"].default_value = glow
    return m


def add(name, bm, mat, at=(0, 0, 0), parent=None, uv=None, sharp=35, turn=None):
    """Puts the mesh in the scene with its origin at `at`; `uv` gives a vertex's texture position from its place in the parent."""
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if uv:
        layer = bm.loops.layers.uv.new("UVMap")
        for face in bm.faces:
            for loop in face.loops:
                loop[layer].uv = uv(loop.vert.co)
    bm.transform(Matrix.Translation(-Vector(at)))
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(sharp))
    mesh.materials.append(mat)
    o = bpy.data.objects.new(name, mesh)
    o.location = at
    if turn:
        o.rotation_euler = turn
    o.parent = parent
    bpy.context.collection.objects.link(o)
    return o


def loft(rings, start=True, end=True, bm=None):
    """Joins rings of points, each of the same count, into a skin; `start` and `end` close it."""
    bm = bm or bmesh.new()
    rows = [[bm.verts.new(p) for p in ring] for ring in rings]
    n = len(rows[0])
    for a, b in zip(rows, rows[1:]):
        for i in range(n):
            bm.faces.new((a[i], a[(i + 1) % n], b[(i + 1) % n], b[i]))
    if start:
        bm.faces.new(rows[0][::-1])
    if end:
        bm.faces.new(rows[-1])
    return bm


def inset(points, d):
    """A convex polygon, counterclockwise, with every edge moved in by `d`."""
    out = []
    n = len(points)
    for i in range(n):
        a, b, c = (Vector(points[(i + k) % n]) for k in (-1, 0, 1))
        u, v = (b - a).normalized(), (c - b).normalized()
        nu, nv = Vector((-u.y, u.x)), Vector((-v.y, v.x))
        out.append(b + (nu + nv) * (d / (1 + nu.dot(nv))))
    return out


def rounded(points, r, steps=6):
    """The outline of a convex polygon, counterclockwise, with its corners rounded."""
    out = []
    n = len(points)
    for i in range(n):
        a, b, c = (Vector(points[(i + k) % n]) for k in (-1, 0, 1))
        u, v = (a - b).normalized(), (c - b).normalized()
        half = u.angle(v) / 2
        t = r / math.tan(half)
        centre = b + (u + v).normalized() * (r / math.sin(half))
        p, q = b + u * t - centre, b + v * t - centre
        turn = p.angle_signed(q)
        for s in range(steps + 1):
            w = -turn * s / steps
            out.append(centre + Vector((p.x * math.cos(w) - p.y * math.sin(w), p.x * math.sin(w) + p.y * math.cos(w))))
    return out


def box(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def slab(points, r, z0, z1, bevel):
    """A block with rounded corners and a rounded top edge."""
    layers = [(0, z0), (0, z1 - bevel)]
    layers += [(bevel * (1 - math.cos(a)), z1 - bevel * (1 - math.sin(a))) for a in (math.pi / 8 * k for k in (1, 2, 3, 4))]
    rings = [[(p.x, p.y, z) for p in rounded(inset(points, d), max(r - d, 0.2))] for d, z in layers]
    return loft(rings)


def lathe(profile, steps=48, at=(0, 0, 0), start=True, end=True):
    """Turns a profile of (radius, height) around a vertical axis through `at`."""
    x, y, z = at
    rings = [[(x + max(r, 1e-3) * math.cos(2 * math.pi * k / steps), y + max(r, 1e-3) * math.sin(2 * math.pi * k / steps), z + h)
              for k in range(steps)] for r, h in profile]
    return loft(rings, start, end)


def tube(name, points, r, mat, parent=None, smooth=True):
    """A cable through the points."""
    curve = bpy.data.curves.new(name, "CURVE")
    curve.dimensions = "3D"
    curve.bevel_depth = r
    curve.bevel_resolution = 4
    curve.resolution_u = 16
    curve.use_fill_caps = True
    s = curve.splines.new("BEZIER")
    s.bezier_points.add(len(points) - 1)
    for b, p in zip(s.bezier_points, points):
        b.co = p
        b.handle_left_type = b.handle_right_type = "AUTO" if smooth else "VECTOR"
    o = bpy.data.objects.new(name, curve)
    bpy.context.collection.objects.link(o)
    mesh = bpy.data.meshes.new_from_object(o.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    bpy.data.objects.remove(o)
    mesh.materials.clear()
    mesh.materials.append(mat)
    for p in mesh.polygons:
        p.use_smooth = True
    o = bpy.data.objects.new(name, mesh)
    o.parent = parent
    bpy.context.collection.objects.link(o)
    return o
