"""Aktionen anlegen und lesen – gleich für alte und neue Blender-Versionen.

Bis 4.x hängen die Kurven direkt an der Aktion, ab 5.0 in Ebene, Streifen und
Kanalbündel mit einem Slot je Datentyp.
"""

import numpy as np

LINEAR = 1  # Nummer der Interpolationsart „Linear“


class Channels:
    def __init__(self, action, id_type, slot_name):
        self.slot = None
        if hasattr(action, "fcurves"):
            self.curves = action.fcurves
        else:
            self.slot = action.slots.new(id_type=id_type, name=slot_name)
            strip = action.layers.new("Ebene").strips.new(type="KEYFRAME")
            self.curves = strip.channelbag(self.slot, ensure=True).fcurves

    def add(self, path, index, start, values):
        curve = self.curves.new(path, index=index)
        count = len(values)
        points = np.empty(count * 2, dtype=np.float32)
        points[0::2] = np.arange(start, start + count, dtype=np.float32)
        points[1::2] = values
        curve.keyframe_points.add(count)
        curve.keyframe_points.foreach_set("co", points)
        curve.keyframe_points.foreach_set("interpolation", np.full(count, LINEAR, dtype=np.int32))
        curve.update()


def curves(action):
    """Alle Kurven einer Aktion."""
    if hasattr(action, "fcurves"):
        return list(action.fcurves)
    found = []
    for layer in action.layers:
        for strip in layer.strips:
            for bag in strip.channelbags:
                found.extend(bag.fcurves)
    return found


def assign(owner, action):
    """Weist eine Aktion zu und wählt bei neueren Versionen den passenden Slot."""
    data = owner.animation_data or owner.animation_data_create()
    data.action = action
    if action is not None and hasattr(data, "action_slot") and data.action_slot is None:
        usable = getattr(data, "action_suitable_slots", None) or action.slots
        if len(usable):
            data.action_slot = usable[0]


def moves_bones(action, names):
    for curve in curves(action):
        path = curve.data_path
        if path.startswith('pose.bones["') and path[12:].split('"]')[0] in names:
            return True
    return False
