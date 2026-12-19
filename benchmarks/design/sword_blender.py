"""Verify the native sword's materials in an isolated, headless Blender process."""
import sys
from pathlib import Path
import bpy


def check(source):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    assert "FINISHED" in bpy.ops.import_scene.gltf(filepath=str(source.resolve(strict=True)))
    emitters = []
    for material in bpy.data.materials:
        if not material.node_tree:
            continue
        shader = next((n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
        if shader is None:
            continue
        color = shader.inputs["Emission Color"].default_value
        strength = shader.inputs["Emission Strength"].default_value
        if strength > 0 and max(color[:3]) > 0:
            emitters.append(material.name)
    print("Sword", len(bpy.data.materials), "materials,", len(emitters), "emitters", sorted(emitters))
    assert len(emitters) == 9 and len(bpy.data.materials) == 24


if __name__ == "__main__":
    if not bpy.app.background or "--" not in sys.argv:
        raise RuntimeError("Use a separate background Blender process with -- sword.glb")
    source_file, = sys.argv[sys.argv.index("--") + 1:]
    check(Path(source_file))
