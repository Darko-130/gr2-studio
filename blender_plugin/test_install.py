"""Installiert das ZIP wie ein Nutzer und prüft Import sowie Export einer
in Blender gebauten Szene. Nur mit eigenem Profil starten:

BLENDER_USER_SCRIPTS=<Wegwerf-Ordner> blender -b --factory-startup -P test_install.py -- <plugin.zip> <figur.gr2> <Arbeitsordner>
"""

import math
import os
import sys

import bpy
import numpy as np
from mathutils import Euler, Matrix, Vector

package, figure, work = sys.argv[sys.argv.index("--") + 1 :]
assert os.environ.get("BLENDER_USER_SCRIPTS"), "Bitte ein eigenes Profil angeben"
bpy.ops.preferences.addon_install(filepath=package, overwrite=True)
bpy.ops.preferences.addon_enable(module="gr2_studio")
print("PRUEFUNG installiert:", sys.modules["gr2_studio"].__file__)


def fresh():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if not hasattr(bpy.types, "IMPORT_SCENE_OT_gr2_studio"):
        bpy.ops.preferences.addon_enable(module="gr2_studio")
    bpy.context.scene.render.fps = 30


def shape(o):
    e = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
    m = e.to_mesh()
    points = np.array([e.matrix_world @ v.co for v in m.vertices])
    e.to_mesh_clear()
    return points


fresh()
assert bpy.ops.import_scene.gr2_studio(filepath=figure) == {"FINISHED"}
rig = next(o for o in bpy.data.objects if o.type == "ARMATURE")
print("PRUEFUNG Figur:", len(rig.data.bones), "Knochen,", [a.name for a in bpy.data.actions], [i.name for i in bpy.data.images])
assert bpy.ops.object.gr2_studio_play(name="Hüpfen") == {"FINISHED"}
heights = []
for f in range(1, 32):
    bpy.context.scene.frame_set(f)
    heights.append((rig.matrix_world @ rig.pose.bones["Becken"].matrix).translation.z)
print("PRUEFUNG Hüpfen: Becken %.3f bis %.3f m" % (min(heights), max(heights)))
assert max(heights) - min(heights) > 0.4

# Eigene Szene: gebogener Quader mit zwei Knochen, zwei Materialien, Bild,
# Form, gespiegeltes und skaliertes Zweitobjekt, bewegter Würfel.
fresh()
scene = bpy.context.scene
bpy.ops.mesh.primitive_cylinder_add(vertices=12, radius=0.2, depth=2, location=(0, 0, 1))
tube = bpy.context.object
tube.name = "Rohr"
bpy.ops.object.mode_set(mode="EDIT")
bpy.ops.mesh.select_all(action="SELECT")
bpy.ops.mesh.subdivide(number_cuts=6)
bpy.ops.object.mode_set(mode="OBJECT")
image = bpy.data.images.new("Muster", 8, 4, alpha=True)
image.pixels = [v for i in range(32) for v in (i / 31, 1 - i / 31, 0.5, 1.0)]
for i, name in enumerate(("Rot", "Bild")):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    if i:
        node = m.node_tree.nodes.new("ShaderNodeTexImage")
        node.image = image
        m.node_tree.links.new(node.outputs[0], m.node_tree.nodes["Principled BSDF"].inputs["Base Color"])
    tube.data.materials.append(m)
for p in tube.data.polygons:
    p.material_index = 1 if p.center.z > 0 else 0
bpy.ops.object.armature_add(location=(0, 0, 0))
arm = bpy.context.object
bpy.ops.object.mode_set(mode="EDIT")
first = arm.data.edit_bones[0]
first.name, first.tail = "Unten", (0, 0, 1)
second = arm.data.edit_bones.new("Oben")
second.head, second.tail, second.roll, second.parent = (0, 0, 1), (0.1, 0, 2), 0.4, first
bpy.ops.object.mode_set(mode="OBJECT")
for name in ("Unten", "Oben"):
    group = tube.vertex_groups.new(name=name)
    for v in tube.data.vertices:
        t = min(max(v.co.z * 2 + 0.5, 0), 1)
        group.add([v.index], t if name == "Oben" else 1 - t, "REPLACE")
