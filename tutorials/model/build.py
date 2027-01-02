"""Builds the 3D scene of the tutorials: the unit on its desk.

usage: blender --background --factory-startup --python tutorials/model/build.py -- <panel.svg> <out.glb>
"""
import sys
from pathlib import Path

import bpy

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
import desk  # noqa: E402
import unit  # noqa: E402

svg, out = sys.argv[sys.argv.index("--") + 1:]
bpy.ops.object.select_all(action="SELECT")
bpy.ops.object.delete()
root = bpy.data.objects.new("unit", None)
bpy.context.collection.objects.link(root)
unit.build(Path(svg).read_text(), root)
bpy.context.view_layer.update()
desk.build(root)
bpy.context.view_layer.update()

# What sticks out of the ends, sockets and the mic's knob, is not in Roland's figures.
sockets = ("jack-", "nut-", "hole-", "knob-mic")
corners = [o.matrix_world @ v.co for o in root.children_recursive if not o.name.startswith(sockets) for v in o.data.vertices]
size = [max(c[i] for c in corners) - min(c[i] for c in corners) for i in range(3)]
low = min(c[2] for c in corners)
print("unit: %.1f x %.1f x %.1f mm, lowest point %.2f mm, %d objects" % (*size, low, len(root.children_recursive)))
want = (unit.WIDTH, unit.DEPTH, unit.HEIGHT)
if any(abs(a - b) > 3 for a, b in zip(size, want)) or abs(low) > 0.6:
    sys.exit("the unit should measure %.1f x %.1f x %.1f mm and stand on the table" % want)
bpy.ops.export_scene.gltf(filepath=out, export_apply=True, export_yup=True, export_tangents=False, export_animations=False)
print("triangles:", sum(len(p.vertices) - 2 for o in bpy.data.objects if o.type == "MESH" for p in o.data.polygons))
