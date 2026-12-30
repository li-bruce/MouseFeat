"""Run from a Python environment containing bpy 5.1, outside any working scene."""
import json
import math
from pathlib import Path
import sys
import tempfile

import bpy

ROOT = Path(__file__).resolve().parents[1]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "templates" / "blender"))
import mousefeat_rig as mf


def check(work):
    ctx = bpy.context
    original = ctx.scene
    existing = set(original.objects)
    full = ROOT / "examples" / "ink-cat.rig.json"
    expected = json.loads(full.read_text(encoding="utf-8-sig"))
    arm = mf.import_rig(ctx, full)
    assert ctx.scene != original and set(original.objects) == existing
    assert len(ctx.scene.timeline_markers) == 15 and len(arm.pose.bones) == 5
    assert ctx.object == arm
    out = work / "check.rig.json"
    mf.export_rig(ctx.scene, arm, out)
    assert json.loads(out.read_text()) == expected
    assert bpy.ops.mousefeat.focus(slot=mf.CLIPS.index("stretch")) == {"FINISHED"}
    frame = ctx.scene.frame_preview_start + 2 * mf.STEP
    ctx.scene.frame_set(frame)
    bone = arm.pose.bones["head"]
    arm["body"] = 1.21
    bone.rotation_euler.z = math.radians(18.5)
    bone.keyframe_insert("rotation_euler", index=2)
    ctx.scene.frame_set(3, subframe=.25)
    mf.export_rig(ctx.scene, arm, out)
    assert ctx.scene.frame_current == 3 and ctx.scene.frame_subframe == .25
    expected["body"] = 1.21
    expected["clips"]["stretch"][2]["head"] = 18.5
    assert json.loads(out.read_text()) == expected
    ctx.scene.frame_set(frame)
    bone.rotation_euler.z = math.radians(35)
    bone.keyframe_insert("rotation_euler", index=2)
    try:
        mf.export_rig(ctx.scene, arm, out)
    except ValueError as error:
        assert "head" in str(error)
    else:
        raise AssertionError("exported an invalid angle")
    assert json.loads(out.read_text()) == expected
    partial = work / "partial.rig.json"
    for profile in ({"version": 1}, {"version": 1, "clips": {"look": [{}, {"head": 2.3}]}}):
        partial.write_text(json.dumps(profile))
        arm = mf.import_rig(ctx, partial)
        mf.export_rig(ctx.scene, arm, out)
        assert json.loads(out.read_text()) == profile
    # The optional cat tracks follow the original sequence. They must not
    # displace any old marker or silently add tracks to a legacy rig.
    demo = json.loads(full.read_text(encoding="utf-8-sig"))
    starts = [(name, start) for name, start, _ in mf.segments(demo)]
    extra = ("arch", "ball", "lick", "focus")
    for name in extra:
        demo["clips"][name] = [{}, {"sway": -8}, {"sway": 8}]
    partial.write_text(json.dumps(demo))
    arm = mf.import_rig(ctx, partial)
    assert len(ctx.scene.timeline_markers) == 19
    assert [(name, start) for name, start, _ in mf.segments(demo)][:15] == starts
    for i, name in enumerate(extra):
        assert bpy.ops.mousefeat.focus(slot=mf.CLIPS.index(name)) == {"FINISHED"}
        assert ctx.scene.frame_current == ctx.scene.timeline_markers[name].frame
        ctx.scene.frame_set(ctx.scene.frame_current + mf.STEP)
        bone = arm.pose.bones["sway"]
        assert math.isclose(math.degrees(bone.rotation_euler.z), -8, abs_tol=1e-5)
        bone.rotation_euler.z = math.radians(12 + i)
        bone.keyframe_insert("rotation_euler", index=2)
        demo["clips"][name][1]["sway"] = 12 + i
    mf.export_rig(ctx.scene, arm, out)
    assert json.loads(out.read_text()) == demo
    count = len(bpy.data.scenes)
    for invalid in ('{"version":true}', '{"version":1,"version":1}', '{"version":1,"tail":2}',
                    '{"version":1,"clips":{"boost":[{"front":41}]}}', '{"version":1,"clips":{"run":[]}}',
                    '{"version":1,"clips":{"magic":[{}]}}', '{"version":1,"body":NaN}',
                    '{"version":1,"clips":{"lick":[{"sway":61}]}}',
                    '{"version":1,"clips":{"run":[' + ','.join(['{}'] * 17) + ']}}', ' ' * 32769):
        partial.write_text(invalid)
        try:
            mf.import_rig(ctx, partial)
        except ValueError:
            pass
        else:
            raise AssertionError("invalid rig accepted")
    assert len(bpy.data.scenes) == count
    print("PASS Blender", bpy.app.version_string, "15 + 4 clips, 5 bones, unchanged and edited round trips, sparse files and limits")


if __name__ == "__main__":
    mf.register()
    try:
        with tempfile.TemporaryDirectory() as directory:
            check(Path(directory))
    finally:
        mf.unregister()
