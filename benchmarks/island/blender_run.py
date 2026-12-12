"""Build only this benchmark's static meshes, starting with predecoded Z-up buffers."""
import json
from pathlib import Path
import struct
import sys
from time import perf_counter_ns

import bpy
import numpy as np
from mathutils import Matrix


def prepare(path):
    with path.open("rb") as f:
        magic, version, total, length, tag = struct.unpack("<4sIII4s", f.read(20))
        assert (magic, version, total, tag) == (b"glTF", 2, path.stat().st_size, b"JSON")
        scene = json.loads(f.read(length))
        length, tag = struct.unpack("<I4s", f.read(8))
        binary = f.read()
        assert len(binary) == length and tag == b"BIN\0"
    assert scene["scenes"][0]["nodes"] == list(range(len(scene["nodes"])))

    def array(index):
        a = scene["accessors"][index]
        v = scene["bufferViews"][a["bufferView"]]
        assert "byteStride" not in v and not a.get("sparse")
        dtype = {5126: "<f4", 5123: "<u2", 5125: "<u4"}[a["componentType"]]
        dim = {"VEC3": 3, "VEC2": 2, "SCALAR": 1}[a["type"]]
        return np.frombuffer(binary, dtype, count=a["count"]*dim,
                             offset=v.get("byteOffset", 0)+a.get("byteOffset", 0)).reshape(-1, dim)

    def z_up(index):
        values = array(index)[:, [0, 2, 1]].copy()
        values[:, 1] *= -1.0
        return values

    surfaces = []
    for mat in scene["materials"]:
        desc = mat["pbrMetallicRoughness"]
        surfaces.append((desc["baseColorFactor"], desc["metallicFactor"], desc["roughnessFactor"]))
    parts = []
    buffers = {}
    for mesh in scene["meshes"]:
        p, = mesh["primitives"]
        a = p["attributes"]
        key = (p["indices"], a["POSITION"], a["NORMAL"], a["TEXCOORD_0"])
        if key not in buffers:
            ids = array(p["indices"]).ravel().astype(np.int32)
            assert len(ids) % 3 == 0
            uv = array(a["TEXCOORD_0"])[ids].copy()
            uv[:, 1] = 1 - uv[:, 1]
            buffers[key] = (
                len(buffers), z_up(a["POSITION"]).ravel(), ids, uv.ravel(),
                z_up(a["NORMAL"]).tolist(), np.arange(0, len(ids), 3, dtype=np.int32), p["material"]
            )
        buf_index, *_, base_mat = buffers[key]
        parts.append((buf_index, p["material"], base_mat))
    transforms = []
    yz = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))
    for node in scene["nodes"]:
        assert not node.get("children") and not ({"scale", "rotation", "translation"} & node.keys())
        mesh_index, mat, base_mat = parts[node["mesh"]]
        m = node.get("matrix")
        matrix = yz @ Matrix([m[i::4] for i in range(4)]) @ yz.transposed() if m else Matrix.Identity(4)
        transforms.append((node["name"], mesh_index, matrix, mat, base_mat))
    return surfaces, list(buffers.values()), transforms


