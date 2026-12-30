"""MouseFeat v1 additive poses. Run this file from Blender's Text Editor."""

import json
import math
from pathlib import Path

import bpy
from bpy.props import IntProperty, StringProperty
from bpy_extras.io_utils import ExportHelper, ImportHelper
from mathutils import Vector

bl_info = {
    "name": "MouseFeat · 墨团关节动画",
    "blender": (5, 1, 0),
    "version": (1, 2, 0),
    "location": "3D View > Sidebar > MouseFeat",
    "category": "Import-Export",
}

LIMITS = {"head": 30, "spine": 20, "front": 40, "back": 40, "sway": 60}
TITLES = {"head": "抬头", "spine": "仰身", "front": "前腿", "back": "后腿", "sway": "摆尾"}
SCALES = {"body": "躯干", "legs": "腿长", "tail": "尾长"}
# Append cat-only actions so all original markers and panel indices stay put.
# Missing actions stay procedural, including in the legacy 15-track demo.
CLIPS = ("idle", "walk", "run", "click", "drag", "roll", "dizzy", "sleep",
         "chase", "boost", "portal", "look", "stretch", "groom", "play",
         "arch", "ball", "lick", "focus")
STEP = 6  # Blender frames per authored pose. The desktop supplies the clock.
MAX_BYTES = 32768
SOURCE = "mousefeat_v1_source"


def _unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"重复字段 {key}")
        result[key] = value
    return result


def _check(key, value, low, high):
    if type(value) not in (int, float) or not low <= value <= high:
        raise ValueError(f"{key} 应为 {low} 到 {high} 之间的数值")


def decode(raw):
    """Reject unknown data before creating a scene. Assets cannot name paths."""
    if len(raw) > MAX_BYTES:
        raise ValueError("文件不能超过 32 KiB")
    data = json.loads(raw.decode("utf-8-sig"), object_pairs_hook=_unique)
    if (type(data) is not dict or set(data) - {"version", "clips", *SCALES}
            or type(data.get("version")) is not int or data["version"] != 1):
        raise ValueError("需要 MouseFeat v1 关节文件")
    for key in SCALES:
        _check(key, data.get(key, 1), .75, 1.25)
    clips = data.get("clips", {})
    if type(clips) is not dict or set(clips) - set(CLIPS):
        raise ValueError("未知动作名称")
    for name, keys in clips.items():
        if type(keys) is not list or not 1 <= len(keys) <= 16:
            raise ValueError(f"{name} 每个动作应有 1–16 个关键帧")
        for key in keys:
            if type(key) is not dict or set(key) - LIMITS.keys():
                raise ValueError(f"{name} 含未知关节")
            for joint, angle in key.items():
                _check(joint, angle, -LIMITS[joint], LIMITS[joint])
    return data


def segments(data):
    """Stable sampling grid even when the author moves the timeline markers."""
    start = 1
    for name in CLIPS:
        keys = data.get("clips", {}).get(name)
        if keys:
            yield name, start, keys
            start += STEP * (len(keys) + 2)


def _silhouette(scene, arm, x, h, tail):
    """Side-view guide only. Vertex groups mirror the five additive channels."""
    verts, faces, weights, swatches = [], [], {}, []

    def polygon(bone, outline, layer=0, color=0):
        indices = list(range(len(verts), len(verts) + len(outline)))
        verts.extend((u, v, layer * .01) for u, v in outline)
        faces.append(indices)
        weights.setdefault(bone, []).extend(indices)
        swatches.append(color)

    def oval(bone, cx, cy, rx, ry, layer, color=0):
        polygon(bone, [(cx + rx * math.cos(i * math.tau / 36),
                        cy + ry * math.sin(i * math.tau / 36)) for i in range(36)], layer, color)

    oval("spine", x / 2, 0, x / 2 + .62, .72, 1)
    for joint, base in (("back", 0), ("front", x)):
        oval(joint, base, -.48 * h, .25, .59 * h, 2)
        oval(joint, base + .1, -h, .34, .18, 3)
    for i in range(13):
        t = i / 12
        oval("sway", -tail * t, 1.12 * t * t, .19, .19, -i)
    oval("head", x + .57, .46, .88, .83, 4)
    for u in (x + .05, x + .91):
        polygon("head", [(u - .27, .87), (u + .29, .94), (u - .07, 1.61)], 3)
        oval("head", u + .22, .53, .13, .2, 5, 1)
        oval("head", u + .26, .53, .06, .16, 6)
    mesh = bpy.data.meshes.new("Ink · Guide")
    mesh.from_pydata(verts, [], faces)
    mesh.update()
    guide = bpy.data.objects.new("墨团 · 姿态示意", mesh)
    scene.collection.objects.link(guide)
    for label, rgba in (("Ink", (.025, .028, .06, 1)), ("Lime", (.55, .8, .09, 1))):
        material = bpy.data.materials.new(label)
        material.diffuse_color = rgba
        mesh.materials.append(material)
    for face, slot in zip(mesh.polygons, swatches):
        face.material_index = slot
    for bone, indices in weights.items():
        guide.vertex_groups.new(name=bone).add(indices, 1, "REPLACE")
    guide.modifiers.new("墨团", "ARMATURE").object = arm
    guide.hide_select = True


