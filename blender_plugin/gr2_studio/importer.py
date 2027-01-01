"""Baut aus der Antwort des Rust-Kerns Blender-Objekte."""

import os

import bpy
import numpy as np
from mathutils import Matrix

from . import actions, core

START = 1
IMAGE_TYPES = (".png", ".tga", ".dds", ".jpg", ".jpeg", ".bmp", ".tif", ".tiff")
CHANNELS = (("loc", "location", 3), ("rot", "rotation_quaternion", 4), ("scale", "scale", 3))
NEUTRAL = {"loc": (0, 0, 0), "rot": (1, 0, 0, 0), "scale": (1, 1, 1)}


def matrix(values):
    return Matrix([values[i::4] for i in range(4)])


def flat(m):
    return [m[row][column] for column in range(4) for row in range(4)]


def scene_fps(scene):
    return scene.render.fps / scene.render.fps_base


# ---- Material --------------------------------------------------------------------


def find_image(folder, name):
    """Sucht ein nicht eingebettetes Bild neben der GR2-Datei."""
    stem = os.path.splitext(name)[0].lower()
    if not stem:
        return None
    try:
        entries = sorted(os.listdir(folder))
    except OSError:
        return None
    for entry in entries:
        base, ending = os.path.splitext(entry)
        if base.lower() == stem and ending.lower() in IMAGE_TYPES:
            try:
                return bpy.data.images.load(os.path.join(folder, entry), check_existing=True)
            except RuntimeError:
                return None
    return None


def load_image(path):
    try:
        return bpy.data.images.load(path, check_existing=True)
    except RuntimeError:
        return None


def make_images(answer):
    images = []
    for texture in answer.info["textures"]:
        image = None
        if texture["pixels"]:
            image = bpy.data.images.new(texture["name"] or "Textur", texture["width"], texture["height"], alpha=True)
            image.pixels.foreach_set(answer.array(texture["pixels"]))
            image.update()
            image.pack()
            # Alpha ist oft ein Glanzwert und darf die Farben nicht abdunkeln.
            image.alpha_mode = "CHANNEL_PACKED"
        images.append(image)
    return images


