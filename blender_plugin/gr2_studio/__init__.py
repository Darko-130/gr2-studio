"""GR2 Studio: GR2-Dateien in Blender öffnen und speichern."""

import os

import bpy
from bpy.props import BoolProperty, CollectionProperty, EnumProperty, FloatProperty, StringProperty
from bpy_extras.io_utils import ExportHelper, ImportHelper

from . import actions, core, exporter, importer

bl_info = {
    "name": "GR2 Studio",
    "author": "GR2 Studio",
    "version": (1, 0, 0),
    "blender": (3, 6, 0),
    "location": "Datei > Importieren/Exportieren und Seitenleiste (N) > GR2",
    "description": "Netze, Skelette, Texturen und Animationen im GR2-Format laden und speichern",
    "category": "Import-Export",
}


def show(operator, report, warnings):
    operator.report({"INFO"}, report)
    for warning in warnings:
        operator.report({"WARNING"}, warning)


class GR2_OT_import(bpy.types.Operator, ImportHelper):
    """Netze, Skelette, Texturen und Animationen aus GR2-Dateien laden"""

    bl_idname = "import_scene.gr2_studio"
    bl_label = "GR2 importieren"
    bl_options = {"UNDO", "PRESET"}

    filename_ext = ".gr2"
    filter_glob: StringProperty(default="*.gr2", options={"HIDDEN"})
    files: CollectionProperty(type=bpy.types.OperatorFileListElement, options={"HIDDEN", "SKIP_SAVE"})
    directory: StringProperty(subtype="DIR_PATH", options={"HIDDEN", "SKIP_SAVE"})
    scale: FloatProperty(
        name="Größe", default=1.0, min=0.0001, max=10000.0, description="Zusätzlicher Vergrößerungsfaktor"
    )
    helpers: BoolProperty(
        name="Kameras und Hilfspunkte", default=True, description="Leere Einzelobjekte ebenfalls anlegen"
    )
    timeline: BoolProperty(
        name="Zeitleiste anpassen", default=True, description="Start und Ende auf die erste Animation setzen"
    )

    def execute(self, context):
        paths = [os.path.join(self.directory, f.name) for f in self.files if f.name] or [self.filepath]
        failed = 0
        # Modelle zuerst, damit reine Animationsdateien ihr Skelett finden.
        for path in sorted(paths, key=lambda p: -os.path.getsize(p) if os.path.exists(p) else 0):
            try:
                show(self, *importer.load(context, path, self.scale, self.helpers, self.timeline))
            except core.Gr2Error as error:
                failed += 1
                self.report({"ERROR"}, "%s: %s" % (os.path.basename(path), error))
        return {"CANCELLED"} if failed == len(paths) else {"FINISHED"}


class GR2_OT_export(bpy.types.Operator, ExportHelper):
    """Netze, Skelette, Texturen und Animationen als GR2-Datei speichern"""

    bl_idname = "export_scene.gr2_studio"
    bl_label = "GR2 exportieren"
    bl_options = {"PRESET"}

    filename_ext = ".gr2"
    filter_glob: StringProperty(default="*.gr2", options={"HIDDEN"})
    only_selected: BoolProperty(name="Nur Auswahl", default=False, description="Nur ausgewählte Objekte speichern")
    which: EnumProperty(
        name="Animationen",
        items=(
            ("ALL", "Alle Aktionen", "Jede Aktion, die Knochen des Skeletts bewegt"),
            ("ACTIVE", "Nur die aktive", "Nur die gerade zugewiesene Aktion"),
            ("NONE", "Keine", "Ohne Bewegung speichern"),
        ),
        default="ALL",
    )
    embed: BoolProperty(name="Texturen einbetten", default=True, description="Bilder in die GR2-Datei schreiben")

    def execute(self, context):
        try:
            show(self, *exporter.save(context, self.filepath, self.only_selected, self.which, self.embed))
        except core.Gr2Error as error:
            self.report({"ERROR"}, str(error))
            return {"CANCELLED"}
        return {"FINISHED"}


class GR2_OT_play(bpy.types.Operator):
    """Diese Aktion auf das Skelett legen und die Zeitleiste anpassen"""

    bl_idname = "object.gr2_studio_play"
    bl_label = "Animation wählen"
    bl_options = {"UNDO"}

    name: StringProperty()

    def execute(self, context):
        target, action = importer.chosen_armature(context), bpy.data.actions.get(self.name)
        if target is None or action is None:
            self.report({"ERROR"}, "Skelett oder Animation nicht gefunden.")
            return {"CANCELLED"}
        actions.assign(target, action)
        first, last = action.frame_range
        context.scene.frame_start = int(first)
        context.scene.frame_end = max(int(last), int(first) + 1)
        context.scene.frame_set(int(first))
        return {"FINISHED"}


class GR2_PT_panel(bpy.types.Panel):
    bl_label = "GR2 Studio"
    bl_idname = "GR2_PT_studio"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "GR2"

    def draw(self, context):
        layout = self.layout
        column = layout.column(align=True)
        column.scale_y = 1.3
        column.operator(GR2_OT_import.bl_idname, text="GR2 importieren", icon="IMPORT")
        column.operator(GR2_OT_export.bl_idname, text="GR2 exportieren", icon="EXPORT")
        target = importer.chosen_armature(context)
        if target is None:
            layout.label(text="Kein Skelett ausgewählt", icon="INFO")
            return
        layout.label(text=target.name, icon="ARMATURE_DATA")
        current = target.animation_data.action if target.animation_data else None
        found = [a for a in bpy.data.actions if "gr2_name" in a and actions.curves(a)]
        found = [a for a in found if a == current or actions.curves(a)[0].data_path.startswith("pose.bones")]
        if found:
            column = layout.column(align=True)
            for action in found[:40]:
                button = column.operator(
                    GR2_OT_play.bl_idname, text=action.name, icon="PLAY", depress=action == current
                )
                button.name = action.name


classes = [GR2_OT_import, GR2_OT_export, GR2_OT_play, GR2_PT_panel]

if hasattr(bpy.types, "FileHandler"):  # Ziehen und Ablegen gibt es ab Blender 4.1.

    class GR2_FH_drop(bpy.types.FileHandler):
        bl_idname = "GR2_FH_studio"
        bl_label = "GR2-Datei"
        bl_import_operator = GR2_OT_import.bl_idname
        bl_file_extensions = ".gr2"

        @classmethod
        def poll_drop(cls, context):
            return context.area and context.area.type == "VIEW_3D"

    classes.append(GR2_FH_drop)


def menu_import(self, _context):
    self.layout.operator(GR2_OT_import.bl_idname, text="GR2 Studio (.gr2)")


def menu_export(self, _context):
    self.layout.operator(GR2_OT_export.bl_idname, text="GR2 Studio (.gr2)")


def register():
    for c in classes:
        bpy.utils.register_class(c)
    bpy.types.TOPBAR_MT_file_import.append(menu_import)
    bpy.types.TOPBAR_MT_file_export.append(menu_export)


def unregister():
    bpy.types.TOPBAR_MT_file_import.remove(menu_import)
    bpy.types.TOPBAR_MT_file_export.remove(menu_export)
    for c in reversed(classes):
        bpy.utils.unregister_class(c)


if __name__ == "__main__":
    register()
