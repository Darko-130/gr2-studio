"""Prüft das Plugin ohne Fenster:

blender -b --factory-startup -P test_plugin.py -- <Modell> <Animationsdatei oder -> <Nummer> <haltung-Programm> <Arbeitsordner>

Vergleicht jeden verformten Punkt mit dem Rust-Kern und macht danach die
Rundreise Export -> neue Szene -> Import.
"""

import os
import subprocess
import sys
import time

import bpy
import numpy as np
from mathutils.kdtree import KDTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gr2_studio as plugin

model, anim, number, tool, work = sys.argv[sys.argv.index("--") + 1 :]
tag = os.path.splitext(os.path.basename(model))[0] + "_" + number
bpy.ops.wm.read_factory_settings(use_empty=True)
plugin.register()
number = int(number)


def say(*words):
    print("PRUEFUNG", tag, *words)


def meshes():
    return [o for c in bpy.data.collections for o in c.objects if o.type == "MESH"]


def rigs():
    return [o for o in bpy.data.objects if o.type == "ARMATURE"]


def points():
    graph = bpy.context.evaluated_depsgraph_get()
    out = []
    for o in meshes():
        shown = o.evaluated_get(graph)
        mesh = shown.to_mesh()
        v = np.empty(len(mesh.vertices) * 3, dtype=np.float32)
        mesh.vertices.foreach_get("co", v)
        w = np.array(o.matrix_world)
        out.append(v.reshape(-1, 3) @ w[:3, :3].T + w[:3, 3])
        shown.to_mesh_clear()
    return np.concatenate(out)


def at(frame):
    bpy.context.scene.frame_set(1 + frame)
    return points()


bpy.context.scene.render.fps = 30
start = time.time()
assert bpy.ops.import_scene.gr2_studio(filepath=model) == {"FINISHED"}
if anim != "-":
    assert bpy.ops.import_scene.gr2_studio(filepath=anim) == {"FINISHED"}
actions = [a for a in bpy.data.actions if not a.name.endswith("Formen")]
say("Import %.1f s," % (time.time() - start), len(meshes()), "Netze", len(rigs()), "Skelette", len(actions), "Aktionen")
say("Bilder", [(i.name, i.size[:]) for i in bpy.data.images][:3])

frames, original = [0], None
if rigs() and number >= 0 and actions:
    if len(rigs()) == 1:
        # Die Aktionen einer Datei stehen in Blender alphabetisch.
        source = plugin.core.call({"action": "load", "path": anim if anim != "-" else model, "fps": 30,
                                   **({"target": plugin.importer.describe_armature(rigs()[0])} if anim != "-" else {})}).info
        listed = source["loose_animations"] or [a for m in source["models"] for a in m["animations"]]
        original = listed[number]["name"]
        plugin.actions.assign(rigs()[0], next(a for a in actions if a["gr2_name"] == original))
        total = listed[number]["frames"] - 1
    else:
        total = int(actions[0]["gr2_frames"]) - 1
    frames = sorted({0, total // 3, total // 2, max(total - 1, 0)})

mine = np.stack([at(f) for f in frames])
binary = os.path.join(work, tag + ".bin")
subprocess.run([tool, model, anim if anim != "-" else model, binary, str(number)] + [str(f / 30) for f in frames], check=True)
truth = np.fromfile(binary, dtype=np.float32).reshape(len(frames), -1, 3)
assert mine.shape == truth.shape, (mine.shape, truth.shape)
size = float((truth[0].max(0) - truth[0].min(0)).max())
say("Import gegen Rust-Kern:", mine.shape[1], "Punkte, Groesse %.3f m, groesster Fehler %.6f m" % (size, np.abs(mine - truth).max()))

path = os.path.join(work, tag + "_neu.gr2")
start = time.time()
which = "ALL" if len(actions) < 6 else "ACTIVE"
assert bpy.ops.export_scene.gr2_studio(filepath=path, which=which) == {"FINISHED"}
say("Export %.1f s, %.2f MB" % (time.time() - start, os.path.getsize(path) / 1e6))
moved = float(np.abs(at(frames[-1]) - mine[-1]).max())
say("Szene nach dem Export verschoben um %.7f m" % moved)
assert moved < 1e-5 * max(1, size / 10), "Der Export hat die Szene veraendert"

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.context.scene.render.fps = 30
assert bpy.ops.import_scene.gr2_studio(filepath=path) == {"FINISHED"}
if original and len(rigs()) == 1:
    plugin.actions.assign(rigs()[0], next(a for a in bpy.data.actions if a["gr2_name"] == original))
worst = 0
for index, f in enumerate(frames):
    # Der Export ordnet Punkte neu: jeweils den naechsten alten Punkt suchen.
    new, tree = at(f), KDTree(mine.shape[1])
    for i, p in enumerate(mine[index]):
        tree.insert(p, i)
    tree.balance()
    worst = max(worst, max(tree.find(p)[2] for p in new[:: max(1, len(new) // 3000)]))
say("Rundreise:", len(meshes()), "Netze", len(rigs()), "Skelette", len(bpy.data.actions), "Aktionen", len(bpy.data.images),
    "Bilder, groesster Fehler %.6f m" % worst)