def import_rig(context, filepath):
    with open(filepath, "rb") as source:
        data = decode(source.read(MAX_BYTES + 1))
    if context.mode != "OBJECT" or not context.window:
        raise ValueError("请在物体模式导入")
    scene = bpy.data.scenes.new("MouseFeat · 墨团")
    context.window.scene = scene
    bones = bpy.data.armatures.new("Ink · Rig")
    arm = bpy.data.objects.new("墨团 · 关节", bones)
    scene.collection.objects.link(arm)
    context.view_layer.objects.active = arm
    arm.select_set(True)
    arm.show_in_front = True
    bones.show_names = True
    arm[SOURCE] = json.dumps(data, separators=(",", ":"))
    for prop in SCALES:
        arm[prop] = float(data.get(prop, 1))
        arm.id_properties_ui(prop).update(min=.75, max=1.25, precision=3)

    x, h, tail = 2.25 * arm["body"], 1.6 * arm["legs"], 1.86 * arm["tail"]
    bpy.ops.object.mode_set(mode="EDIT")
    try:
        for joint, start, end in (
            ("spine", (0, 0), (x, 0)),
            ("front", (x, 0), (x, -h)),
            ("back", (0, 0), (0, -h)),
            ("sway", (0, 0), (-tail, 1.12)),
            ("head", (x, 0), (x + 1.24, .4)),
        ):
            bone = bones.edit_bones.new(joint)
            bone.head, bone.tail = (*start, 0), (*end, 0)
            bone.align_roll(Vector((0, 0, 1)))
            if joint in ("head", "front"):
                bone.parent = bones.edit_bones["spine"]
    finally:
        bpy.ops.object.mode_set(mode="OBJECT")
    _silhouette(scene, arm, x, h, tail)
    for bone in arm.pose.bones:
        bone.rotation_mode = "XYZ"
        bone.lock_location = bone.lock_scale = (True, True, True)
        bone.lock_rotation = (True, True, False)
    scene.frame_end = STEP
    for name, start, keys in segments(data):
        scene.timeline_markers.new(name, frame=start)
        # A repeated first pose closes each preview cycle. It is never exported.
        for i, key in enumerate(keys + [keys[0]]):
            pos = start + i * STEP
            for bone in arm.pose.bones:
                bone.rotation_euler.z = math.radians(key.get(bone.name, 0))
                bone.keyframe_insert("rotation_euler", index=2, frame=pos)
        scene.frame_end = start + len(keys) * STEP - 1
    scene.frame_set(1)
    return arm


def _source(arm):
    if not arm or arm.type != "ARMATURE" or SOURCE not in arm:
        raise ValueError("请先选中从 MouseFeat 导入的骨架")
    return decode(arm[SOURCE].encode("utf-8"))


def export_rig(scene, arm, filepath):
    data = _source(arm)
    for prop in SCALES:
        if prop in data or arm[prop] != 1:
            data[prop] = arm[prop]
    current, subframe = scene.frame_current, scene.frame_subframe
    try:
        for name, start, keys in segments(data):
            for index, key in enumerate(keys):
                scene.frame_set(start + index * STEP)
                for joint in LIMITS:
                    bone = arm.pose.bones.get(joint)
                    if not bone or bone.rotation_mode != "XYZ":
                        raise ValueError(f"缺少 XYZ 骨骼 {joint}")
                    angle = math.degrees(bone.rotation_euler.z)
                    # Preserve sparse fields and source precision after the f32 round trip.
                    if abs(angle - key.get(joint, 0)) > 1e-5 or not math.isfinite(angle):
                        key[joint] = round(angle, 5)
    finally:
        scene.frame_set(current, subframe=subframe)
    raw = json.dumps(data, allow_nan=False, separators=(",", ":")).encode()
    decode(raw)
    Path(filepath).write_bytes(raw)