def make_materials(answer, images, folder, needed):
    materials = []
    for index, info in enumerate(answer.info["materials"]):
        if index not in needed:
            materials.append(None)
            continue
        material = bpy.data.materials.new(info["name"] or "Material")
        material.use_nodes = True
        tree = material.node_tree
        shader = next((n for n in tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
        image = images[info["texture"]] if info["texture"] is not None else None
        if image is None and info["file"]:
            image = load_image(info["file"])
        if image is None and info["image"]:
            image = find_image(folder, info["image"])
        if shader:
            shader.inputs["Roughness"].default_value = 0.6
            if image:
                image.alpha_mode = "CHANNEL_PACKED"
                node = tree.nodes.new("ShaderNodeTexImage")
                node.image = image
                node.location = (shader.location.x - 320, shader.location.y)
                tree.links.new(node.outputs["Color"], shader.inputs["Base Color"])
        materials.append(material)
    return materials


# ---- Netze -----------------------------------------------------------------------


def make_mesh(answer, info, materials):
    """Legt das Netz an; liefert zusätzlich die Zahl verworfener Dreiecke."""
    points = answer.array(info["positions"]).reshape(-1, 3)
    normals = answer.array(info["normals"]).reshape(-1, 3)
    triangles = answer.array(info["triangles"]).reshape(-1, 3).astype(np.int32)
    if len(normals) == len(points) and len(triangles):
        # Außenseiten an den gespeicherten Normalen ausrichten.
        a, b, c = (points[triangles[:, i]] for i in range(3))
        facing = np.einsum("ij,ij->i", np.cross(b - a, c - a), normals[triangles[:, 0]])
        if np.count_nonzero(facing < 0) > np.count_nonzero(facing > 0):
            triangles = triangles[:, [0, 2, 1]]

    count = len(triangles)
    mesh = bpy.data.meshes.new(info["name"] or "Netz")
    mesh.vertices.add(len(points))
    mesh.vertices.foreach_set("co", points.ravel())
    mesh.loops.add(count * 3)
    mesh.loops.foreach_set("vertex_index", triangles.ravel())
    mesh.polygons.add(count)
    mesh.polygons.foreach_set("loop_start", np.arange(0, count * 3, 3, dtype=np.int32))
    try:
        mesh.polygons.foreach_set("loop_total", np.full(count, 3, dtype=np.int32))
    except AttributeError:
        pass  # Seit 4.1 ergibt sich die Eckenzahl aus den Startwerten.

    slots = []
    for m in info["materials"]:
        slots.append(materials[m] if m is not None else None)
        mesh.materials.append(slots[-1])
    if slots:
        chosen = np.minimum(answer.array(info["triangle_material"]), len(slots) - 1).astype(np.int32)
        mesh.polygons.foreach_set("material_index", chosen)
    mesh.polygons.foreach_set("use_smooth", np.ones(count, dtype=bool))
    corners = triangles.ravel()
    for i, uv in enumerate(info["uvs"]):
        layer = mesh.uv_layers.new(name="UVMap" if i == 0 else "UVMap.%03d" % i)
        if layer:
            layer.data.foreach_set("uv", answer.array(uv).reshape(-1, 2)[corners].ravel())
    colors = answer.array(info["colors"])
    if len(colors) == len(points) * 4 and len(colors):
        layer = mesh.color_attributes.new("Farbe", "FLOAT_COLOR", "POINT")
        layer.data.foreach_set("color", colors)

    mesh.update(calc_edges=True)
    mesh.validate(clean_customdata=False)
    if len(normals) == len(points) and len(points):
        if hasattr(mesh, "use_auto_smooth"):
            mesh.use_auto_smooth = True
        mesh.normals_split_custom_set_from_vertices(normals.tolist())
    return mesh, count - len(mesh.polygons)


def add_shapes(answer, info, target):
    if not info["morphs"]:
        return
    target.shape_key_add(name="Basis", from_mix=False)
    for morph in info["morphs"]:
        key = target.shape_key_add(name=morph["name"] or "Form", from_mix=False)
        key.data.foreach_set("co", answer.array(morph["positions"]))
        key.value = 0.0


def add_weights(answer, info, target, bone_names):
    """Gewichte als Vertexgruppen; Punkte mit gleichem Gewicht gehen gemeinsam."""
    lower = {name.lower(): real for name, real in bone_names.items()}
    names = [bone_names.get(n) or lower.get(n.lower()) or n for n in info["bones"]]
    if info["rigid"]:
        if names:
            group = target.vertex_groups.new(name=names[0])
            group.add(range(len(target.data.vertices)), 1.0, "REPLACE")
        return
    weights = answer.array(info["weights"]).reshape(-1, 4)
    joints = answer.array(info["joints"]).reshape(-1, 4)
    for index, name in enumerate(names):
        group = target.vertex_groups.get(name) or target.vertex_groups.new(name=name)
        rows, columns = np.nonzero((joints == index) & (weights > 0))
        values = weights[rows, columns]
        for value in np.unique(values):
            group.add(rows[values == value].tolist(), float(value), "ADD")


# ---- Skelett und Bewegung ----------------------------------------------------------


def bone_lengths(bones, rest):
    heads = np.array([m.translation[:] for m in rest])
    children = [[] for _ in bones]
    for i, bone in enumerate(bones):
        if bone["parent"] is not None:
            children[bone["parent"]].append(i)
    size = float(np.linalg.norm(heads.max(axis=0) - heads.min(axis=0))) if len(heads) > 1 else 1.0
    size = max(size, 1e-3)
    lengths = []
    for i, bone in enumerate(bones):
        gaps = [float(np.linalg.norm(heads[c] - heads[i])) for c in children[i]]
        gaps = [g for g in gaps if g > size * 1e-3]
        if gaps:
            length = min(gaps)
        elif bone["parent"] is not None and bone["parent"] < i:
            length = lengths[bone["parent"]] * 0.6
        else:
            length = size * 0.05
        lengths.append(min(max(length, size * 0.005), size * 0.25))
    return lengths


def make_armature(context, collection, model, taken):
    """Legt das Skelett an; liefert Objekt und Zuordnung Originalname → Blendername."""
    bones = model["bones"]
    rest = [matrix(b["rest"]) for b in bones]
    title = model["name"] or "Skelett"
    if title in taken:
        title += " Skelett"  # Sonst bekäme das gleichnamige Netz eine Nummer.
    data = bpy.data.armatures.new(title)
    target = bpy.data.objects.new(title, data)
    target["gr2_name"] = model["name"]
    collection.objects.link(target)
    data.display_type = "STICK"
    target.show_in_front = True

    context.view_layer.objects.active = target
    bpy.ops.object.mode_set(mode="EDIT")
    made = []
    for bone, pose, length in zip(bones, rest, bone_lengths(bones, rest)):
        edit = data.edit_bones.new(bone["name"] or "Knochen")
        edit.head = (0, 0, 0)
        edit.tail = (0, length, 0)
        edit.matrix = pose
        made.append(edit)
    for bone, edit in zip(bones, made):
        if bone["parent"] is not None:
            edit.parent = made[bone["parent"]]
    names = {}
    for bone, edit in zip(bones, made):
        names.setdefault(bone["name"], edit.name)
    bpy.ops.object.mode_set(mode="OBJECT")

    for bone in target.pose.bones:
        bone.rotation_mode = "QUATERNION"
    target["gr2_placement"] = model["placement"]
    return target, names


def bone_path(name):
    return 'pose.bones["%s"].' % bpy.utils.escape_identifier(name)


def make_actions(answer, animations, target, names):
    """Eine Aktion je Animation. Jede setzt alle Kanäle, die irgendeine der
    Animationen bewegt, damit beim Umschalten keine alte Haltung stehen bleibt."""
    used = {(b["name"], kind) for a in animations for b in a["bones"] for kind in NEUTRAL if b[kind]}
    made = []
    for animation in animations:
        original = animation["name"] or "Animation"
        action = bpy.data.actions.new(os.path.splitext(os.path.basename(original.replace("\\", "/")))[0])
        action["gr2_name"] = original
        action.use_fake_user = True
        channels = actions.Channels(action, "OBJECT", target.name)
        own = {b["name"]: b for b in animation["bones"]}
        for name, kind in sorted(used):
            if name not in names:
                continue
            path, size = next((p, n) for k, p, n in CHANNELS if k == kind)
            values = own.get(name, {}).get(kind)
            if values:
                rows = answer.array(values).reshape(size, -1)
            else:
                rows = np.array(NEUTRAL[kind], dtype=np.float32).reshape(size, 1)
            for index in range(size):
                channels.add(bone_path(names[name]) + path, index, START, rows[index])
        action["gr2_frames"] = animation["frames"]
        made.append(action)
    return made


def chosen_armature(context):
    """Skelett, auf das eine reine Animationsdatei angewendet wird."""
    active = context.view_layer.objects.active
    candidates = [active] if active else []
    candidates += list(context.selected_objects)
    candidates += [o.find_armature() for o in candidates if o.type == "MESH"]
    everything = [o for o in context.scene.objects if o.type == "ARMATURE"]
    if len(everything) == 1:
        candidates += everything
    return next((o for o in candidates if o and o.type == "ARMATURE"), None)


def describe_armature(target):
    bones = list(target.data.bones)
    order = {b.name: i for i, b in enumerate(bones)}
    return {
        "bones": [
            {
                "name": b.name,
                "parent": order[b.parent.name] if b.parent else -1,
                "rest": flat(b.matrix_local),
            }
            for b in bones
        ],
        "placement": list(target.get("gr2_placement", flat(Matrix.Identity(4)))),
    }


# ---- Hauptablauf -------------------------------------------------------------------


def load(context, path, scale=1.0, helpers=True, timeline=True):
    """Importiert eine Datei und liefert (Kurzbericht, Warnungen)."""
    scene = context.scene
    if context.view_layer.objects.active and context.view_layer.objects.active.mode != "OBJECT":
        bpy.ops.object.mode_set(mode="OBJECT")
    target = chosen_armature(context)
    request = {"action": "load", "path": path, "fps": scene_fps(scene), "scale": scale}
    if target:
        request["target"] = describe_armature(target)
    answer = core.call(request)
    info = answer.info
    warnings = list(info["warnings"])

    folder = os.path.dirname(path)
    title = os.path.splitext(os.path.basename(path))[0]
    collection = None
    if info["models"]:
        collection = bpy.data.collections.new(title)
        (context.collection or scene.collection).children.link(collection)

    needed = {m for mesh in info["meshes"] for m in mesh["materials"] if m is not None}
    images = make_images(answer)
    materials = make_materials(answer, images, folder, needed)

    objects, armatures, all_actions, lost = [], [], [], 0
    mesh_objects = {}
    for model in info["models"]:
        rig, names = None, {}
        bones = model["bones"]
        # Ein einzelner unbewegter Knochen ist nur die Lage des Netzes selbst.
        if len(bones) > 1 or any(a["bones"] for a in model["animations"]):
            rig, names = make_armature(
                context, collection, model, {info["meshes"][i]["name"] for i in model["meshes"]}
            )
            armatures.append(rig)
            objects.append(rig)
        elif bones and not model["meshes"]:
            if helpers:
                empty = bpy.data.objects.new(model["name"] or "Hilfsobjekt", None)
                empty.empty_display_size = 0.25 * scale
                empty.matrix_world = matrix(bones[0]["rest"])
                collection.objects.link(empty)
                objects.append(empty)
            continue
        for index in model["meshes"]:
            part = info["meshes"][index]
            mesh, dropped = make_mesh(answer, part, materials)
            lost += dropped
            target_object = bpy.data.objects.new(part["name"] or "Netz", mesh)
            collection.objects.link(target_object)
            if rig:
                add_weights(answer, part, target_object, names)
                target_object.parent = rig
                target_object.modifiers.new("Skelett", "ARMATURE").object = rig
            add_shapes(answer, part, target_object)
            mesh_objects.setdefault(index, []).append(target_object)
            objects.append(target_object)
        if rig and model["animations"]:
            made = make_actions(answer, model["animations"], rig, names)
            actions.assign(rig, made[0])
            all_actions += made

    if info["loose_animations"] and target:
        names = {b.name: b.name for b in target.data.bones}
        for bone in target.pose.bones:
            bone.rotation_mode = "QUATERNION"
        made = make_actions(answer, info["loose_animations"], target, names)
        actions.assign(target, made[0])
        all_actions += made

    for animation in info["morph_animations"]:
        for target_object in mesh_objects.get(animation["mesh"], []):
            keys = target_object.data.shape_keys
            title_ = os.path.splitext(os.path.basename(animation["name"].replace("\\", "/")))[0]
            action = bpy.data.actions.new((title_ or "Animation") + " Formen")
            action["gr2_name"] = animation["name"]
            action["gr2_frames"] = animation["frames"]
            action.use_fake_user = True
            channels = actions.Channels(action, "KEY", keys.name)
            for key in animation["keys"]:
                block = keys.key_blocks.get(key["name"])
                if block is None:
                    continue
                values = answer.array(key["values"])
                block.slider_min = max(-10.0, min(0.0, float(values.min())))
                block.slider_max = min(10.0, max(1.0, float(values.max())))
                path_ = 'key_blocks["%s"].value' % bpy.utils.escape_identifier(block.name)
                channels.add(path_, 0, START, values)
            if keys.animation_data is None or keys.animation_data.action is None:
                actions.assign(keys, action)
            all_actions.append(action)

    if all_actions and timeline:
        scene.frame_start = START
        scene.frame_end = max(START + 1, START + int(all_actions[0]["gr2_frames"]) - 1)
        scene.frame_set(START)
    if lost:
        warnings.append("%d doppelte oder leere Dreiecke wurden ausgelassen." % lost)
    if not objects and not all_actions:
        warnings.append("Die Datei enthält nichts, was Blender anzeigen kann.")

    if objects:
        for other in context.selected_objects:
            other.select_set(False)
        for made_object in objects:
            made_object.select_set(True)
        context.view_layer.objects.active = (armatures or objects)[0]
    parts = (
        (sum(len(v) for v in mesh_objects.values()), "Netz", "Netze"),
        (len(armatures), "Skelett", "Skelette"),
        (len(all_actions), "Animation", "Animationen"),
    )
    report = title + ": " + ", ".join("%d %s" % (n, one if n == 1 else many) for n, one, many in parts)
    return report, warnings
