"""Sammelt Netze, Skelette und Bewegungen aus Blender und übergibt sie dem Rust-Kern."""

import bpy
import numpy as np

from . import actions, core
from .importer import flat, scene_fps


def array(items, name, width, dtype=np.float32):
    values = np.empty(len(items) * width, dtype=dtype)
    items.foreach_get(name, values)
    return values


def base_image(material):
    """Bild, das (auch über Zwischenknoten) an der Grundfarbe hängt."""
    if material is None or not material.use_nodes or material.node_tree is None:
        return None
    shader = next((n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
    if shader is None:
        return None
    waiting, seen = [link.from_node for link in shader.inputs["Base Color"].links], set()
    while waiting:
        node = waiting.pop(0)
        if node.name in seen:
            continue
        seen.add(node.name)
        if node.type == "TEX_IMAGE" and node.image:
            return node.image
        waiting += [link.from_node for socket in node.inputs for link in socket.links]
    return None


class Collector:
    def __init__(self, context, embed):
        self.context = context
        self.blob = core.Blob()
        self.embed = embed
        self.images, self.materials = [], []
        self.image_index, self.material_index = {}, {}
        self.warnings = []

    def image(self, image):
        if image.name in self.image_index:
            return self.image_index[image.name]
        width, height = image.size
        index = None
        if width and height and self.embed:
            pixels = np.empty(width * height * image.channels, dtype=np.float32)
            image.pixels.foreach_get(pixels)
            pixels = pixels.reshape(-1, image.channels)
            full = np.ones((width * height, 4), dtype=np.float32)
            if image.channels >= 3:
                full[:, : image.channels] = pixels
            else:
                full[:, :3] = pixels[:, :1]
            data = (np.clip(full, 0, 1) * 255 + 0.5).astype(np.uint8)
            index = len(self.images)
            self.images.append(
                {"name": image.name, "width": width, "height": height, "pixels": self.blob.bytes(data)}
            )
        elif self.embed:
            self.warnings.append("Bild „%s“ ist nicht geladen und fehlt im Export." % image.name)
        self.image_index[image.name] = index
        return index

    def material(self, material):
        if material is None:
            return None
        if material.name not in self.material_index:
            image = base_image(material)
            self.material_index[material.name] = len(self.materials)
            self.materials.append({"name": material.name, "image": self.image(image) if image else None})
        return self.material_index[material.name]

    def mesh(self, source, bone_names, rigid_bone):
        """Beschreibt ein Netz in Szenenkoordinaten und Ruhehaltung."""
        keys = source.data.shape_keys
        if keys and len(keys.key_blocks) > 1:
            # Mit Formen zählt das Grundnetz, Modifikatoren würden es verändern.
            holder, mesh = None, source.data
        else:
            holder = source.evaluated_get(self.context.evaluated_depsgraph_get())
            mesh = holder.to_mesh()
        try:
            return self._mesh(source, mesh, keys, bone_names, rigid_bone)
        finally:
            if holder:
                holder.to_mesh_clear()

    def _mesh(self, source, mesh, keys, bone_names, rigid_bone):
        if hasattr(mesh, "calc_normals_split"):
            mesh.calc_normals_split()
        mesh.calc_loop_triangles()
        triangles = mesh.loop_triangles
        if not len(triangles):
            return None
        world = np.array(source.matrix_world, dtype=np.float64)
        turn = world[:3, :3]

        def place(points):
            return points.reshape(-1, 3) @ turn.T + world[:3, 3]

        loops = array(triangles, "loops", 3, np.int32).reshape(-1, 3)
        if np.linalg.det(turn) < 0:
            loops = loops[:, [0, 2, 1]]
        loops = loops.ravel()
        loop_vertex = array(mesh.loops, "vertex_index", 1, np.int32)
        if hasattr(mesh, "corner_normals"):
            normals = array(mesh.corner_normals, "vector", 3)
        else:
            normals = array(mesh.loops, "normal", 3)
        normals = normals.reshape(-1, 3)[loops] @ np.linalg.pinv(turn)
        normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-12)

        points = array(mesh.vertices, "co", 3)
        morphs = []
        if keys and len(keys.key_blocks) > 1:
            points = array(keys.reference_key.data, "co", 3)
            for block in keys.key_blocks:
                if block != keys.reference_key:
                    goal = place(array(block.data, "co", 3))
                    morphs.append({"name": block.name, "values": self.blob.add(goal)})

        colors = None
        layer = mesh.color_attributes.active_color if len(mesh.color_attributes) else None
        if layer and layer.domain in ("POINT", "CORNER"):
            values = array(layer.data, "color", 4).reshape(-1, 4)
            colors = self.blob.add(values[loop_vertex[loops] if layer.domain == "POINT" else loops])

        # Nur Gruppen übernehmen, zu denen es einen Knochen gibt.
        groups, points_of, groups_of, weights = [], [], [], []
        if bone_names:
            slot = {}
            for group in source.vertex_groups:
                if group.name in bone_names:
                    slot[group.index] = group.name
            order = {}
            for vertex in mesh.vertices:
                for entry in vertex.groups:
                    if entry.weight > 0 and entry.group in slot:
                        points_of.append(vertex.index)
                        groups_of.append(order.setdefault(entry.group, len(order)))
                        weights.append(entry.weight)
            groups = [slot[g] for g in order]
            free = len(mesh.vertices) - len(set(points_of))
            if groups and free:
                self.warnings.append("„%s“: %d Punkte ohne Knochengewicht." % (source.name, free))

        return {
            "name": source.name,
            "positions": self.blob.add(place(points)),
            "corner_vertex": self.blob.ints(loop_vertex[loops]),
            "normals": self.blob.add(normals),
            "uvs": [self.blob.add(array(u.data, "uv", 2).reshape(-1, 2)[loops]) for u in mesh.uv_layers],
            "colors": colors,
            "triangle_material": self.blob.ints(array(triangles, "material_index", 1, np.int32)),
            "materials": [self.material(s.material) for s in source.material_slots] or [None],
            "groups": groups,
            "rigid_bone": rigid_bone,
            "weight_vertex": self.blob.ints(points_of),
            "weight_group": self.blob.ints(groups_of),
            "weight_value": self.blob.add(weights),
            "morphs": morphs,
        }


def original_name(item):
    """Name aus der eingelesenen Datei, sonst der Name in Blender."""
    return item.get("gr2_name") or item.name


def key_action(target):
    keys = target.data.shape_keys
    data = keys.animation_data if keys else None
    return data.action if data else None


def sample(collector, scene, name, frames, poses, meshes):
    """Spielt die Zeitleiste ab und hält je Bild alle Knochen und Formen fest."""
    animated = [m for m in meshes if key_action(m)]
    blocks = [b for m in animated for b in m.data.shape_keys.key_blocks if b != m.data.shape_keys.reference_key]
    rows, values = [], [[] for _ in blocks]
    for number in frames:
        scene.frame_set(number)
        rows.append(poses())
        for list_, block in zip(values, blocks):
            list_.append(block.value)
    return {
        "name": name,
        "frames": len(rows),
        "poses": collector.blob.add(np.array(rows)),
        "morphs": [{"name": b.name, "values": collector.blob.add(v)} for b, v in zip(blocks, values)],
    }


def frames_of(action):
    first, last = action.frame_range
    return range(int(np.floor(first)), max(int(np.ceil(last)), int(np.floor(first)) + 1) + 1)


def armature_model(collector, scene, rig, skinned, rigid, which):
    bones = list(rig.data.bones)
    order = {b.name: i for i, b in enumerate(bones)}
    names = set(order)
    place = {b.name: i for i, b in enumerate(rig.pose.bones)}
    rows_of = np.array([place[b.name] for b in bones])
    rest = [rig.matrix_world @ b.matrix_local for b in bones]
    model = {
        "name": original_name(rig),
        "bones": [
            {"name": b.name, "parent": order[b.parent.name] if b.parent else -1, "rest": flat(m)}
            for b, m in zip(bones, rest)
        ],
        "meshes": [],
        "animations": [],
    }
    for source in skinned:
        model["meshes"].append(collector.mesh(source, names, bones[0].name))
    for source in rigid:
        bone = source.parent_bone if source.parent_bone in names else bones[0].name
        model["meshes"].append(collector.mesh(source, None, bone))
    model["meshes"] = [m for m in model["meshes"] if m]

    def poses():
        # Blender liefert die Matrizen spaltenweise, also transponiert.
        values = array(rig.pose.bones, "matrix", 16).reshape(-1, 4, 4)
        world = np.array(rig.matrix_world.transposed(), dtype=np.float32)
        return (values @ world)[rows_of].ravel()

    def run():
        meshes = skinned + rigid
        data = rig.animation_data
        active = data.action if data else None
        if which == "NONE":
            return
        if which == "ACTIVE":
            wanted = [active] if active else []
        else:
            wanted = [a for a in bpy.data.actions if actions.moves_bones(a, names)]
            if active in wanted:
                wanted.remove(active)
                wanted.insert(0, active)
        rig.data.pose_position = "POSE"
        for action in wanted:
            actions.assign(rig, action)
            for bone in rig.pose.bones:
                bone.matrix_basis.identity()
            name = original_name(action)
            model["animations"].append(sample(collector, scene, name, frames_of(action), poses, meshes))
        if not wanted:
            shape = next((key_action(m) for m in meshes if key_action(m)), None)
            if shape:
                model["animations"].append(
                    sample(collector, scene, original_name(shape), frames_of(shape), poses, meshes)
                )

    return model, run


def single_model(collector, scene, source, which):
    """Ein Netz ohne Skelett wird ein Modell mit genau einem Knochen."""
    model = {
        "name": source.name,
        "bones": [{"name": source.name, "parent": -1, "rest": flat(source.matrix_world)}],
        "meshes": [collector.mesh(source, None, source.name)],
        "animations": [],
    }
    model["meshes"] = [m for m in model["meshes"] if m]

    def run():
        own = source.animation_data.action if source.animation_data else None
        action = own or key_action(source)
        if action and which != "NONE":
            pose = lambda: flat(source.matrix_world)
            model["animations"].append(
                sample(collector, scene, original_name(action), frames_of(action), pose, [source])
            )

    return model, run


def save(context, path, only_selected=False, which="ALL", embed=True):
    """Exportiert die Szene und liefert (Kurzbericht, Warnungen)."""
    scene = context.scene
    if context.view_layer.objects.active and context.view_layer.objects.active.mode != "OBJECT":
        bpy.ops.object.mode_set(mode="OBJECT")
    pool = context.selected_objects if only_selected else context.visible_objects
    meshes = [o for o in pool if o.type == "MESH"]
    rigs = [o for o in pool if o.type == "ARMATURE"]
    skinned, rigid, single = {}, {}, []
    for source in meshes:
        rig = source.find_armature()
        parent = source.parent if source.parent and source.parent.type == "ARMATURE" else None
        owner = rig or parent
        if owner is None:
            single.append(source)
            continue
        if owner not in rigs:
            rigs.append(owner)
        bound = rig and source.parent_type != "BONE" and any(g.name in rig.data.bones for g in source.vertex_groups)
        (skinned if bound else rigid).setdefault(owner, []).append(source)
    rigs = [r for r in rigs if len(r.data.bones)]
    if not rigs and not single:
        raise core.Gr2Error("Es gibt nichts zu exportieren: keine Netze und kein Skelett gefunden.")

    # Zustand merken, damit nach dem Export alles wieder so ist wie vorher.
    before = {
        "frame": scene.frame_current,
        "rigs": [
            (
                r,
                r.data.pose_position,
                r.animation_data.action if r.animation_data else None,
                getattr(r.animation_data, "action_slot", None) if r.animation_data else None,
                r.animation_data.use_nla if r.animation_data else None,
                [b.matrix_basis.copy() for b in r.pose.bones],
            )
            for r in rigs
        ],
    }
    modifiers = [(m, m.show_viewport) for source in meshes for m in source.modifiers]
    collector = Collector(context, embed)
    models, runs = [], []
    try:
        for rig in rigs:
            rig.data.pose_position = "REST"
            if rig.animation_data:
                rig.animation_data.use_nla = False
        context.view_layer.update()
        for rig in rigs:
            model, run = armature_model(collector, scene, rig, skinned.get(rig, []), rigid.get(rig, []), which)
            models.append(model)
            runs.append(run)
        for source in single:
            model, run = single_model(collector, scene, source, which)
            if model["meshes"]:
                models.append(model)
                runs.append(run)
        # Beim Abspielen zählen nur Knochen und Formwerte: Verformungen
        # solange abschalten, das macht lange Animationen viel schneller.
        for modifier, shown in modifiers:
            if shown:
                modifier.show_viewport = False
        for run in runs:
            run()
    finally:
        for modifier, shown in modifiers:
            if shown:
                modifier.show_viewport = True
        for rig, position, action, slot, nla, poses in before["rigs"]:
            rig.data.pose_position = position
            if rig.animation_data:
                actions.assign(rig, action)
                if slot is not None:
                    rig.animation_data.action_slot = slot
                if nla is not None:
                    rig.animation_data.use_nla = nla
            for bone, pose in zip(rig.pose.bones, poses):
                bone.matrix_basis = pose
        scene.frame_set(before["frame"])

    request = {
        "action": "save",
        "path": path,
        "fps": scene_fps(scene),
        "source": bpy.path.basename(bpy.data.filepath) or "Unbenannt.blend",
        "images": collector.images,
        "materials": collector.materials,
        "models": models,
    }
    info = core.call(request, collector.blob).info
    report = "Gespeichert: %d Netze mit %d Dreiecken, %d Animationen, %.1f MB" % (
        info["meshes"],
        info["triangles"],
        info["animations"],
        info["bytes"] / 1e6,
    )
    return report, collector.warnings