class MF_OT_Import(bpy.types.Operator, ImportHelper):
    bl_idname = "mousefeat.load_rig"
    bl_label = "导入墨团关节动画"
    filename_ext = ".rig.json"
    filter_glob: StringProperty(default="*.rig.json", options={"HIDDEN"})

    def execute(self, context):
        try:
            import_rig(context, self.filepath)
        except (OSError, RuntimeError, ValueError, RecursionError) as error:
            self.report({"ERROR"}, str(error))
            return {"CANCELLED"}
        return {"FINISHED"}


class MF_OT_Export(bpy.types.Operator, ExportHelper):
    bl_idname = "mousefeat.save_rig"
    bl_label = "导出墨团关节动画"
    filename_ext = ".rig.json"
    filter_glob: StringProperty(default="*.rig.json", options={"HIDDEN"})

    def execute(self, context):
        try:
            export_rig(context.scene, context.object, self.filepath)
        except (OSError, RuntimeError, KeyError, ValueError, RecursionError) as error:
            self.report({"ERROR"}, str(error))
            return {"CANCELLED"}
        return {"FINISHED"}


class MF_OT_Focus(bpy.types.Operator):
    bl_idname = "mousefeat.focus"
    bl_label = "定位动作"
    slot: IntProperty(min=0, max=len(CLIPS) - 1)

    def execute(self, context):
        scene = context.scene
        for name, start, keys in segments(_source(context.object)):
            if CLIPS[self.slot] == name:
                scene.use_preview_range = True
                scene.frame_preview_start = start
                scene.frame_preview_end = start + STEP * len(keys) - 1
                scene.frame_set(start)
                return {"FINISHED"}
        return {"CANCELLED"}


class MF_PT_Rig(bpy.types.Panel):
    bl_label = "墨团 · 关节动画"
    bl_idname = "MF_PT_rig"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "MouseFeat"

    def draw(self, context):
        layout = self.layout
        layout.operator(MF_OT_Import.bl_idname)
        arm = context.object
        if not arm or arm.type != "ARMATURE" or SOURCE not in arm:
            layout.label(text="物体模式导入，按小键盘 7 俯视")
            return
        data = _source(arm)
        layout.label(text="点动作限定播放区间 · 每 6 帧一格")
        grid = layout.grid_flow(columns=3, align=True)
        for name, _, _ in segments(data):
            grid.operator(MF_OT_Focus.bl_idname, text=name).slot = CLIPS.index(name)
        layout.label(text="改动后在该项上按 I 打关键帧")
        for name, title in TITLES.items():
            bone = arm.pose.bones.get(name)
            if bone:
                layout.prop(bone, "rotation_euler", index=2, text=title)
        layout.label(text="比例在导出后生效")
        for prop, title in SCALES.items():
            layout.prop(arm, f'["{prop}"]', text=title)
        layout.operator(MF_OT_Export.bl_idname)


def _menu_in(self, context):
    self.layout.operator(MF_OT_Import.bl_idname, text="MouseFeat (.rig.json)")


def _menu_out(self, context):
    self.layout.operator(MF_OT_Export.bl_idname, text="MouseFeat (.rig.json)")


_CLASSES = (MF_OT_Import, MF_OT_Export, MF_OT_Focus, MF_PT_Rig)


def register():
    for cls in _CLASSES:
        bpy.utils.register_class(cls)
    bpy.types.TOPBAR_MT_file_import.append(_menu_in)
    bpy.types.TOPBAR_MT_file_export.append(_menu_out)


def unregister():
    bpy.types.TOPBAR_MT_file_import.remove(_menu_in)
    bpy.types.TOPBAR_MT_file_export.remove(_menu_out)
    for cls in reversed(_CLASSES):
        bpy.utils.unregister_class(cls)


if __name__ == "__main__":
    register()
