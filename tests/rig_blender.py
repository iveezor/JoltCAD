"""Verify the rendered armature poses against a freshly generated Rust fixture."""
from pathlib import Path
import json
import sys
import bpy

if not bpy.app.background or bpy.data.filepath:
    raise RuntimeError("run in a new blender --background --factory-startup process")
folder = Path(sys.argv[sys.argv.index("--") + 1]).resolve(strict=True)
samples = json.loads((folder / "bounds.json").read_text())
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(folder / "courier.glb"), merge_vertices=False)
scene = bpy.context.scene
armature, = [obj for obj in scene.objects if obj.type == "ARMATURE"]
assert len(armature.data.bones) == 17
# Before slotted actions, the glTF importer names actions CLIP_ARMATURE.
suffix = "_" + armature.name if bpy.app.version < (4, 4, 0) else ""
actions = {clip: bpy.data.actions[clip + suffix] for clip in ("idle", "walk", "wave")}
assert len(bpy.data.actions) == len(actions)
anim = armature.animation_data
anim.use_nla = False
maximum = 0.
count = 0
for sample in samples:
    action = actions[sample["clip"]]
    anim.action = action
    if hasattr(anim, "action_slot"):
        anim.action_slot = action.slots[0]
    fr = sample["time"] * scene.render.fps / scene.render.fps_base
    scene.frame_set(int(fr), subframe=fr - int(fr))
    graph = bpy.context.evaluated_depsgraph_get()
    for name, expected in sample["bounds"].items():
        obj = scene.objects[name]
        assert obj.find_armature() == armature
        posed = obj.evaluated_get(graph)
        vertices = [posed.matrix_world @ v.co for v in posed.data.vertices]
        actual = [[f(x[i] for x in vertices) for i in range(3)] for f in [min, max]]
        diff = max(abs(a-b) for row, target in zip(actual,expected) for a,b in zip(row,target))
        assert diff < 0.0001, (sample["clip"],sample["time"],name,diff)
        maximum = max(maximum, diff)
        count += 1
assert count == 630
print(f"Checked {count} object poses in Blender. Largest bound difference {maximum:.8f} m")
