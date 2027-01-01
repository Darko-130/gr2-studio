"""Prüft eine für Blender gespeicherte GLB-Datei ohne Fenster:

blender -b --factory-startup -P test_glb.py -- <GLB> <Modell.gr2> <Animationsdatei.gr2> <Nummer> <haltung-Programm> <Arbeitsordner>

Vergleicht die verformten Punkte mit dem Rust-Kern.
"""

import json
import os
import subprocess
import sys

import bpy
import numpy as np
from mathutils.kdtree import KDTree

glb, model, anim, number, tool, work = sys.argv[sys.argv.index("--") + 1 :]
tag = os.path.splitext(os.path.basename(glb))[0]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.context.scene.render.fps = 30
assert bpy.ops.import_scene.gltf(filepath=glb) == {"FINISHED"}
number = int(number)


def say(*words):
    print("PRUEFUNG", tag, *words)


rigs = [o for o in bpy.data.objects if o.type == "ARMATURE"]
# Blender legt beim Import eine Kugel als Anzeigeform für Knochen an.
helpers = {b.custom_shape for o in rigs for b in o.pose.bones if b.custom_shape}
shown = [o for o in bpy.context.scene.objects if o.type == "MESH" and o not in helpers]
pictures = {
    n.image.name
    for m in bpy.data.materials
    if m.use_nodes
    for n in m.node_tree.nodes
    if n.type == "TEX_IMAGE" and n.image
}
say(len(shown), "Netze", len(rigs), "Skelette", len(bpy.data.actions), "Aktionen", len(pictures), "Bilder")
say("Aktionen", [a.name for a in bpy.data.actions][:6], "Bilder", [(i.name, i.size[:]) for i in bpy.data.images][:4])

moving = [o for o in bpy.data.objects if o.animation_data]
moving += [k for k in bpy.data.shape_keys if k.animation_data]
length = 0
if number >= 0:
    with open(glb, "rb") as f:
        f.seek(12)
        size = int.from_bytes(f.read(4), "little")
        f.seek(20)
        clip = json.loads(f.read(size))["animations"][number]["name"]
    for o in moving:
        found = [s.action for t in o.animation_data.nla_tracks if t.name == clip for s in t.strips]
        for t in o.animation_data.nla_tracks:
            t.mute = True
        o.animation_data.action = found[0] if found else None
        if found:
            length = max(length, int(found[0].frame_range[1]))
    say("geprueft:", clip, length, "Bilder lang")
frames = sorted({0, length // 3, length // 2, max(length - 1, 0)})


def points():
    graph = bpy.context.evaluated_depsgraph_get()
    out = []
    for o in shown:
        e = o.evaluated_get(graph)
        m = e.to_mesh()
        v = np.empty(len(m.vertices) * 3, dtype=np.float32)
        m.vertices.foreach_get("co", v)
        w = np.array(o.matrix_world)
        out.append(v.reshape(-1, 3) @ w[:3, :3].T + w[:3, 3])
        e.to_mesh_clear()
    return np.concatenate(out)


def farthest(targets, samples):
    tree = KDTree(len(targets))
    for i, p in enumerate(targets):
        tree.insert(p, i)
    tree.balance()
    return max(tree.find(p)[2] for p in samples[:: max(1, len(samples) // 3000)])


binary = os.path.join(work, tag + "_glb.bin")
subprocess.run([tool, model, anim, binary, str(number)] + [str(f / 30) for f in frames], check=True)
truth = np.fromfile(binary, dtype=np.float32).reshape(len(frames), -1, 3)
worst = back = 0
for f, goal in zip(frames, truth):
    bpy.context.scene.frame_set(f)
    mine = points()
    worst, back = max(worst, farthest(goal, mine)), max(back, farthest(mine, goal))
size = float((truth[0].max(0) - truth[0].min(0)).max())
say("Groesse %.3f m, groesster Fehler %.6f m (umgekehrt %.6f m)" % (size, worst, back))