def build(surfaces, buffers, transforms):
    materials = []
    for i, (color, metal, rough) in enumerate(surfaces):
        mat = bpy.data.materials.new(f"Palette.{i:03}")
        mat.diffuse_color, mat.metallic, mat.roughness = color, metal, rough
        materials.append(mat)
    meshes = []
    for i, xyz, indices, uv, normals, starts, mat in buffers:
        m = bpy.data.meshes.new(f"Part.{i:05}")
        m.vertices.add(len(xyz)//3)
        m.vertices.foreach_set("co", xyz)
        m.loops.add(len(indices))
        m.loops.foreach_set("vertex_index", indices)
        m.polygons.add(len(starts))
        m.polygons.foreach_set("loop_start", starts)
        m.update(calc_edges=True)
        m.uv_layers.new(do_init=False).uv.foreach_set("vector", uv)
        m.normals_split_custom_set_from_vertices(normals)
        m.materials.append(materials[mat])
        meshes.append(m)
    mesh_time = perf_counter_ns()
    collection = bpy.data.collections.new("Sunward Reach")
    link = collection.objects.link
    new = bpy.data.objects.new
    for name, i, matrix, mat, base in transforms:
        obj = new(name, meshes[i])
        obj.rotation_mode = "QUATERNION"
        obj.matrix_world = matrix
        if mat != base:
            obj.material_slots[0].link = "OBJECT"
            obj.material_slots[0].material = materials[mat]
        link(obj)
    bpy.context.scene.collection.children.link(collection)
    object_time = perf_counter_ns()
    bpy.context.view_layer.update()
    return meshes, materials, mesh_time, object_time


def verify(surfaces, buffers, transforms, meshes, materials):
    scene = bpy.context.scene
    assert len(scene.objects) == len(transforms) == 13398
    assert len(meshes) == len(buffers) == len(bpy.data.meshes)
    assert len(materials) == len(surfaces) == len(bpy.data.materials)
    tri_count = 0
    max_matrix_error = 0.
    max_material_error = 0.
    max_normal_error = 0.
    for mat, (color, metal, rough) in zip(materials, surfaces):
        actual = [*mat.diffuse_color, mat.metallic, mat.roughness]
        max_material_error = max(max_material_error, *(abs(a-b) for a,b in zip(
            actual, [*color, metal, rough])))
    for mesh, (j, xyz, ids, uv, normals, starts, _) in zip(meshes, buffers):
        assert mesh.has_custom_normals
        for collection, attr, ref in (
            (mesh.vertices, "co", xyz), (mesh.loops, "vertex_index", ids),
            (mesh.polygons, "loop_start", starts), (mesh.uv_layers.active.uv, "vector", uv)
        ):
            actual = np.empty_like(ref)
            collection.foreach_get(attr, actual)
            if not np.array_equal(ref, actual):
                raise ValueError(f"{j}: {attr} mismatch")
        normal = np.empty(3*len(ids), np.float32)
        mesh.corner_normals.foreach_get("vector", normal)
        expected = np.asarray(normals, np.float32)[ids]
        error = np.max(np.abs(normal.reshape(-1, 3) - expected))
        max_normal_error = max(max_normal_error, float(error))
    by_name = {ob.name: ob for ob in scene.objects}
    for name, mesh_index, matrix, mat, _ in transforms:
        obj = by_name[name]
        assert obj.data == meshes[mesh_index] and obj.active_material == materials[mat]
        tri_count += len(obj.data.polygons)
        error = max(abs(a) for row in obj.matrix_world-matrix for a in row)
        max_matrix_error = max(max_matrix_error, error)
    assert tri_count == 686718
    result = dict(
        named_objects=len(transforms), triangles=tri_count, linked_mesh_buffers=len(buffers),
        unique_material_values=len(surfaces), positions_indices_uv_exact=True,
        max_matrix_element_error=max_matrix_error, max_surface_factor_error=max_material_error,
        max_corner_normal_component_error=max_normal_error)
    print("Integrity:", result, flush=True)
    if max_matrix_error > 2e-5 or max_material_error > 1e-6 or max_normal_error > 0.002:
        raise ValueError("Transform, material or normal outside tolerance")
    return result



def main(source, output, n):
    if not bpy.app.background or bpy.data.filepath:
        raise RuntimeError("Use a fresh --background --factory-startup process")
    raw = prepare(source)
    times, phases = [], []
    for i in range(n):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        start = perf_counter_ns()
        meshes, materials, t1, t2 = build(*raw)
        stop = perf_counter_ns()
        times.append(stop - start)
        phases.append(dict(meshes_ns=t1-start, objects_ns=t2-t1, update_ns=stop-t2))
        print(f"Blender: trial {i+1}/{n}, {times[-1]*1e-6:.3f} ms", flush=True)
        assert len(bpy.context.scene.objects)==13398
    verified = verify(*raw, meshes, materials)
    output.write_text(json.dumps(dict(version=bpy.app.version_string, times=times, phases=phases, checked=verified, build=bpy.app.build_hash.decode()), indent=2)+"\n")


if __name__ == "__main__":
    source, out, n = sys.argv[sys.argv.index("--")+1:]
    main(Path(source), Path(out), int(n))