tube.parent = arm
tube.modifiers.new("A", "ARMATURE").object = arm
bpy.context.view_layer.objects.active = arm
bone = arm.pose.bones["Oben"]
bone.rotation_mode = "XYZ"
for f, angle, size in ((1, 0, 1), (10, 1.2, 1.5), (25, -0.8, 0.7)):
    bone.rotation_euler, bone.scale = Euler((angle, 0, angle / 2)), (1, size, 1)
    bone.keyframe_insert("rotation_euler", frame=f)
    bone.keyframe_insert("scale", frame=f)
arm.animation_data.action.name = "Biegen"
bpy.ops.mesh.primitive_monkey_add(location=(2, 0, 1))
head = bpy.context.object
head.name, head.scale = "Spiegel", (-0.5, 0.8, 0.5)
head.shape_key_add(name="Basis")
key = head.shape_key_add(name="Dick")
for d in key.data:
    d.co = d.co * 1.3
bpy.ops.mesh.primitive_cube_add(size=0.4, location=(-2, 0, 0))
cube = bpy.context.object
cube.name = "Kiste"
for f, x in ((1, -2), (20, -1)):
    cube.location.x, cube.rotation_euler.z = x, x * 1.5
    cube.keyframe_insert("location", frame=f)
    cube.keyframe_insert("rotation_euler", frame=f)
cube.animation_data.action.name = "Schieben"

frames = (1, 7, 10, 18, 25)
before = {}
for f in frames:
    scene.frame_set(f)
    before[f] = {o.name: shape(o) for o in (tube, head, cube)}
materials = [tube.data.materials[p.material_index].name for p in tube.data.polygons for _ in range(p.loop_total - 2)]
counts = {n: materials.count(n) for n in set(materials)}
path = os.path.join(work, "eigene.gr2")
assert bpy.ops.export_scene.gr2_studio(filepath=path) == {"FINISHED"}

fresh()
scene = bpy.context.scene
assert bpy.ops.import_scene.gr2_studio(filepath=path) == {"FINISHED"}
objects = {o.name: o for o in bpy.data.objects if o.type == "MESH"}
print("PRUEFUNG eigene Szene:", sorted(objects), sorted(a.name for a in bpy.data.actions), list(objects["Spiegel"].data.shape_keys.key_blocks.keys()))
for f in frames:
    scene.frame_set(f)
    for name, old in before[f].items():
        new = shape(objects[name])
        if name == "Kiste" and f > 20:
            continue  # Die Bewegung endet bei Bild 20.
        gap = np.linalg.norm(new[:, None] - old[None], axis=2)
        worst = max(gap.min(axis=1).max(), gap.min(axis=0).max())
        assert worst < 2e-3, (name, f, worst)
        if f in (10, 18):
            print("PRUEFUNG", name, "Bild", f, "größte Abweichung %.6f m" % worst)
new_tube = objects["Rohr"]
again = [new_tube.data.materials[p.material_index].name for p in new_tube.data.polygons]
assert {n: again.count(n) for n in set(again)} == counts, "Materialzuordnung"
loaded = bpy.data.images[0]
assert loaded.size[:] == (8, 4)
assert np.abs(np.array(loaded.pixels[:]) - np.array([v for i in range(32) for v in (i / 31, 1 - i / 31, 0.5, 1.0)])).max() < 0.004
for o in objects.values():
    # Außenseiten müssen auch beim gespiegelten Objekt außen bleiben.
    m = o.data
    center = sum((v.co for v in m.vertices), Vector()) / len(m.vertices)
    out = sum(1 for p in m.polygons if p.normal.dot(p.center - center) > 0) / len(m.polygons)
    assert out > 0.6, (o.name, out)
bad = os.path.join(work, "kaputt.gr2")
with open(bad, "wb") as f:
    f.write(open(path, "rb").read()[:3000])
try:
    bpy.ops.import_scene.gr2_studio(filepath=bad)
    raise SystemExit("kaputte Datei wurde angenommen")
except RuntimeError as error:
    print("PRUEFUNG kaputte Datei:", str(error).strip())
print("PRUEFUNG alles bestanden")
