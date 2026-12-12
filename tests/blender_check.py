"""Independent check of the Rust exchange::tests::round_trip_fixture in Blender."""

from pathlib import Path
import sys

import bpy
from mathutils import Vector


def close(value, expected):
    assert (Vector(value) - Vector(expected)).length < 1e-5, (value, expected)


def check():
    assert bpy.app.background and not bpy.data.filepath, "Use a fresh background process"
    source = Path(sys.argv[sys.argv.index("--") + 1]).resolve(strict=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if source.suffix == ".glb":
        result = bpy.ops.import_scene.gltf(filepath=str(source), merge_vertices=False)
    elif source.suffix == ".blend":
        result = bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    else:
        raise ValueError("Expected the .glb or converted .blend fixture")
    assert result == {"FINISHED"}
    scene = bpy.context.scene.objects
    assert set(scene.keys()) == {"Panel", "Mirror", "Gloss"}
    assert scene["Panel"].data == scene["Mirror"].data
    assert scene["Mirror"].matrix_world.determinant() < 0
    expected = {
        "Panel": [(0, 0, 0), (1, 0, 0), (0, 1, 0)],
        "Mirror": [(2, 4, 8), (2, 2, 8), (-1, 4, 8)],
        "Gloss": [(0, 2, 4), (1, 2, 4), (0, 3, 4)],
    }
    # Blender stores UVs and pixel rows bottom-up. glTF uses a top-left origin.
    uvs = [(0.125, 0.75), (0.875, 0.75), (0.125, 0.25)]
    for name, points in expected.items():
        obj = scene[name]
        mesh = obj.data
        assert len(mesh.vertices) == 3 and len(mesh.polygons) == 1
        close(mesh.polygons[0].normal, (0, 0, 1))
        for i, loop in enumerate(mesh.loops):
            close(obj.matrix_world @ mesh.vertices[loop.vertex_index].co, points[i])
            close(mesh.uv_layers.active.data[i].uv, uvs[i])
        nodes = obj.active_material.node_tree.nodes
        shader = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
        assert shader.inputs["Metallic"].default_value == 0.25
        assert shader.inputs["Roughness"].default_value == (0.125 if name == "Gloss" else 0.5)
        assert shader.inputs["Base Color"].is_linked
        image = next(n.image for n in nodes if n.type == "TEX_IMAGE")
        assert image.packed_file and tuple(image.size) == (2, 2)
        assert image.pixels[:] == (0, 0, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 0, 1, 0, 1)
    print("Tesseralto fixture passed Blender import checks")


if __name__ == "__main__":
    check()
