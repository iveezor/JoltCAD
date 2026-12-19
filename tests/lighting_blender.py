"""Import the Rust test fixtures into a disposable background Blender session.

    blender --background --factory-startup --python-exit-code 1 \
        --python tests/lighting_blender.py -- "$JOLTCAD_LIGHTING_FIXTURE"

No project is saved. Pass the fixture directory after -- or via the environment.
"""

import os
import sys
from pathlib import Path

import bpy


if not bpy.app.background:
    raise RuntimeError("Playback tests require a fresh background Blender process")
args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
directory = Path(args[0] if args else os.environ["JOLTCAD_LIGHTING_FIXTURE"]).resolve(strict=True)


def load(name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = 48
    result = bpy.ops.import_scene.gltf(filepath=str(directory / (name + ".glb")))
    assert "FINISHED" in result, name


def active(prefix):
    # GLB visibility uses standard scale STEP tracks. Evaluate the actual
    # imported action and world matrix, including the parent bone.
    objects = [
        obj
        for obj in bpy.data.objects
        if obj.name.startswith("fx:" + prefix)
        and abs(obj.matrix_world.to_3x3().determinant()) > 0.01
    ]
    assert len(objects) == 1, (prefix, objects)
    return objects[0]


def image(obj):
    return next(
        node.image for node in obj.active_material.node_tree.nodes if node.type == "TEX_IMAGE"
    )


load("sword")
maximum = 0.0
positions = []
for i in range(48):
    bpy.context.scene.frame_set(i)
    bpy.context.view_layer.update()
    arc, sparks, lamp = active("arc:"), active("sparks:"), active("lamp")
    assert int(arc.name.rsplit(":", 1)[-1]) == i // 6
    assert int(sparks.name.rsplit(":", 1)[-1]) == i // 6
    assert lamp.type == "LIGHT"
    # The first vertex pair of the ribbon straddles its socket.
    start = arc.matrix_world @ ((arc.data.vertices[0].co + arc.data.vertices[1].co) / 2)
    positions.append(lamp.matrix_world.to_translation())
    error = (positions[-1] - start).length
    maximum = max(maximum, error)
    assert error < 0.0001, (i, error)
assert (positions[0] - positions[-1]).length > 2
print("SWORD_OK 48 frames, max arc-lamp error in meters", maximum)

load("cards")
for i in range(48):
    bpy.context.scene.frame_set(i)
    bpy.context.view_layer.update()
    sign, sequence = active("sign:"), active("secondary:")
    assert sign.name[-1] == sequence.name[-1] == str(i // 24), (i, sign.name, sequence.name)
    uv = sign.data.uv_layers.active.data[0].uv[0]
    assert (uv > 0.5) == (i >= 24)
    assert image(sequence).pixels[0 if i < 24 else 1] > 0.95
print("CARDS_OK 48 frames, visible UV cell and image data")

load("still")
assert not bpy.data.actions
assert image(active("sign")).pixels[1] > 0.95
print("STILL_OK frozen green cell, 0 actions")

# A rig with explicit rest axes applies its Y-up conversion at the root.
# Check the evaluated world pose as well as the child's local translation.
load("oriented")
for i in range(48):
    bpy.context.scene.frame_set(i)
    bpy.context.view_layer.update()
    arc, lamp = active("arc:"), active("lamp")
    start = arc.matrix_world @ ((arc.data.vertices[0].co + arc.data.vertices[1].co) / 2)
    assert (lamp.matrix_world.to_translation() - start).length < 0.0001
    if i == 0:
        assert abs(start.z - 2) < 0.0001
print("ORIENTED_OK 48 frames, Y-up basis matches the oriented skeleton")

# The complete local audit source is intentionally optional. Whenever it is
# available all actual playback choices are checked in the importer too.
if (directory / "moonsteel.glb").is_file():
    load("moonsteel")
    nodes = [obj for obj in bpy.data.objects if obj.name.startswith("fx:")]
    lights = [obj for obj in nodes if obj.type == "LIGHT"]
    cards = [obj for obj in nodes if obj.type == "MESH"]
    assert len(lights) == 14 and len(cards) == 45 * 16, (len(lights), len(cards))
    for i in range(48):
        bpy.context.scene.frame_set(i)
        bpy.context.view_layer.update()
        shown = [obj for obj in cards if abs(obj.matrix_world.to_3x3().determinant()) > 0.01]
        assert len(shown) == 45
        assert all(int(obj.name.rsplit(":", 1)[1]) == i // 3 for obj in shown)
        assert sum(bool(obj.data.uv_layers) for obj in shown) == 14
    print("MOONSTEEL_OK 48 frames, 31 ribbons and 14 cards visible with 14 punctual lights")
